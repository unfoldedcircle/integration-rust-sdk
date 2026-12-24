//! Keeping a device connected while a Remote uses it.
//!
//! A [`Supervisor`] runs the connect function of the driver while its device is
//! [wanted](crate::DeviceHandle::wanted), reports the connection of the device, and tries
//! again when the device cannot be reached. The function is all a driver writes: connect,
//! say that the connection is up, and stay until it is over.
//!
//! ```no_run
//! use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
//!
//! # struct Tv;
//! # impl Tv {
//! #     async fn connect(_: &str) -> Result<Self, std::io::Error> { Ok(Self) }
//! #     async fn next_state(&mut self) -> Result<bool, std::io::Error> { Ok(true) }
//! #     async fn read_state(&mut self) {}
//! #     async fn close(self) {}
//! # }
//! async fn connection(link: Link) -> Result<(), ConnectError> {
//!     let unreachable = |error: std::io::Error| ConnectError::Unreachable(error.to_string());
//!     let mut tv = Tv::connect("192.168.1.20").await.map_err(unreachable)?;
//!     link.connected().await;
//!     loop {
//!         tokio::select! {
//!             // No Remote uses the device anymore.
//!             () = link.released() => {
//!                 tv.close().await;
//!                 return Ok(());
//!             }
//!             // A Remote woke up: what it shows may be old.
//!             () = link.woken() => tv.read_state().await,
//!             state = tv.next_state() => {
//!                 let _on = state.map_err(unreachable)?;
//!                 // Update the entities of the device.
//!             }
//!         }
//!     }
//! }
//!
//! # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
//! let tv = handle.add_device("tv").await?;
//! Supervisor::new(&tv).run(connection);
//! # Ok(())
//! # }
//! ```
//!
//! # What Remotes see
//!
//! The supervisor reports every phase of the connection of the device, and Remotes see it
//! in the entities of the device. The state of the driver itself
//! ([`DeviceState`](crate::DeviceState)) is not touched.
//!
//! - The device is [connecting](DeviceConnection::Connecting) while an attempt runs. Its
//!   entities stay as they were: unavailable after the device was unreachable, else with
//!   their state.
//! - It is [connected](DeviceConnection::Connected) from [`Link::connected`] on, and the
//!   entities show their state.
//! - It is [unreachable](DeviceConnection::Unreachable), and its entities unavailable, after
//!   an attempt failed and while the supervisor waits for the next one. After
//!   [`ConnectError::Unauthorized`] it is [unauthorized](DeviceConnection::Unauthorized)
//!   instead: the entities are unavailable as well, and an error tells a Remote the reason
//!   with its [code](crate::ErrorCode).
//! - It is [disconnected](DeviceConnection::Disconnected) after the function closed a
//!   connection because no Remote uses the device. The entities keep their state.
//!
//! So a device that connects again when a Remote wakes up keeps the states of its entities.
//! A command that arrives after the device stopped being wanted, as the button press that
//! wakes a Remote, waits for the next connection, within the
//! [connect wait](crate::IntegrationBuilder::connect_wait). It does not reach the connection
//! that was released.
//!
//! A command that arrives before [`Link::connected`] finds no connection: answer it with
//! [`CommandError::ServiceUnavailable`](crate::entity::CommandError::ServiceUnavailable), as
//! the example `ws_device` does. Keep that moment short: connect first, read the state of
//! the device after [`Link::connected`].
//!
//! # When it tries again
//!
//! The first attempt is made at once, as is the one after a connection that was up for a
//! while. Each further attempt waits: half a second, then twice as long as before (the growth
//! factor), up to 30 seconds, each delay shortened at random by up to a fifth (the jitter).
//! [`Supervisor::backoff`] sets the two delays, [`Supervisor::policy`] the whole
//! [`RetryPolicy`], and [`SupervisorHandle::set_policy`] replaces it while the supervisor runs,
//! from the next delay on. The delay counts from the start of the attempt that failed, so a connect
//! that took long is not followed by the full delay as well; from the end of a connection that
//! was up. Between the end of an attempt and the start of the next one there are always at
//! least 50 milliseconds.
//!
//! When a Remote starts to use the device (it wakes up, or asks to connect, for example), or
//! with [`SupervisorHandle::retry`], the next attempt is made at once and the delays start
//! over. An attempt that runs is not interrupted: if a Remote woke the device meanwhile and
//! the attempt fails, the next one follows at once. A connect function that waits long for a
//! device can also wait on [`Link::woken`] and start over itself.
//!
//! After [`ConnectError::Unauthorized`] the supervisor does not try again by itself, only at
//! such a wake or `retry`. A wake that came while the refused attempt ran does not count:
//! each attempt is a failed login on the device, and a device may block the driver after a
//! number of them. A `retry` during the attempt does count, for new credentials.
//!
//! A driver that runs its own connection state machine reads these numbers and the formula
//! in [`RetryPolicy`], and sets its own policy there.

use std::any::Any;
use std::collections::hash_map::RandomState;
use std::future::Future;
use std::hash::{BuildHasher, Hasher};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

