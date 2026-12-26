//! Capability `connection-supervisor`.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use ucr_integration::DeviceHandle;
use ucr_integration::entity::{
    CommandError, EntityHandle, Switch, SwitchCommand, SwitchState, VoiceAssistant,
};
use ucr_integration::supervisor::{ConnectError, Link, RetryPolicy, Supervisor};
use ucr_integration::voice::VoiceError;
use ucr_integration_testing::TestRemote;

const SILENCE: Duration = Duration::from_millis(150);
const SOON: Duration = Duration::from_secs(2);

async fn ignore(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
    Ok(())
}

/// A driver with the device `tv` and its entity `power`, which is on.
async fn driver() -> (Driver, DeviceHandle) {
    let driver = Driver::start().await;
    let tv = driver.handle.add_device("tv").await.unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let power = Switch::entity("power", "Power").with_attributes(SwitchState::On);
    tv.add_entity(power, handler).await.unwrap();
    (driver, tv)
}

/// A Remote that uses the device.
async fn remote(driver: &Driver) -> TestRemote {
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    // Read before the subscription, so that it sends the state as an event.
    remote.request("get_entity_states", None).await.unwrap();
    let ids = json!({ "entity_ids": ["power"] });
    let response = remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(response["code"], 200);
    // The state the entity has when the Remote subscribes, before the device is used.
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "power");
    remote
}

/// The state of the driver itself, which a supervisor never changes.
async fn device_state(remote: &mut TestRemote) -> String {
    remote.send_request("get_device_state", None).await.unwrap();
    let event = remote.expect_event("device_state").await.unwrap();
    event["msg_data"]["state"].as_str().unwrap().to_owned()
}

/// The states of the entity in the events until the driver is silent. Any other event has
/// to be the unchanged state of the driver.
async fn entity_states(remote: &mut TestRemote) -> Vec<Value> {
    let mut states = Vec::new();
    while let Ok(message) = tokio::time::timeout(SILENCE, remote.next_message()).await {
        let message = message.unwrap();
        if message["msg"] == "entity_change" {
            states.push(message["msg_data"]["attributes"]["state"].clone());
        } else {
            assert_eq!(message["msg"], "device_state", "{message}");
            assert_eq!(message["msg_data"]["state"], "CONNECTED", "{message}");
        }
    }
    states
}

async fn entity_state(remote: &mut TestRemote) -> Value {
    let event = remote.expect_event("entity_change").await.unwrap();
    event["msg_data"]["attributes"]["state"].clone()
}

/// What a connect function reports to its test.
type Reports = mpsc::UnboundedReceiver<&'static str>;

async fn next(reports: &mut Reports) -> &'static str {
    let report = tokio::time::timeout(SOON, reports.recv()).await;
    report.expect("a report in time").unwrap()
}

async fn nothing(reports: &mut Reports) {
    let report = tokio::time::timeout(SILENCE, reports.recv()).await;
    assert!(report.is_err(), "unexpected report: {report:?}");
}

fn unreachable() -> ConnectError {
    ConnectError::Unreachable("no answer".into())
}

/// Connects, and stays until it is released.
async fn stay(link: Link, report: mpsc::UnboundedSender<&'static str>) -> Result<(), ConnectError> {
    link.connected().await;
    report.send("connected").unwrap();
    loop {
        tokio::select! {
            () = link.released() => break,
            () = link.woken() => report.send("woken").unwrap(),
        }
    }
    report.send("closed").unwrap();
    Ok(())
}

#[tokio::test]
async fn the_device_is_connected_while_a_remote_uses_it() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv).run(move |link| stay(link, report.clone()));
    nothing(&mut reports).await;

    // The entity keeps its state while the device connects: nothing is sent.
    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    assert!(entity_states(&mut remote).await.is_empty());

    // Standby closes the connection, and the entity keeps its state.
    remote.send_event("enter_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "closed");
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "connected");
    // The device connected again, and the entity kept its state all the time.
    let states = entity_states(&mut remote).await;
    assert!(states.is_empty(), "{states:?}");
    // The driver itself was connected all the time.
    assert_eq!(device_state(&mut remote).await, "CONNECTED");

    // A second Remote: the connect function is told, and stays.
    let _second = self::remote(&driver).await;
    assert_eq!(next(&mut reports).await, "woken");
    nothing(&mut reports).await;

    // The device is removed.
    tv.remove().await.unwrap();
    assert_eq!(next(&mut reports).await, "closed");
}

