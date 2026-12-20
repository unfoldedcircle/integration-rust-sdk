# Design

See proposal.md for the motivation.

## Context

### Current State Analysis (commit `3c871f4`)

All of the retry policy is in `crates/ucr-integration/src/supervisor.rs` (599 lines).

- Five constants hold the default policy (`supervisor.rs:105-115`): `INITIAL_DELAY` 500 ms,
  `MIN_GAP` 50 ms, `MAX_DELAY` 30 s, `STABLE_AFTER` 30 s, `JITTER` 0.2. `RELEASE_GRACE` (5 s,
  `supervisor.rs:113`) is not part of the policy.
- `RetryPolicy` (`supervisor.rs:150-157`) is `Debug, Clone, Copy, PartialEq` with five private
  fields: `initial`, `max`, `min_gap`, `stable_after`, `jitter`. `Default` is its only
  constructor (`supervisor.rs:159-169`). Its rustdoc calls it "to read" (`supervisor.rs:131`).
- Five getters (`supervisor.rs:172-197`), `delay` (`supervisor.rs:205-214`), `random_delay`
  (`supervisor.rs:217-219`) and `is_stable` (`supervisor.rs:222-224`). No setter.
- `delay` doubles: `2_f64.powi(failed.saturating_sub(1).min(32))` (`supervisor.rs:206`), takes the
  minimum with `max`, shortens by `sample × jitter` with `sample` clamped to `0.0..=1.0` and `NaN`
  as `0.0` (`supervisor.rs:208-213`), and converts with `Duration::from_secs_f64`, which panics on
  a value a `Duration` cannot hold (`supervisor.rs:213`).
- `Supervisor` (`supervisor.rs:228-233`) holds a `RetryPolicy` and `release_grace`. `backoff`
  (`supervisor.rs:248-252`) sets `initial` to at least `min_gap` and `max` to at least `initial`;
  `stable_after` (`supervisor.rs:258-261`) takes any uptime, zero included.
- The supervisor reads its policy in three places: `is_stable` (`supervisor.rs:389`), the gap of
  `min_gap` after an attempt (`supervisor.rs:395`, `supervisor.rs:419`) and `random_delay`
  (`supervisor.rs:398`). It waits with `sleep_until(since + delay)` (`supervisor.rs:406`); the
  `+` of a `tokio::time::Instant` panics when it overflows, which `backoff(Duration::MAX, ..)`
  reaches today.
- Unit tests of the policy: six in `supervisor.rs:531-598`. End-to-end tests of the supervisor
  with the test Remote: 13 in `crates/ucr-integration/tests/supervisor.rs`; 9 of them call
  `backoff` and 2 call `stable_after` (`tests/supervisor.rs:148-487`).
- No example and no template uses `RetryPolicy` or `backoff`.
- Docs that name the fixed doubling or the read-only type: the module documentation
  (`supervisor.rs:68-87`), the book (`docs/book/devices.md:254-299`, "When it tries again" and
  "Retrying without a supervisor"), the living spec (`openspec/specs/connection-supervisor/spec.md:52`
  and `:125`), and the `RetryPolicy` entry of `CHANGELOG.md:53-56`.
- No ADR in `docs/adr/` fixes the retry policy or the rule that it is only to read. The rule is
  in the archived change `2026-12-17-retry-policy` (its design, Non-Goals) and in the living spec.

## Goals / Non-Goals

**Goals:** a driver chooses its retry parameters, each one optional, for its own state machine or
for a supervisor; nothing changes for a driver that sets nothing.

**Non-Goals:** setting the 50 ms least gap; a policy per attempt or per connection kind (a driver
with several connections builds one policy each); a random source of the driver; setting the
release grace through the policy (it stays on the `Supervisor`).

## Decisions

### The API

