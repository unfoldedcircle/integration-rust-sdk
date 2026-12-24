# Proposal

## Why

#233: the retry policy of a supervisor is fixed when it starts. `Supervisor::run` moves it into
the task, and `SupervisorHandle` only has `retry()`. A driver that lets the user set the
reconnect delays in the setup flow, as the Home Assistant driver does, cannot apply them
without a restart: the supervisor ends only when its device is removed, and removing a hub
removes all its entities, which a Remote would see.

## What Changes

- `SupervisorHandle::set_policy(RetryPolicy)` replaces the policy of a running supervisor.
- It applies from the next time an attempt or a connection ends: whether the connection was
  stable, and the next delay. A delay that runs already is kept; a driver that wants the next
  attempt at once calls `retry()` as well.
- The count of failed attempts and a connection that is up are not touched.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: the driver can replace the retry policy while the supervisor runs.

## Impact

- API: one new method, `SupervisorHandle::set_policy`. No new dependency.
- Behaviour: none without a call of the method.
- Code: `src/supervisor.rs`, `tests/supervisor.rs`; the book; CHANGELOG.