#[tokio::test]
async fn a_device_that_cannot_be_reached_is_tried_again_with_a_growing_delay() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(std::sync::Mutex::new(Vec::new()));
    let times = started.clone();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(200), Duration::from_secs(1))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            times.lock().unwrap().push(Instant::now());
            let report = report.clone();
            async move {
                match attempt {
                    0..3 => Err(unreachable()),
                    _ => stay(link, report).await,
                }
            }
        });

    // Connecting or unreachable: the entity is unavailable until an attempt succeeds, and
    // the driver itself stays connected.
    let mut remote = remote(&driver).await;
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    assert_eq!(device_state(&mut remote).await, "CONNECTED");
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_states(&mut remote).await, ["ON"]);

    // 200 ms, 400 ms and 800 ms, each shortened by up to a fifth.
    let started = started.lock().unwrap().clone();
    let delays: Vec<_> = started.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(delays.len(), 3);
    for (delay, full) in delays.iter().zip([200, 400, 800]) {
        let full = Duration::from_millis(full);
        assert!(*delay >= full * 4 / 5, "{delays:?}");
        assert!(*delay < full + Duration::from_millis(150), "{delays:?}");
    }
}

/// Runs a supervisor whose connect function fails three times, and returns the delays between
/// the starts of the attempts.
async fn delays_of(supervisor: impl FnOnce(&DeviceHandle) -> Supervisor) -> Vec<Duration> {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(std::sync::Mutex::new(Vec::new()));
    let times = started.clone();
    supervisor(&tv).run(move |link| {
        let attempt = attempts.fetch_add(1, Ordering::Relaxed);
        times.lock().unwrap().push(Instant::now());
        let report = report.clone();
        async move {
            match attempt {
                0..3 => Err(unreachable()),
                _ => stay(link, report).await,
            }
        }
    });
    let _remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    let started = started.lock().unwrap().clone();
    started.windows(2).map(|w| w[1] - w[0]).collect()
}

/// Each delay is the full one, shortened by up to a fifth.
fn assert_delays(delays: &[Duration], full: [u64; 3]) {
    assert_eq!(delays.len(), 3);
    for (delay, full) in delays.iter().zip(full) {
        let full = Duration::from_millis(full);
        assert!(*delay >= full * 4 / 5, "{delays:?}");
        assert!(*delay < full + Duration::from_millis(150), "{delays:?}");
    }
}

#[tokio::test]
async fn a_supervisor_waits_with_the_policy_of_the_driver() {
    // A growth factor of three: 100 ms, 300 ms and 900 ms.
    let policy = RetryPolicy::default()
        .with_backoff(Duration::from_millis(100), Duration::from_secs(2))
        .with_factor(3.0);
    let delays = delays_of(|tv| Supervisor::new(tv).policy(policy)).await;
    assert_delays(&delays, [100, 300, 900]);
}

#[tokio::test]
async fn a_backoff_after_the_policy_keeps_its_growth_factor() {
    // Only the delays of the supervisor; the factor of three is the policy's.
    let policy = RetryPolicy::default().with_factor(3.0);
    let delays = delays_of(|tv| {
        Supervisor::new(tv)
            .policy(policy)
            .backoff(Duration::from_millis(100), Duration::from_secs(2))
    })
    .await;
    assert_delays(&delays, [100, 300, 900]);
}

#[tokio::test]
async fn a_new_policy_applies_from_the_next_delay() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_millis(100), Duration::from_secs(60))
        .run(move |_| {
            report.send(Instant::now()).unwrap();
            async { Err(unreachable()) }
        });
    let attempt = async |reports: &mut mpsc::UnboundedReceiver<Instant>| {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempt.expect("an attempt in time").unwrap()
    };

    // Attempts at once, after 100 and after 200 ms: then a delay of 400 ms runs.
    let _remote = remote(&driver).await;
    let mut started = Vec::new();
    for _ in 0..3 {
        started.push(attempt(&mut reports).await);
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    // The new delays are 50 ms each; the old ones would grow to 800 ms.
    let policy = RetryPolicy::default().with_backoff(Duration::ZERO, Duration::ZERO);
    supervisor.set_policy(policy);
    started.push(attempt(&mut reports).await);
    started.push(attempt(&mut reports).await);

    // The delay that ran is kept, the next one is the new policy's.
    let kept = started[3] - started[2];
    assert!(kept >= Duration::from_millis(320), "{kept:?}");
    let next = started[4] - started[3];
    assert!(next < Duration::from_millis(300), "{next:?}");

    // A delay of a minute and a retry: the attempt at once, then no more.
    let long = Duration::from_secs(60);
    supervisor.set_policy(RetryPolicy::default().with_backoff(long, long));
    let retried = Instant::now();
    supervisor.retry();
    let after = reports_until_silent(&mut reports).await;
    // An attempt of the short delays may have started before the retry.
    assert!(matches!(after.len(), 1 | 2), "{after:?}");
    assert!(after.last().unwrap().duration_since(retried) < Duration::from_millis(150));
    nothing_more(&mut reports).await;
}