```rust
impl RetryPolicy {
    /// How much each delay grows after a further failed attempt: 2.0 by default.
    pub fn factor(&self) -> f64;
    /// The delay before the second attempt and the longest delay. An initial delay below
    /// 50 ms is taken as 50 ms, a maximum below the initial delay as the initial delay.
    pub fn with_backoff(self, initial: Duration, max: Duration) -> Self;
    /// The growth factor. Below 1.0 is taken as 1.0; NaN leaves the factor as it was.
    pub fn with_factor(self, factor: f64) -> Self;
    /// The largest part by which a delay is shortened at random. Clamped to 0.0..=1.0; NaN
    /// leaves the jitter as it was.
    pub fn with_jitter(self, jitter: f64) -> Self;
    /// How long a connection has to be up to count as stable. Any value, zero included.
    pub fn with_stable_after(self, uptime: Duration) -> Self;
}

impl Supervisor {
    /// Sets the whole policy. `backoff` and `stable_after` change the same fields.
    pub fn policy(self, policy: RetryPolicy) -> Self;
}
```

A driver with its own state machine:

```rust
use std::time::Duration;
use ucr_integration::supervisor::RetryPolicy;

let policy = RetryPolicy::default()
    .with_backoff(Duration::from_millis(500), Duration::from_secs(5))
    .with_factor(2.0);
assert_eq!(policy.delay(4, 0.0), Duration::from_secs(4));
assert_eq!(policy.delay(5, 0.0), Duration::from_secs(5));
assert_eq!(policy.jitter(), RetryPolicy::default().jitter());
```

A supervisor: `Supervisor::new(&tv).policy(policy).run(connect)`.

Additive: new methods only, no changed signature, no new field visible outside. Not breaking.

### Decisions and alternatives

- **Overrides on the value, not a builder type.** `RetryPolicy` is `Copy`; each `with_` method
  takes and returns it. Each parameter is optional by not calling its method. The `with_` prefix
  is needed because the getters already have the plain names (`initial()`, `jitter()`, ...); the
  library uses it for options of a value elsewhere (`with_press_and_hold`, `with_attributes`).
  Rejected: a `RetryPolicyBuilder` (a second type for five values), public fields (the floor and
  the clamps could not be kept), a constructor with five `Option`s (hard to read at the call).
- **`with_backoff` takes both delays,** as `Supervisor::backoff` does, so the rule "max is at least
  the initial delay" is applied to a pair the driver gave together, never against a value from an
  earlier call. Rejected: `with_initial` and `with_max` (the result would depend on their order).