use crate::device::Use;
use crate::{DeviceConnection, DeviceHandle, Wanted};

const INITIAL_DELAY: Duration = Duration::from_millis(500);
/// The least time between the end of an attempt and the start of the next one, and the
/// shortest delay [`Supervisor::backoff`] takes.
const MIN_GAP: Duration = Duration::from_millis(50);
const MAX_DELAY: Duration = Duration::from_secs(30);
/// How long a connection is up before the delays start over.
const STABLE_AFTER: Duration = Duration::from_secs(30);
/// How long the connect function has to return after it was released.
const RELEASE_GRACE: Duration = Duration::from_secs(5);
/// How long the connect function has at most to return after it was released, once a Remote
/// wants the device again.
const WAKE_GRACE: Duration = Duration::from_millis(250);
/// The largest part by which a delay is shortened at random.
const JITTER: f64 = 0.2;
/// How much each delay grows after a further failed attempt.
const FACTOR: f64 = 2.0;

/// Why a connection to a device is over, or was not made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ConnectError {
    /// The device cannot be reached, or the connection to it was lost. The supervisor tries
    /// again.
    #[error("the device cannot be reached: {0}")]
    Unreachable(String),
    /// The device refused the credentials of the driver. The supervisor does not try again
    /// by itself.
    #[error("the device refused the credentials: {0}")]
    Unauthorized(String),
}

/// When a connection is tried again: the policy of the [`Supervisor`], to read and to set.
///
/// For a driver that runs its own connection state machine on the lifecycle of a device
/// ([`wanted`](crate::DeviceHandle::wanted), [`woken`](Link::woken),
/// [`set_connection`](crate::DeviceHandle::set_connection)) without a supervisor, so that its
/// devices try again as the supervisor's do, also when the library changes its numbers.
/// [`Default`] is the policy of [`Supervisor::new`]. No I/O.
///
/// ```
/// use std::time::Duration;
/// use ucr_integration::supervisor::RetryPolicy;
///
/// let policy = RetryPolicy::default();
/// // After the first failed attempt: half a second, shortened by up to a fifth.
/// assert_eq!(policy.delay(1, 0.0), Duration::from_millis(500));
/// assert!(policy.delay(1, 0.99) >= Duration::from_millis(400));
/// // A connection that was up for 30 seconds is made again at once when it ends.
/// assert!(policy.is_stable(Duration::from_secs(30)));
/// ```
///
/// A driver can set its own initial and maximum delay, growth factor, jitter and stable uptime,
/// each with a `with_` method. Start from [`RetryPolicy::default`] and set only what the driver
/// means to change: the other parameters keep the library's default and follow it when it
/// changes. A value out of range is taken to the nearest allowed value, never an error. The
/// least gap of 50 milliseconds cannot be set: no policy retries in a tight loop.
///
/// ```
/// use std::time::Duration;
/// use ucr_integration::supervisor::RetryPolicy;
///
/// // Shorter delays for a state machine of the driver: 0.5 s, twice as long each time, up to 5 s.
/// let policy = RetryPolicy::default()
///     .with_backoff(Duration::from_millis(500), Duration::from_secs(5))
///     .with_factor(2.0);
/// assert_eq!(policy.delay(4, 0.0), Duration::from_secs(4));
/// assert_eq!(policy.delay(5, 0.0), Duration::from_secs(5));
/// // The jitter and the stable uptime are the library's.
/// assert_eq!(policy.jitter(), RetryPolicy::default().jitter());
/// assert_eq!(policy.stable_after(), RetryPolicy::default().stable_after());
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy {
    initial: Duration,
    max: Duration,
    min_gap: Duration,
    stable_after: Duration,
    jitter: f64,
    factor: f64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            initial: INITIAL_DELAY,
            max: MAX_DELAY,
            min_gap: MIN_GAP,
            stable_after: STABLE_AFTER,
            jitter: JITTER,
            factor: FACTOR,
        }
    }
}

impl RetryPolicy {
    /// The delay before the second attempt: half a second.
    pub fn initial(&self) -> Duration {
        self.initial
    }

    /// The longest delay between attempts: 30 seconds.
    pub fn max(&self) -> Duration {
        self.max
    }

    /// The least time between the end of an attempt and the start of the next one, also after
    /// a stable connection, a wake or a retry: 50 milliseconds.
    pub fn min_gap(&self) -> Duration {
        self.min_gap
    }

    /// How long a connection has to be up to count as stable: 30 seconds. After a stable
    /// connection the next attempt is made at once and the delays start over.
    pub fn stable_after(&self) -> Duration {
        self.stable_after
    }

    /// The largest part by which a delay is shortened at random: a fifth, 0.2.
    pub fn jitter(&self) -> f64 {
        self.jitter
    }

    /// How much each delay grows after a further failed attempt: 2.0, twice as long.
    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// The policy with this delay before the second attempt and this longest delay between
    /// attempts. An initial delay below 50 milliseconds is taken as 50 milliseconds, a maximum
    /// below the initial delay as the initial delay.
    #[must_use]
    pub fn with_backoff(mut self, initial: Duration, max: Duration) -> Self {
        self.initial = initial.max(self.min_gap);
        self.max = max.max(self.initial);
        self
    }