async fn nothing_more(reports: &mut mpsc::UnboundedReceiver<Instant>) {
    let report = tokio::time::timeout(Duration::from_millis(500), reports.recv()).await;
    assert!(report.is_err(), "unexpected attempt");
}

#[tokio::test]
async fn a_delay_too_long_for_the_timer_waits_for_a_retry() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::MAX, Duration::MAX)
        .run(move |_| {
            report.send("attempt").unwrap();
            async { Err(unreachable()) }
        });

    let _remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;
    // The supervisor did not panic: a retry makes the next attempt.
    supervisor.retry();
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;
}

#[tokio::test]
async fn a_wake_or_a_retry_ends_the_wait() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |_| {
            report.send("attempt").unwrap();
            async { Err(unreachable()) }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    supervisor.retry();
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    // The Remote sleeps: nothing. It wakes up: an attempt at once.
    remote.send_event("enter_standby", None).await.unwrap();
    nothing(&mut reports).await;
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");
    nothing(&mut reports).await;

    // A second Remote starts to use the device.
    let _second = self::remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
}

#[tokio::test]
async fn a_wake_after_the_delay_starts_the_delays_over() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(100), Duration::from_secs(2))
        .run(move |_| {
            report.send(Instant::now()).unwrap();
            async { Err(unreachable()) }
        });
    let attempt = async |reports: &mut mpsc::UnboundedReceiver<Instant>| {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempt.expect("an attempt in time").unwrap()
    };

    // Attempts at once, after 100, 200 and 400 ms: the next waits 800 ms.
    let mut remote = remote(&driver).await;
    for _ in 0..4 {
        attempt(&mut reports).await;
    }
    // The Remote sleeps through the end of that delay, and wakes up.
    remote.send_event("enter_standby", None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1_000)).await;
    remote.send_event("exit_standby", None).await.unwrap();
    let woken = attempt(&mut reports).await;
    // The delays start over: 100 ms, not 1.6 s.
    let next = attempt(&mut reports).await;
    assert!(
        next - woken < Duration::from_millis(500),
        "{:?}",
        next - woken
    );
}

/// Runs a supervisor whose connect function takes `takes` and fails, and returns when each
/// attempt started and ended.
async fn timed_attempts(
    initial: Duration,
    takes: Duration,
    count: usize,
) -> Vec<(Instant, Instant)> {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(initial, Duration::from_secs(1))
        .run(move |_| {
            let report = report.clone();
            async move {
                let started = Instant::now();
                tokio::time::sleep(takes).await;
                report.send((started, Instant::now())).unwrap();
                Err(unreachable())
            }
        });
    let _remote = remote(&driver).await;
    let mut attempts = Vec::new();
    for _ in 0..count {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempts.push(attempt.expect("an attempt in time").unwrap());
    }
    attempts
}

#[tokio::test]
async fn attempts_are_never_made_in_a_tight_loop() {
    // No delay asked for: 50 ms at least between an attempt and the next.
    let attempts = timed_attempts(Duration::ZERO, Duration::ZERO, 4).await;
    for pair in attempts.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        assert!(gap >= Duration::from_millis(45), "{gap:?}");
    }
}

#[tokio::test]
async fn the_delay_counts_from_the_start_of_the_attempt() {
    // A connect that takes 300 ms with a delay of 200 ms: the next attempt follows after
    // the least gap, not 200 ms after the end.
    let attempts = timed_attempts(Duration::from_millis(200), Duration::from_millis(300), 2).await;
    let gap = attempts[1].0 - attempts[0].1;
    assert!(gap < Duration::from_millis(150), "{gap:?}");
    assert!(gap >= Duration::from_millis(45), "{gap:?}");
}

