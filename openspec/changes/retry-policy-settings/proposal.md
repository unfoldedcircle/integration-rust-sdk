# Proposal

## Why

`supervisor::RetryPolicy` (#169) is only to read. A driver that runs its own connection state
machine, without a `Supervisor`, makes its connections itself but has to take the library's
delays: it cannot set the initial delay, the maximum, how fast the delay grows, the jitter or the
stable uptime. The growth is fixed to doubling, also for the `Supervisor`. The maintainers
decided on 2026-12-20 that a driver can choose these parameters, each one optional, and that the
default stays the library's.

## What Changes

- `RetryPolicy` gets a growth factor (`factor()`, 2.0 by default) and optional overrides that each
  return the policy: `with_backoff(initial, max)`, `with_factor(factor)`, `with_jitter(jitter)`,
  `with_stable_after(uptime)`. A parameter that is not set keeps the library's default.
- `delay(failed, sample)` multiplies by the factor instead of doubling, and never returns less
  than the 50 ms least gap.
- The 50 ms least gap between attempts stays fixed. No override sets it.
- Values out of range are taken to the nearest allowed value, as `Supervisor::backoff` does
  today. No errors, no panics.
- `Supervisor::policy(policy)` sets the whole policy. `backoff` and `stable_after` stay and are
  shorthands for the same fields.
- The default policy is unchanged: 0.5 s, then twice as long, up to 30 s, shortened by up to a
  fifth, 30 s stable uptime, 50 ms least gap. A driver that sets nothing sees no change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: the delay grows by the policy's factor; a driver can set its own
  policy, for its own state machine or for a supervisor; values out of range are taken to the
  nearest allowed value.

## Impact

- API: additive. New methods on `RetryPolicy` and `Supervisor`; no signature changes. Not
  **BREAKING**.
- Integration API: no messages and no API version involved; works with every Remote.
- Dependencies: none.
- Code: `crates/ucr-integration/src/supervisor.rs`; tests in `crates/ucr-integration/tests/supervisor.rs`.
- Docs: the module documentation of `supervisor`, the devices chapter of the book, the porting
  guide, `CHANGELOG.md`.