- **Out of range is clamped, never an error.** Same rule as `Supervisor::backoff` and the `sample`
  of `delay`: initial below 50 ms → 50 ms; max below initial → initial; factor below 1.0 (also
  `-inf`) → 1.0; jitter below 0.0 → 0.0, above 1.0 (also `+inf`) → 1.0. A factor of `+inf` is
  allowed: the delay goes from the initial one to the maximum. Rejected: `Result` (a driver would
  handle an error for a value it can only get wrong in code) and panics (the library must not
  panic because of a driver's value).
- **`NaN` leaves the parameter as it was.** It has no nearest allowed value. Keeping the value
  (the library's default unless the driver set one before) is the same rule as for a parameter
  the driver did not set. Rejected: 1.0 for the factor (a policy with a small initial delay would
  retry at that delay forever) and 0.0 for the jitter (a choice the driver did not make).
- **The factor replaces the doubling in `delay`:** `initial × factor^(failed − 1)`, at most `max`,
  shortened by `sample × jitter`, at least `min_gap`. The exponent is no longer capped at 32: with
  a factor close to 1.0 the cap would stop the growth below the maximum. It is capped at
  `i32::MAX` for `powi`; a product that overflows to infinity is the maximum. With the factor at
  least 1.0 and the initial delay at least 50 ms the product is never `NaN`.
- **`delay` never returns less than the least gap.** With a jitter of 1.0 the delay could be zero;
  a driver with its own state machine would retry without a pause. The supervisor waits at least
  `min_gap` after an attempt anyway, so this only adds the floor for drivers without one. With
  the default policy the shortest delay is 400 ms and nothing changes.
- **A result a `Duration` cannot hold is the maximum.** `Duration::try_from_secs_f64` instead of
  `from_secs_f64`; on an error `delay` returns `max`, which a `Duration` holds.
- **The supervisor does not overflow its deadline.** `since.checked_add(delay)`; without a deadline
  it waits only for a wake or a retry, as after refused credentials. This fixes a panic that
  `backoff(Duration::MAX, Duration::MAX)` reaches today.
- **`Supervisor::policy` sets the whole policy; `backoff` and `stable_after` stay** and become
  shorthands: `self.policy = self.policy.with_backoff(initial, max)` and
  `self.policy = self.policy.with_stable_after(uptime)`. The last call wins for the fields it
  sets. Rejected: deprecating them (they are the short way for the common case, and the tests and
  existing drivers use them).
- **`min_gap` stays 50 ms and has no setter.** "Never a tight loop" holds for every policy.
- **The default is unchanged:** `RetryPolicy::default()` gets `factor: 2.0`; the other numbers stay.
  A driver that sets nothing gets the same delays as before. A driver that set a `backoff` below
  62.5 ms may see a first delay up to 10 ms longer because of the floor.

## Bounds

| Parameter | Default | Allowed | Beyond the bound |
| --- | --- | --- | --- |
| initial delay | 500 ms | 50 ms .. `Duration::MAX` | below 50 ms → 50 ms |
| maximum delay | 30 s | initial .. `Duration::MAX` | below initial → initial |
| growth factor | 2.0 | 1.0 .. `+inf` | below 1.0 → 1.0; `NaN` → unchanged |
| jitter | 0.2 | 0.0 ..= 1.0 | nearest end; `NaN` → unchanged |
| stable uptime | 30 s | any, zero included | — |
| least gap | 50 ms | fixed | not settable |
| a delay | — | least gap .. maximum | below the gap → the gap; not representable → the maximum |

No queue, buffer or message size is added.

## Risks / Trade-offs

Failure Mode Analysis (the change touches reconnects):

- [A driver sets a jitter of 1.0 and gets delays near zero] → `delay` returns at least 50 ms; the
  supervisor also waits 50 ms after each attempt.
- [A driver sets a factor of 1.0 and a 50 ms initial delay: an attempt every 50 ms while the
  device is off] → allowed on purpose, the driver chose it; the floor keeps it from a tight loop.
  The rustdoc of `with_factor` says that a factor of 1.0 keeps the initial delay.
- [A huge delay overflows the deadline of the supervisor and its task panics] → `checked_add`;
  without a deadline it waits for a wake or a retry. Covered by a test.
- [A huge or infinite product in `delay` panics in `Duration::from_secs_f64`] →
  `try_from_secs_f64`, the maximum on error. Covered by a test.
- [`NaN` in a setting makes every delay `NaN`] → `NaN` leaves the parameter unchanged.
- [A driver copies the numbers out of the default and gets out of step with the library] → as
  today, the rustdoc and the book say to start from `RetryPolicy::default()` at run time and set
  only what the driver means to change.
- [Calls on a `Supervisor` in a surprising order: `backoff` then `policy` drops the backoff] → the
  rustdoc of `policy` says that it replaces the whole policy, and of `backoff` and
  `stable_after` that they change the policy set so far.

## Migration Plan

- Nothing to migrate: the change is additive and the defaults are the same.
- Implemented in one pull request after this plan is merged.
- Verification: unit tests of `RetryPolicy` in `supervisor.rs`; end-to-end tests of the supervisor
  with the test Remote of `ucr-integration-testing` in `tests/supervisor.rs`; the doc examples.
  The gates of the project context, with the default features, `--no-default-features` and
  `--all-features` (the supervisor is not behind a feature). No Remote is needed.
- Rollback: revert the pull request; drivers that call the new methods stop compiling, others are
  not affected.