#[tokio::test]
async fn a_retry_while_an_attempt_runs_is_not_lost() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    let attempt_ends = release.clone();
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |_| {
            report.send("attempt").unwrap();
            let attempt_ends = attempt_ends.clone();
            // The first attempt fails when the test says so, with the old credentials.
            async move {
                attempt_ends.notified().await;
                Err(ConnectError::Unauthorized("old credentials".into()))
            }
        });

    let _remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    // New credentials while the attempt with the old ones runs.
    supervisor.retry();
    release.notify_one();
    // Refused credentials wait for a wake or a retry: the retry counts.
    assert_eq!(next(&mut reports).await, "attempt");
}

#[tokio::test]
async fn a_connect_that_is_not_up_ends_at_once_on_release() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    struct Ended(mpsc::UnboundedSender<&'static str>);
    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.send("ended");
        }
    }
    Supervisor::new(&tv).run(move |_| {
        report.send("attempt").unwrap();
        let ended = Ended(report.clone());
        // Hangs while it connects, and does not watch the release.
        async move {
            let _ended = ended;
            std::future::pending::<Result<(), ConnectError>>().await
        }
    });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "attempt");
    // A quick standby: the attempt ends at once, not after the grace of five seconds.
    remote.send_event("enter_standby", None).await.unwrap();
    let ended = Instant::now();
    assert_eq!(next(&mut reports).await, "ended");
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");
    assert!(
        ended.elapsed() < Duration::from_secs(1),
        "{:?}",
        ended.elapsed()
    );
}

#[tokio::test]
async fn refused_credentials_end_the_attempts() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let supervisor = Supervisor::new(&tv)
        .backoff(Duration::from_millis(10), Duration::from_millis(10))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            async move {
                if attempt < 2 {
                    report.send("refused").unwrap();
                    return Err(ConnectError::Unauthorized("wrong PIN".into()));
                }
                stay(link, report).await
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "refused");
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    nothing(&mut reports).await;

    // A wake tries once more.
    remote.send_event("enter_standby", None).await.unwrap();
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "refused");
    nothing(&mut reports).await;

    // The driver has new credentials.
    supervisor.retry();
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_state(&mut remote).await, "ON");
}

/// A Remote asks to connect, and the driver has handled it when this returns.
async fn ask_to_connect(remote: &mut TestRemote) {
    remote.send_event("connect", None).await.unwrap();
    // The driver handles the messages of a Remote in order.
    let response = remote.request("get_driver_version", None).await.unwrap();
    assert_eq!(response["code"], 200);
}

#[tokio::test]
async fn a_wake_during_a_refused_attempt_is_answered_by_it() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let refuse = Arc::new(tokio::sync::Notify::new());
    let refused = refuse.clone();
    let supervisor = Supervisor::new(&tv).run(move |_| {
        report.send("attempt").unwrap();
        let refused = refused.clone();
        async move {
            refused.notified().await;
            Err(ConnectError::Unauthorized("token rejected".into()))
        }
    });
    // The first `connect` of a session is not a wake, a later one is.
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    ask_to_connect(&mut remote).await;
    let ids = json!({ "entity_ids": ["power"] });
    remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");

    // A Remote asks to connect while the attempt runs: the attempt answers it.
    ask_to_connect(&mut remote).await;
    refuse.notify_one();
    nothing(&mut reports).await;

    // A wake and a request to connect right behind it, as a Remote that wakes up sends them.
    remote.send_event("enter_standby", None).await.unwrap();
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "attempt");
    ask_to_connect(&mut remote).await;
    refuse.notify_one();
    nothing(&mut reports).await;

    // A request to connect after the rejection tries again.
    ask_to_connect(&mut remote).await;
    assert_eq!(next(&mut reports).await, "attempt");
    // A retry of the driver during the attempt still makes the next one at once.
    supervisor.retry();
    refuse.notify_one();
    assert_eq!(next(&mut reports).await, "attempt");
}

#[tokio::test]
async fn a_stable_connection_that_ends_is_made_again_at_once() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .stable_after(Duration::ZERO)
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            async move {
                if attempt == 0 {
                    // The device closes the connection.
                    link.connected().await;
                    report.send("closed by the device").unwrap();
                    return Ok(());
                }
                stay(link, report).await
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "closed by the device");
    // At once, although the delay is a minute.
    assert_eq!(next(&mut reports).await, "connected");
    // The entity kept its state all the time.
    let states = entity_states(&mut remote).await;
    assert!(states.is_empty(), "{states:?}");
}