    /// The policy with this growth factor: how much each delay grows after a further failed
    /// attempt. A factor below 1.0 is taken as 1.0, which keeps the initial delay for every
    /// attempt; infinity goes from the initial delay straight to the maximum. `NaN` leaves the
    /// factor as it was.
    #[must_use]
    pub fn with_factor(mut self, factor: f64) -> Self {
        if !factor.is_nan() {
            self.factor = factor.max(1.0);
        }
        self
    }

    /// The policy with this jitter: the largest part by which a delay is shortened at random.
    /// Values outside `0.0..=1.0` are taken as the nearest end; `NaN` leaves the jitter as it
    /// was. A delay is never shorter than the [least gap](Self::min_gap).
    #[must_use]
    pub fn with_jitter(mut self, jitter: f64) -> Self {
        if !jitter.is_nan() {
            self.jitter = jitter.clamp(0.0, 1.0);
        }
        self
    }

    /// The policy with this stable uptime: how long a connection has to be up to count as
    /// stable. Any value, zero included.
    #[must_use]
    pub fn with_stable_after(mut self, uptime: Duration) -> Self {
        self.stable_after = uptime;
        self
    }

    /// The delay before the next attempt, after `failed` attempts in a row that did not lead
    /// to a stable connection: the initial delay, times the growth factor per further attempt,
    /// at most the maximum, shortened by `sample` times the jitter, and at least the
    /// [least gap](Self::min_gap). A delay too long for a `Duration` is the maximum. `sample`
    /// is a random number in `0.0..1.0`, given by the caller so that the result can be tested;
    /// values outside are taken as the nearest end, and `NaN` as `0.0`, no shortening. The
    /// supervisor counts the delay from the start of an attempt that never connected, and from
    /// the end of a connection that was up.
    pub fn delay(&self, failed: u32, sample: f64) -> Duration {
        let exponent = i32::try_from(failed.saturating_sub(1)).unwrap_or(i32::MAX);
        // The factor is at least 1.0 and the initial delay at least the least gap: never NaN.
        // A product that overflows is infinite and becomes the maximum.
        let grown = self.initial.as_secs_f64() * self.factor.powi(exponent);
        let delay = grown.min(self.max.as_secs_f64());
        let sample = if sample.is_nan() {
            0.0
        } else {
            sample.clamp(0.0, 1.0)
        };
        Duration::try_from_secs_f64(delay * (1.0 - sample * self.jitter))
            .unwrap_or(self.max)
            .max(self.min_gap)
    }

    /// The [`delay`](Self::delay) with a random `sample`, as the supervisor waits.
    pub fn random_delay(&self, failed: u32) -> Duration {
        self.delay(failed, jitter())
    }

    /// Whether a connection that was up for `uptime` counts as stable.
    pub fn is_stable(&self, uptime: Duration) -> bool {
        uptime >= self.stable_after
    }
}

/// Keeps a device connected while a Remote uses it. See the [module](self).
#[derive(Debug)]
pub struct Supervisor {
    device: DeviceHandle,
    policy: RetryPolicy,
    release_grace: Duration,
}

impl Supervisor {
    /// A supervisor for the device, with the delays of the [module](self).
    pub fn new(device: &DeviceHandle) -> Self {
        Self {
            device: device.clone(),
            policy: RetryPolicy::default(),
            release_grace: RELEASE_GRACE,
        }
    }

