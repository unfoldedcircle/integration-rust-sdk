# Design

## Context

Current state, measured against ecdbc15:

- `Supervisor::run` spawns `supervise(self, …)`, which reads `self.policy` after each attempt:
  `is_stable` (`crates/ucr-integration/src/supervisor.rs:495`), `min_gap` (`:501`, `:531`) and
  `random_delay` (`:504`).
- `SupervisorHandle` holds the retry counter, an `Arc<watch::Sender<u64>>`
  (`src/supervisor.rs:611`).

## Goals / Non-Goals

**Goals:** a driver changes the delays of a running supervisor; the change applies without a
restart and without removing the device.

**Non-Goals:** changing the release grace at run time (not asked for); interrupting a delay
that runs, which `retry()` does already; a getter of the current policy.

## Decisions

- **The policy is shared through a `watch::Sender<RetryPolicy>` in the handle.** The
  supervisor takes a copy each time an attempt or a connection ended, and uses it for that
  decision. Alternative: a message to the supervisor's task. Rejected: the task waits in several
  places, and only the next decision needs the value. A `watch` has no lock to poison, and the
  handle holds the retry counter the same way.
- **A running delay is kept.** Its deadline is computed already; `retry()` exists to end it. So
  `set_policy` and `retry` stay one thing each.
- **The count of failed attempts stays.** A new policy says how to wait, not that the device
  changed; the next delay is the new policy's delay for that count.

## Risks / Trade-offs

- [A driver sets a policy and expects the next attempt at once] → documented on the method, in
  the book and in the CHANGELOG: call `retry()` as well.

## Migration Plan

Nothing to do for drivers. Verified with an end-to-end test: the delay that runs is kept, the
next one is the new policy's.