#[tokio::test]
async fn stable_connections_that_end_at_once_are_not_made_in_a_tight_loop() {
    // Every connection counts as stable, and each ends as soon as it is up.
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .stable_after(Duration::ZERO)
        .run(move |link| {
            let report = report.clone();
            async move {
                let started = Instant::now();
                link.connected().await;
                report.send((started, Instant::now())).unwrap();
                Ok(())
            }
        });
    let _remote = remote(&driver).await;
    let mut attempts = Vec::new();
    for _ in 0..4 {
        let attempt = tokio::time::timeout(SOON, reports.recv()).await;
        attempts.push(attempt.expect("an attempt in time").unwrap());
    }
    for pair in attempts.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        assert!(gap >= Duration::from_millis(45), "{gap:?}");
    }
}

#[tokio::test]
async fn a_connection_that_ends_too_soon_is_not_made_again_at_once() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv)
        .backoff(Duration::from_secs(60), Duration::from_secs(60))
        .run(move |link| {
            let report = report.clone();
            async move {
                link.connected().await;
                report.send("lost").unwrap();
                Err(unreachable())
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "lost");
    // Unreachable while the supervisor waits; connecting and connected change nothing.
    assert_eq!(entity_states(&mut remote).await, ["UNAVAILABLE"]);
    nothing(&mut reports).await;
}

#[tokio::test]
async fn a_function_that_panics_or_does_not_return_is_handled() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    let ended = Arc::new(AtomicBool::new(false));
    struct Ended(Arc<AtomicBool>);
    impl Drop for Ended {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let guard = ended.clone();
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(10), Duration::from_millis(10))
        .release_grace(Duration::from_millis(50))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            let report = report.clone();
            let guard = Ended(guard.clone());
            async move {
                let _guard = guard;
                assert!(attempt > 0, "the first attempt panics");
                link.connected().await;
                report.send("connected").unwrap();
                // Ignores its release.
                std::future::pending::<()>().await;
                Ok(())
            }
        });

    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    assert_eq!(entity_state(&mut remote).await, "ON");

    ended.store(false, Ordering::Relaxed);
    remote.send_event("enter_standby", None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(ended.load(Ordering::Relaxed));
    // Connected again when the Remote is back.
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "connected");
}

#[tokio::test]
async fn a_function_that_panics_before_its_future_is_a_failed_attempt() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    let attempts = Arc::new(AtomicUsize::new(0));
    Supervisor::new(&tv)
        .backoff(Duration::from_millis(10), Duration::from_millis(10))
        .run(move |link| {
            let attempt = attempts.fetch_add(1, Ordering::Relaxed);
            // Before the future, in the call of the function.
            assert!(attempt > 0, "the first call panics");
            let report = report.clone();
            async move {
                link.connected().await;
                report.send("connected").unwrap();
                link.released().await;
                Ok(())
            }
        });
    let mut remote = remote(&driver).await;
    // The supervisor goes on with the next attempt.
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(entity_state(&mut remote).await, "UNAVAILABLE");
    assert_eq!(entity_state(&mut remote).await, "ON");
}

/// A device that a Remote uses is removed: the supervisor ends, and does not call the
/// function again and again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removing_a_wanted_device_ends_the_supervisor() {
    let (driver, tv) = driver().await;
    let calls = Arc::new(AtomicUsize::new(0));
    let (report, mut reports) = mpsc::unbounded_channel();
    let counted = calls.clone();
    Supervisor::new(&tv).run(move |link| {
        counted.fetch_add(1, Ordering::SeqCst);
        let report = report.clone();
        async move {
            link.connected().await;
            report.send("connected").unwrap();
            link.released().await;
            Ok(())
        }
    });
    let mut wanted = tv.wanted();
    let _remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    assert!(wanted.get());

    tv.remove().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // The device was wanted when it was removed: the wait fails all the same.
    assert!(wanted.wait_for(true).await.is_err());
}