    /// The retry policy: the delays, the growth factor, the jitter and the stable uptime. The
    /// default is [`RetryPolicy::default`]. It replaces the whole policy, also a
    /// [`backoff`](Self::backoff) or [`stable_after`](Self::stable_after) set before; those
    /// set after it change only their own parameters of this policy.
    pub fn policy(mut self, policy: RetryPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// The delay before the second attempt, and the longest delay between attempts. The
    /// default is half a second and 30 seconds. A delay counts from the start of the attempt
    /// that failed. Delays below 50 milliseconds are taken as 50 milliseconds. It changes only
    /// these two delays of the policy set so far, as [`RetryPolicy::with_backoff`]; a
    /// [`policy`](Self::policy) set after it replaces them.
    pub fn backoff(mut self, initial: Duration, max: Duration) -> Self {
        self.policy = self.policy.with_backoff(initial, max);
        self
    }

    /// How long a connection has to be up for the delays to start over when it ends. The
    /// default is 30 seconds. It keeps a device that drops each connection after a moment
    /// from being tried without a pause. After a stable connection, the next attempt still
    /// waits at least 50 milliseconds. It changes only the stable uptime of the policy set so
    /// far, as [`RetryPolicy::with_stable_after`]; a [`policy`](Self::policy) set after it
    /// replaces it.
    pub fn stable_after(mut self, uptime: Duration) -> Self {
        self.policy = self.policy.with_stable_after(uptime);
        self
    }

    /// How long the connect function has to return after [`Link::released`], before it is
    /// ended. The default is five seconds. Once a Remote wants the device again, at most
    /// 250 milliseconds of it are left: a connection that does not close at once is likely
    /// dead, and the Remote waits for the next one. A function that has not called
    /// [`Link::connected`] yet is ended at once: it has no connection to close.
    pub fn release_grace(mut self, grace: Duration) -> Self {
        self.release_grace = grace;
        self
    }

    /// Starts to supervise the device, in a task of its own.
    ///
    /// `connect` is called for each attempt. It connects to the device, calls
    /// [`Link::connected`], and returns when the connection is over: with `Ok` if it closed
    /// the connection or the device did, with an error if the device cannot be reached or
    /// refused the credentials. A function that panics counts as a failed attempt, also when
    /// it panics before it returns its future. This needs unwinding: built with
    /// `panic = "abort"`, the driver ends instead.
    ///
    /// The supervisor ends when the device is removed, also while a Remote uses it, or the
    /// driver stops. Dropping the
    /// returned handle does not end it.
    ///
    /// # Panics
    ///
    /// Outside of a Tokio runtime.
    pub fn run<F, Fut>(self, connect: F) -> SupervisorHandle
    where
        F: FnMut(Link) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), ConnectError>> + Send + 'static,
    {
        // Counts the retries, so that one that comes while an attempt runs is not lost.
        let retry = Arc::new(watch::Sender::new(0_u64));
        let policy = Arc::new(watch::Sender::new(self.policy));
        let handle = SupervisorHandle {
            retry: retry.clone(),
            policy: policy.clone(),
        };
        tokio::spawn(self.supervise(connect, retry, policy));
        handle
    }

    async fn supervise<F, Fut>(
        self,
        mut connect: F,
        retry: Arc<watch::Sender<u64>>,
        policy: Arc<watch::Sender<RetryPolicy>>,
    ) where
        F: FnMut(Link) -> Fut + Send + 'static,
        Fut: Future<Output = Result<(), ConnectError>> + Send + 'static,
    {
        let id = self.device.id().to_owned();
        let mut wanted = self.device.wanted();
        if self.device.supervise().await.is_err() {
            return;
        }
        // The supervisor holds the sender too, so this never ends.
        let mut retries = retry.subscribe();
        // The attempts in a row that did not lead to a stable connection.
        let mut failed = 0_u32;
        // What the device is while no attempt runs: disconnected, or unreachable after an
        // attempt that failed.
        let mut settled = DeviceConnection::Disconnected;
        'supervise: loop {
            if wanted.wait_for(true).await.is_err() {
                break;
            }
            // The wakes so far led to this attempt. One that came while the supervisor waited
            // for a Remote, after the delay was over, starts the delays over too.
            if wanted.catch_up() {
                failed = 0;
            }
            let connecting = DeviceConnection::Connecting;
            if self.device.set_connection(connecting).await.is_err() {
                break;
            }
            let link = Link::new(self.device.clone(), wanted.clone());
            let released = link.released.clone();
            let up = link.up.clone();
            // A retry asked for before this attempt is answered by it; one that comes while
            // it runs makes the next attempt at once.
            retries.borrow_and_update();
            let started = Instant::now();
            // A panic of the function before its future, as of the future, fails the attempt.
            let call = std::panic::catch_unwind(AssertUnwindSafe(|| connect(link)));
            let task = match call {
                Ok(future) => tokio::spawn(future),
                Err(panic) => tokio::spawn(panicked(panic)),
            };
            let mut attempt = Attempt::new(task);
            let result = tokio::select! {
                result = attempt.returned() => Some(result),
                // No Remote uses the device anymore, also when one wants it again by now, or
                // the device is gone.
                _ = wanted.released() => None,
            };
            let result = match result {
                Some(result) if wanted.get() => result,
                ended => {
                    // A function that never reported the connection up has nothing to close:
                    // it is ended at once, so that a quick wake does not wait for it.
                    if ended.is_none() && up.get().is_some() {
                        released.cancel();
                        self.wait_for_release(&id, &mut attempt, wanted.clone())
                            .await;
                    }
                    // What the function still sent is in the queue of the engine before the
                    // report below, and the next function never runs beside this one.
                    attempt.end().await;
                    if up.get().is_some() {
                        settled = DeviceConnection::Disconnected;
                        failed = 0;
                    }
                    // An attempt that was given up says nothing new about the device.
                    let _ = self.device.set_connection(settled).await;
                    continue;
                }
            };

            let unauthorized = match result {
                Ok(Ok(())) => {
                    debug!(device = id, "the connection to the device ended");
                    false
                }
                Ok(Err(ConnectError::Unreachable(reason))) => {
                    info!(device = id, reason, "the device cannot be reached");
                    false
                }
                Ok(Err(ConnectError::Unauthorized(reason))) => {
                    warn!(device = id, reason, "the device refused the credentials");
                    // The attempt answered the wakes that came while it ran: each attempt is
                    // a failed login on the device. Only a wake after the rejection tries the
                    // credentials again; a retry of the driver during the attempt still does.
                    wanted.catch_up();
                    true
                }
                Err(panic) => {
                    error!(device = id, %panic, "the connect function failed");
                    false
                }
            };
            // The delay counts from the start of an attempt that never connected: a connect
            // that took long has waited already. After a connection, from its end.
            let ended = Instant::now();
            let since = if up.get().is_some() { ended } else { started };
            // The policy as the driver set it last: a change applies from here on.
            let policy = *policy.borrow();
            let stable = up.get().is_some_and(|up| policy.is_stable(up.elapsed()));
            failed = if stable { 0 } else { failed + 1 };
            let delay = match (unauthorized, failed) {
                (true, _) => None,
                (false, 0) => {
                    // Never in a tight loop, also not after a stable connection.
                    tokio::time::sleep_until(ended + policy.min_gap).await;
                    continue;
                }
                (false, failed) => Some(policy.random_delay(failed)),
            };
            settled = if unauthorized {
                DeviceConnection::Unauthorized
            } else {
                DeviceConnection::Unreachable
            };
            if self.device.set_connection(settled).await.is_err() {
                break;
            }
            // A delay too long for the timer has no deadline: only a wake or a retry ends it.
            let deadline = delay.and_then(|delay| since.checked_add(delay));
            let wait = async {
                match deadline {
                    Some(deadline) => tokio::time::sleep_until(deadline).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = wait => {}
                _ = retries.changed() => failed = 0,
                woken = wanted.woken() => match woken {
                    Ok(()) => failed = 0,
                    Err(_) => break 'supervise,
                },
            }
            // Never in a tight loop, also not after a wake or a retry.
            tokio::time::sleep_until(ended + policy.min_gap).await;
        }
        debug!(device = id, "the supervisor of the device ended");
    }
}