/// Forwards a connection of a Remote to the driver. While `frozen` is true, what the Remote
/// sends is held back, and then written in one piece: what a driver that was suspended with
/// the Remote finds in its socket when it goes on.
async fn proxy(
    to: std::net::SocketAddr,
    mut frozen: tokio::sync::watch::Receiver<bool>,
) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut remote, _) = listener.accept().await.unwrap();
        let mut driver = tokio::net::TcpStream::connect(to).await.unwrap();
        remote.set_nodelay(true).unwrap();
        driver.set_nodelay(true).unwrap();
        let (mut from_remote, mut to_remote) = remote.split();
        let (mut from_driver, mut to_driver) = driver.split();
        let up = async {
            let mut buffer = vec![0; 65536];
            let mut held = Vec::new();
            loop {
                tokio::select! {
                    read = from_remote.read(&mut buffer) => match read {
                        Ok(0) | Err(_) => break,
                        Ok(read) => held.extend_from_slice(&buffer[..read]),
                    },
                    changed = frozen.changed() => if changed.is_err() {
                        std::future::pending::<()>().await;
                    },
                }
                if !*frozen.borrow() && !held.is_empty() {
                    if to_driver.write_all(&held).await.is_err() {
                        break;
                    }
                    held.clear();
                }
            }
        };
        let down = async {
            let _ = tokio::io::copy(&mut from_driver, &mut to_remote).await;
        };
        tokio::select! {
            () = up => {}
            () = down => {}
        }
    });
    addr
}

/// A Remote that uses the device through a [`proxy`], and the switch that freezes it.
async fn frozen_remote(driver: &Driver) -> (TestRemote, tokio::sync::watch::Sender<bool>) {
    let (freeze, frozen) = tokio::sync::watch::channel(false);
    let addr = proxy(driver.addr, frozen).await;
    let mut remote = TestRemote::connect(addr).await.unwrap();
    let ids = json!({ "entity_ids": ["power"] });
    let response = remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(response["code"], 200);
    (remote, freeze)
}

/// The reports until there is none for a while.
async fn reports_until_silent<T>(reports: &mut mpsc::UnboundedReceiver<T>) -> Vec<T> {
    let mut seen = Vec::new();
    while let Ok(Some(report)) = tokio::time::timeout(SILENCE, reports.recv()).await {
        seen.push(report);
    }
    seen
}

/// `enter_standby` and `exit_standby` arrive together: whether the supervisor sees the device
/// not wanted for a moment depends on the scheduling. The connection is released in any case.
async fn a_standby_the_function_did_not_see(rounds: usize) {
    for round in 0..rounds {
        let (driver, tv) = driver().await;
        let (report, mut reports) = mpsc::unbounded_channel();
        Supervisor::new(&tv).run(move |link| stay(link, report.clone()));
        let (mut remote, freeze) = frozen_remote(&driver).await;
        assert_eq!(next(&mut reports).await, "connected");

        freeze.send(true).unwrap();
        remote.send_event("enter_standby", None).await.unwrap();
        remote.send_event("exit_standby", None).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        freeze.send(false).unwrap();
        let mut seen = reports_until_silent(&mut reports).await;
        // The old connection may hear of the wake before its release.
        seen.retain(|report| *report != "woken");
        assert_eq!(seen, ["closed", "connected"], "round {round}");
    }
}