impl Supervisor {
    /// Gives a released connect function the grace to return. Once a Remote wants the device
    /// again, at most [`WAKE_GRACE`] of it is left: a connection that does not close at once is
    /// likely dead, and the Remote waits for the next one.
    async fn wait_for_release(&self, id: &str, attempt: &mut Attempt, mut wanted: Wanted) {
        let deadline = Instant::now() + self.release_grace;
        let woken = async {
            if wanted.wait_for(true).await.is_err() {
                // The device is gone: the whole grace.
                return std::future::pending().await;
            }
            let deadline = deadline.min(Instant::now() + WAKE_GRACE);
            tokio::time::sleep_until(deadline).await;
        };
        tokio::select! {
            _ = attempt.returned() => {}
            () = tokio::time::sleep_until(deadline) => {
                warn!(device = id, "the connect function did not return after its release");
            }
            () = woken => {
                debug!(device = id, "the released connect function is ended for a wake");
            }
        }
    }
}

/// The attempt of a connect function that panicked before it returned its future: the task
/// panics with the same payload, as the future would have.
async fn panicked(panic: Box<dyn Any + Send>) -> Result<(), ConnectError> {
    std::panic::resume_unwind(panic)
}

/// A connect function that runs. Ended when dropped.
struct Attempt {
    task: JoinHandle<Result<(), ConnectError>>,
    /// Whether the function returned and its result was taken.
    returned: bool,
}

impl Attempt {
    fn new(task: JoinHandle<Result<(), ConnectError>>) -> Self {
        Self {
            task,
            returned: false,
        }
    }

    /// Waits until the function returns. An error means that it panicked.
    async fn returned(&mut self) -> Result<Result<(), ConnectError>, tokio::task::JoinError> {
        let result = (&mut self.task).await;
        self.returned = true;
        result
    }