#[tokio::test]
async fn a_standby_the_function_did_not_see_releases_the_connection() {
    a_standby_the_function_did_not_see(10).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_standby_the_function_did_not_see_releases_the_connection_on_threads() {
    a_standby_the_function_did_not_see(10).await;
}

/// `enter_standby` and then the command of the button that woke the Remote arrive together.
async fn the_command_that_wakes_the_remote(rounds: usize) {
    for round in 0..rounds {
        let driver = Driver::start().await;
        let tv = driver.handle.add_device("tv").await.unwrap();
        let (report, mut reports) = mpsc::unbounded_channel::<String>();
        let connection = Arc::new(AtomicUsize::new(0));
        let (commands, current) = (report.clone(), connection.clone());
        let handler = move |_: EntityHandle<Switch>, _: SwitchCommand| {
            let current = current.load(Ordering::SeqCst);
            commands
                .send(format!("command on connection {current}"))
                .unwrap();
            async { Ok::<_, CommandError>(()) }
        };
        let power = Switch::entity("power", "Power").with_attributes(SwitchState::On);
        tv.add_entity(power, handler).await.unwrap();
        Supervisor::new(&tv).run(move |link| {
            let (report, connection) = (report.clone(), connection.clone());
            async move {
                // A connection takes a moment.
                tokio::time::sleep(Duration::from_millis(30)).await;
                connection.fetch_add(1, Ordering::SeqCst);
                link.connected().await;
                report.send("connected".into()).unwrap();
                link.released().await;
                Ok(())
            }
        });
        let (mut remote, freeze) = frozen_remote(&driver).await;
        assert_eq!(reports.recv().await.unwrap(), "connected");

        freeze.send(true).unwrap();
        remote.send_event("enter_standby", None).await.unwrap();
        let command = json!({ "entity_type": "switch", "entity_id": "power", "cmd_id": "on" });
        let request = remote.send_request("entity_command", Some(command));
        let request = request.await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        freeze.send(false).unwrap();
        let response = remote.expect_response(request).await.unwrap();
        assert_eq!(response["code"], 200, "round {round}: {response}");
        let seen = reports_until_silent(&mut reports).await;
        let commands: Vec<_> = seen.iter().filter(|r| r.starts_with("command")).collect();
        assert_eq!(commands, ["command on connection 2"], "round {round}");
    }
}

#[tokio::test]
async fn the_command_that_wakes_the_remote_waits_for_the_next_connection() {
    the_command_that_wakes_the_remote(10).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_command_that_wakes_the_remote_waits_for_the_next_connection_on_threads() {
    the_command_that_wakes_the_remote(10).await;
}

/// The supervisor reported the end of the connection for a standby, and then `exit_standby`
/// and a command arrive together: what a driver that was suspended with the Remote finds.
async fn the_command_that_comes_with_the_wake(rounds: usize) {
    for round in 0..rounds {
        let driver = Driver::start().await;
        let tv = driver.handle.add_device("tv").await.unwrap();
        let (report, mut reports) = mpsc::unbounded_channel::<String>();
        let connection = Arc::new(AtomicUsize::new(0));
        let (commands, current) = (report.clone(), connection.clone());
        let handler = move |_: EntityHandle<Switch>, _: SwitchCommand| {
            let current = current.load(Ordering::SeqCst);
            commands
                .send(format!("command on connection {current}"))
                .unwrap();
            async { Ok::<_, CommandError>(()) }
        };
        let power = Switch::entity("power", "Power").with_attributes(SwitchState::On);
        tv.add_entity(power, handler).await.unwrap();
        Supervisor::new(&tv).run(move |link| {
            let (report, connection) = (report.clone(), connection.clone());
            async move {
                // A connection takes a moment.
                tokio::time::sleep(Duration::from_millis(30)).await;
                connection.fetch_add(1, Ordering::SeqCst);
                link.connected().await;
                report.send("connected".into()).unwrap();
                link.released().await;
                report.send("closed".into()).unwrap();
                Ok(())
            }
        });
        let (mut remote, freeze) = frozen_remote(&driver).await;
        assert_eq!(reports.recv().await.unwrap(), "connected");
        remote.send_event("enter_standby", None).await.unwrap();
        assert_eq!(reports.recv().await.unwrap(), "closed");
        // The supervisor reports the device as disconnected once the function returned.
        tokio::time::sleep(Duration::from_millis(50)).await;

        freeze.send(true).unwrap();
        remote.send_event("exit_standby", None).await.unwrap();
        let command = json!({ "entity_type": "switch", "entity_id": "power", "cmd_id": "on" });
        let request = remote.send_request("entity_command", Some(command));
        let request = request.await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        freeze.send(false).unwrap();
        let response = remote.expect_response(request).await.unwrap();
        assert_eq!(response["code"], 200, "round {round}: {response}");
        let seen = reports_until_silent(&mut reports).await;
        let commands: Vec<_> = seen.iter().filter(|r| r.starts_with("command")).collect();
        assert_eq!(commands, ["command on connection 2"], "round {round}");
    }
}

#[tokio::test]
async fn the_command_that_comes_with_the_wake_waits_for_the_connection() {
    the_command_that_comes_with_the_wake(10).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_command_that_comes_with_the_wake_waits_for_the_connection_on_threads() {
    the_command_that_comes_with_the_wake(10).await;
}

/// The voice button wakes the Remote: `enter_standby`, `exit_standby` and `voice_start` come
/// together, while the released connection is still being closed (#248).
#[tokio::test]
async fn a_voice_command_that_comes_with_the_wake_does_not_use_the_released_connection() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel::<String>();
    // The number of the connection that is open or being made; 0: none.
    let open = Arc::new(AtomicUsize::new(0));
    let (voice, current) = (report.clone(), open.clone());
    let assistant = VoiceAssistant::entity("assistant", "Assistant");
    tv.add_voice_assistant(assistant, move |_session| {
        let (voice, current) = (voice.clone(), current.clone());
        async move {
            let open = current.load(Ordering::SeqCst);
            voice
                .send(format!("voice with connection {open} open"))
                .unwrap();
            Ok::<_, VoiceError>(())
        }
    })
    .await
    .unwrap();
    let connections = Arc::new(AtomicUsize::new(0));
    Supervisor::new(&tv).run(move |link| {
        let (report, open, connections) = (report.clone(), open.clone(), connections.clone());
        async move {
            let number = connections.fetch_add(1, Ordering::SeqCst) + 1;
            open.store(number, Ordering::SeqCst);
            link.connected().await;
            report.send("connected".into()).unwrap();
            link.released().await;
            // Closing takes a moment, less than the grace after a wake.
            tokio::time::sleep(Duration::from_millis(100)).await;
            open.store(0, Ordering::SeqCst);
            Ok(())
        }
    });
    let mut remote = remote(&driver).await;
    assert_eq!(reports.recv().await.unwrap(), "connected");

    remote.send_event("enter_standby", None).await.unwrap();
    remote.send_event("exit_standby", None).await.unwrap();
    let start = json!({
        "entity_type": "voice_assistant",
        "entity_id": "assistant",
        "cmd_id": "voice_start",
        "params": { "session_id": 8 }
    });
    let response = remote.request("entity_command", Some(start)).await.unwrap();
    // The answer does not wait for the connection.
    assert_eq!(response["code"], 200, "{response}");
    let seen = reports_until_silent(&mut reports).await;
    let voice: Vec<_> = seen.iter().filter(|r| r.starts_with("voice")).collect();
    // The handler starts once the released connection is closed: with the next one or none.
    assert_eq!(voice.len(), 1, "{seen:?}");
    assert_ne!(voice[0], "voice with connection 1 open", "{seen:?}");
    assert!(seen.iter().any(|r| r == "connected"), "{seen:?}");
}

#[tokio::test]
async fn a_wake_cuts_the_grace_of_a_close_that_hangs() {
    let (driver, tv) = driver().await;
    let (report, mut reports) = mpsc::unbounded_channel();
    Supervisor::new(&tv).run(move |link| {
        let report = report.clone();
        async move {
            link.connected().await;
            report.send("connected").unwrap();
            link.released().await;
            report.send("closing").unwrap();
            // The other side does not answer anymore.
            std::future::pending::<()>().await;
            Ok(())
        }
    });
    let mut remote = remote(&driver).await;
    assert_eq!(next(&mut reports).await, "connected");
    remote.send_event("enter_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "closing");

    // Not the grace of five seconds, but a quarter of a second.
    let woken = Instant::now();
    remote.send_event("exit_standby", None).await.unwrap();
    assert_eq!(next(&mut reports).await, "connected");
    let elapsed = woken.elapsed();
    assert!(elapsed >= Duration::from_millis(200), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
}

/// A function that does not return after its release is ended. The supervisor waits until it
/// has stopped, so that nothing of it runs beside the next one, or sends anything after the
/// supervisor reported the end of its connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_function_that_was_ended_has_stopped_before_the_next_one_starts() {
    /// Counts a function as running until it is dropped.
    struct Running(Arc<AtomicUsize>);

    impl Drop for Running {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    let (driver, tv) = driver().await;
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let (report, mut reports) = mpsc::unbounded_channel();
    let (count, seen) = (running.clone(), most.clone());
    Supervisor::new(&tv)
        .release_grace(Duration::from_millis(10))
        .run(move |link| {
            let (running, most, report) = (count.clone(), seen.clone(), report.clone());
            async move {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                let _running = Running(running);
                link.connected().await;
                report.send("connected").unwrap();
                // It ignores its release, and is busy when it is ended.
                loop {
                    std::thread::sleep(Duration::from_millis(3));
                    tokio::task::yield_now().await;
                }
            }
        });

    let mut remote = remote(&driver).await;
    for _ in 0..8 {
        assert_eq!(next(&mut reports).await, "connected");
        remote.send_event("enter_standby", None).await.unwrap();
        remote.send_event("exit_standby", None).await.unwrap();
    }
    assert_eq!(next(&mut reports).await, "connected");
    assert_eq!(most.load(Ordering::SeqCst), 1);
}