    /// Ends the function and waits until it has stopped: nothing of it runs or sends
    /// anything afterwards.
    async fn end(mut self) {
        if !self.returned {
            self.task.abort();
            let _ = (&mut self.task).await;
            self.returned = true;
        }
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A random number in `0.0..1.0`. The standard library seeds each `RandomState` anew.
fn jitter() -> f64 {
    let random = RandomState::new().build_hasher().finish();
    // The upper 53 bits: what a float holds exactly.
    (random >> 11) as f64 / (1_u64 << 53) as f64
}

/// What a running [`Supervisor`] can be asked. Cheap to clone.
#[derive(Debug, Clone)]
pub struct SupervisorHandle {
    retry: Arc<watch::Sender<u64>>,
    policy: Arc<watch::Sender<RetryPolicy>>,
}

impl SupervisorHandle {
    /// Makes the next attempt at once and starts the delays over. For a driver that has
    /// reason to believe that the device is back, or that got new credentials.
    ///
    /// While the supervisor waits for the next attempt, that attempt is made at once. While
    /// an attempt runs or the device is connected, the attempt after it is made at once, if
    /// it is needed: a driver that gets new credentials while an attempt with the old ones
    /// runs does not wait for the next delay or wake.
    pub fn retry(&self) {
        self.retry
            .send_modify(|retries| *retries = retries.wrapping_add(1));
    }

    /// Replaces the retry policy, for a driver whose user changed the delays in the setup
    /// flow: no restart and no new supervisor are needed.
    ///
    /// The policy applies from the next time the supervisor decides after an attempt or a
    /// connection ended: whether the connection was stable, and how long the next delay is. A
    /// delay that runs already is kept; call [`retry`](Self::retry) as well for the next
    /// attempt at once. The count of failed attempts stays, and a connection that is up is not
    /// touched.
    pub fn set_policy(&self, policy: RetryPolicy) {
        self.policy.send_replace(policy);
    }
}

/// What the connect function of a [`Supervisor`] gets for one connection.
#[derive(Debug)]
pub struct Link {
    device: DeviceHandle,
    wanted: watch::Receiver<Use>,
    /// The wakes the function knows about.
    wakes: AtomicU64,
    released: CancellationToken,
    /// Since when the connection is up, as the function reported.
    up: Arc<OnceLock<Instant>>,
}

impl Link {
    fn new(device: DeviceHandle, wanted: Wanted) -> Self {
        let (wanted, seen) = wanted.into_parts();
        Self {
            device,
            wanted,
            wakes: AtomicU64::new(seen.wakes),
            released: CancellationToken::new(),
            up: Arc::default(),
        }
    }

    /// The device.
    pub fn device(&self) -> &DeviceHandle {
        &self.device
    }

    /// Tells that the connection to the device is up: the device is
    /// [connected](DeviceConnection::Connected) from now on.
    pub async fn connected(&self) {
        let _ = self.up.set(Instant::now());
        // An error means that the driver stops, and the function is released.
        let _ = self
            .device
            .set_connection(DeviceConnection::Connected)
            .await;
    }

    /// Waits until the connection is not needed anymore: no Remote uses the device, the
    /// device was removed, or the driver stops. The function should then close the
    /// connection and return. It is ended if it takes longer than the
    /// [grace](Supervisor::release_grace), or 250 milliseconds once a Remote wants the device
    /// again. Before [`connected`](Self::connected), it is ended at once instead, so this
    /// fires only for a connection that is up.
    ///
    /// Each standby of the last Remote that uses the device releases the connection, also
    /// when the Remote woke up again before the function looked: a driver that runs on the
    /// Remote is suspended with it, and the connection is likely dead when it goes on. The
    /// next connection follows at once.
    pub async fn released(&self) {
        self.released.cancelled().await;
    }

    /// Waits until a Remote starts to use the device: it woke up from standby, asked to
    /// connect, or subscribed to the first entity of the device. What that Remote shows may be old,
    /// so it is the moment to read the state of the device again.
    ///
    /// The wake that led to this connection does not count.
    pub async fn woken(&self) {
        let seen = self.wakes.load(Ordering::Relaxed);
        let mut wanted = self.wanted.clone();
        let woken = wanted.wait_for(|device| device.wakes != seen).await;
        match woken.map(|device| device.wakes) {
            Ok(wakes) => self.wakes.store(wakes, Ordering::Relaxed),
            // The device is gone: the release follows.
            Err(_) => std::future::pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_has_the_numbers_of_the_supervisor() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.initial(), Duration::from_millis(500));
        assert_eq!(policy.max(), Duration::from_secs(30));
        assert_eq!(policy.min_gap(), Duration::from_millis(50));
        assert_eq!(policy.stable_after(), Duration::from_secs(30));
        assert!((policy.jitter() - 0.2).abs() < f64::EPSILON);
        assert!((policy.factor() - 2.0).abs() < f64::EPSILON);
        assert!(!policy.is_stable(Duration::from_millis(29_999)));
        assert!(policy.is_stable(Duration::from_secs(30)));
    }

    #[test]
    fn the_delay_doubles_up_to_the_maximum() {
        let policy = RetryPolicy::default();
        let delays: Vec<_> = (1..=8)
            .map(|failed| policy.delay(failed, 0.0).as_millis())
            .collect();
        assert_eq!(delays, [500, 1000, 2000, 4000, 8000, 16000, 30000, 30000]);
        assert_eq!(policy.delay(u32::MAX, 0.0), policy.max());
    }

    #[test]
    fn the_random_delay_is_within_the_jitter() {
        let policy = RetryPolicy::default();
        for _ in 0..100 {
            let delay = policy.random_delay(3);
            assert!(delay > Duration::from_millis(1600), "{delay:?}");
            assert!(delay <= Duration::from_secs(2), "{delay:?}");
        }
    }

    #[test]
    fn the_delay_is_shortened_by_up_to_a_fifth() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.delay(1, 0.5), Duration::from_millis(450));
        assert_eq!(policy.delay(1, 1.0), Duration::from_millis(400));
        assert_eq!(policy.delay(1, 7.0), Duration::from_millis(400));
        assert_eq!(policy.delay(9, 1.0), Duration::from_secs(24));
    }

    #[test]
    fn a_sample_out_of_range_is_taken_as_the_nearest_end_and_nan_as_none() {
        let policy = RetryPolicy::default();
        for (sample, millis) in [
            (f64::NAN, 500),
            (-f64::NAN, 500),
            (f64::NEG_INFINITY, 500),
            (-0.5, 500),
            (-0.0, 500),
            (1.5, 400),
            (f64::INFINITY, 400),
            (f64::MAX, 400),
        ] {
            assert_eq!(
                policy.delay(1, sample),
                Duration::from_millis(millis),
                "sample {sample}"
            );
        }
    }

    #[test]
    fn the_jitter_is_a_fraction_that_varies() {
        let values: Vec<_> = (0..16).map(|_| jitter()).collect();
        assert!(values.iter().all(|value| (0.0..1.0).contains(value)));
        assert!(values.iter().any(|value| *value != values[0]));
    }

    fn millis(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// The delays after one failed attempt and more, with the sample 0, in microseconds.
    fn delays(policy: &RetryPolicy, count: u32) -> Vec<u128> {
        (1..=count)
            .map(|failed| policy.delay(failed, 0.0).as_micros())
            .collect()
    }

    #[test]
    fn each_override_keeps_the_parameters_it_does_not_set() {
        let default = RetryPolicy::default();

        let policy = default.with_backoff(millis(200), Duration::from_secs(5));
        assert_eq!(policy.initial(), millis(200));
        assert_eq!(policy.max(), Duration::from_secs(5));
        let expected = RetryPolicy {
            initial: millis(200),
            max: Duration::from_secs(5),
            ..default
        };
        assert_eq!(policy, expected);

        let policy = default.with_factor(3.0);
        assert_eq!(
            policy,
            RetryPolicy {
                factor: 3.0,
                ..default
            }
        );

        let policy = default.with_jitter(0.5);
        assert_eq!(
            policy,
            RetryPolicy {
                jitter: 0.5,
                ..default
            }
        );

        let policy = default.with_stable_after(Duration::from_secs(5));
        let expected = RetryPolicy {
            stable_after: Duration::from_secs(5),
            ..default
        };
        assert_eq!(policy, expected);

        // Zero is a stable uptime too.
        let policy = default.with_stable_after(Duration::ZERO);
        assert!(policy.is_stable(Duration::ZERO));

        // All of them together, and the least gap stays.
        let policy = default
            .with_backoff(millis(100), millis(900))
            .with_factor(1.5)
            .with_jitter(0.1)
            .with_stable_after(Duration::from_secs(10));
        assert_eq!(policy.initial(), millis(100));
        assert_eq!(policy.max(), millis(900));
        assert!((policy.factor() - 1.5).abs() < f64::EPSILON);
        assert!((policy.jitter() - 0.1).abs() < f64::EPSILON);
        assert_eq!(policy.stable_after(), Duration::from_secs(10));
        assert_eq!(policy.min_gap(), millis(50));
    }

    #[test]
    fn the_default_keeps_the_numbers_of_the_library_after_an_override() {
        let _policy = RetryPolicy::default()
            .with_backoff(millis(100), millis(200))
            .with_factor(4.0)
            .with_jitter(1.0)
            .with_stable_after(Duration::ZERO);
        let default = RetryPolicy::default();
        assert_eq!(default.initial(), millis(500));
        assert_eq!(default.max(), Duration::from_secs(30));
        assert!((default.factor() - 2.0).abs() < f64::EPSILON);
        assert!((default.jitter() - 0.2).abs() < f64::EPSILON);
        assert_eq!(default.stable_after(), Duration::from_secs(30));
        assert_eq!(default.min_gap(), millis(50));
    }

    #[test]
    fn delays_out_of_range_are_taken_to_the_nearest_allowed_value() {
        let default = RetryPolicy::default();
        // An initial delay below the least gap is the least gap.
        let policy = default.with_backoff(millis(10), Duration::from_secs(1));
        assert_eq!(policy.initial(), millis(50));
        let policy = default.with_backoff(Duration::ZERO, Duration::ZERO);
        assert_eq!((policy.initial(), policy.max()), (millis(50), millis(50)));
        // A maximum below the initial delay is the initial delay: every delay is the same.
        let policy = default.with_backoff(Duration::from_secs(2), Duration::from_secs(1));
        assert_eq!(policy.max(), Duration::from_secs(2));
        assert_eq!(delays(&policy, 4), [2_000_000; 4]);
    }

    #[test]
    fn a_factor_below_one_is_one() {
        for factor in [0.5, 0.0, -1.0, f64::NEG_INFINITY] {
            let policy = RetryPolicy::default().with_factor(factor);
            assert!((policy.factor() - 1.0).abs() < f64::EPSILON, "{factor}");
            assert_eq!(delays(&policy, 3), [500_000; 3], "{factor}");
        }
    }

    #[test]
    fn a_jitter_out_of_range_is_the_nearest_end() {
        for (jitter, expected) in [
            (-0.5, 0.0),
            (f64::NEG_INFINITY, 0.0),
            (1.5, 1.0),
            (f64::INFINITY, 1.0),
        ] {
            let policy = RetryPolicy::default().with_jitter(jitter);
            assert!(
                (policy.jitter() - expected).abs() < f64::EPSILON,
                "{jitter}"
            );
        }
    }

    #[test]
    fn nan_leaves_the_factor_and_the_jitter_as_they_were() {
        let default = RetryPolicy::default();
        for nan in [f64::NAN, -f64::NAN] {
            assert_eq!(default.with_factor(nan), default);
            assert_eq!(default.with_jitter(nan), default);
            // Also after an earlier override.
            let policy = default.with_factor(3.0).with_factor(nan);
            assert!((policy.factor() - 3.0).abs() < f64::EPSILON);
            let policy = default.with_jitter(0.5).with_jitter(nan);
            assert!((policy.jitter() - 0.5).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn the_delay_grows_by_the_factor() {
        let policy = RetryPolicy::default().with_factor(1.0);
        assert_eq!(delays(&policy, 5), [500_000; 5]);
        assert_eq!(policy.delay(u32::MAX, 0.0), millis(500));

        let policy = RetryPolicy::default().with_factor(1.5);
        assert_eq!(delays(&policy, 4), [500_000, 750_000, 1_125_000, 1_687_500]);

        let policy = RetryPolicy::default().with_factor(3.0);
        assert_eq!(
            delays(&policy, 6),
            [
                500_000, 1_500_000, 4_500_000, 13_500_000, 30_000_000, 30_000_000
            ]
        );
    }

    #[test]
    fn a_factor_close_to_one_reaches_the_maximum() {
        // Without a cap on the number of attempts: 1.0001 needs about 41 000 to grow 60 times.
        let policy = RetryPolicy::default().with_factor(1.0001);
        assert!(policy.delay(33, 0.0) < millis(502));
        assert_eq!(policy.delay(50_000, 0.0), policy.max());
        assert_eq!(policy.delay(u32::MAX, 0.0), policy.max());
    }

    #[test]
    fn an_infinite_factor_goes_from_the_initial_delay_to_the_maximum() {
        let policy = RetryPolicy::default().with_factor(f64::INFINITY);
        assert!(policy.factor().is_infinite());
        assert_eq!(delays(&policy, 3), [500_000, 30_000_000, 30_000_000]);
        assert_eq!(policy.delay(u32::MAX, 0.0), policy.max());
    }

    #[test]
    fn without_jitter_the_sample_changes_nothing() {
        let policy = RetryPolicy::default().with_jitter(0.0);
        for sample in [0.0, 0.5, 0.999_999, 1.0] {
            assert_eq!(policy.delay(1, sample), millis(500), "{sample}");
            assert_eq!(policy.delay(3, sample), millis(2000), "{sample}");
        }
    }

    #[test]
    fn a_delay_is_never_shorter_than_the_least_gap() {
        let policy = RetryPolicy::default().with_jitter(1.0);
        assert_eq!(policy.delay(1, 0.999_999), millis(50));
        assert_eq!(policy.delay(1, 1.0), millis(50));
        assert_eq!(policy.delay(1, 0.5), millis(250));
        let policy = policy.with_backoff(millis(50), millis(50));
        for _ in 0..100 {
            assert_eq!(policy.random_delay(1), millis(50));
        }
    }

    #[test]
    fn a_delay_too_long_for_a_duration_is_the_maximum() {
        let policy = RetryPolicy::default().with_backoff(Duration::MAX, Duration::MAX);
        assert_eq!(policy.delay(1, 0.0), Duration::MAX);
        assert_eq!(policy.delay(u32::MAX, 0.0), Duration::MAX);
        assert!(policy.random_delay(u32::MAX) > Duration::from_secs(u64::MAX / 2));
        let policy = policy.with_factor(f64::INFINITY);
        assert_eq!(policy.delay(u32::MAX, 0.0), Duration::MAX);
    }

    #[tokio::test]
    async fn a_backoff_after_a_policy_keeps_the_rest_of_the_policy() {
        let metadata = crate::DriverMetadata::new("example", "Example", "1.0.0").unwrap();
        let integration = crate::Integration::builder(metadata)
            .listen(([127, 0, 0, 1], 0))
            .mdns(false)
            .bind()
            .await
            .unwrap();
        let handle = integration.handle();
        let run = tokio::spawn(integration.run_until(std::future::pending()));
        let tv = handle.add_device("tv").await.unwrap();

        let policy = RetryPolicy::default()
            .with_factor(3.0)
            .with_jitter(0.5)
            .with_stable_after(Duration::from_secs(5));
        let supervisor = Supervisor::new(&tv)
            .policy(policy)
            .backoff(millis(100), Duration::from_secs(2));
        let expected = policy.with_backoff(millis(100), Duration::from_secs(2));
        assert_eq!(supervisor.policy, expected);
        assert!((supervisor.policy.factor() - 3.0).abs() < f64::EPSILON);

        // The whole policy replaces what was set before it.
        let supervisor = Supervisor::new(&tv)
            .backoff(millis(100), Duration::from_secs(2))
            .stable_after(Duration::ZERO)
            .policy(policy);
        assert_eq!(supervisor.policy, policy);

        // Without a setting, the default.
        assert_eq!(Supervisor::new(&tv).policy, RetryPolicy::default());
        run.abort();
    }
}
