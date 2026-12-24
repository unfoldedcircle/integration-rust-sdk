# Design

## Context

Current state, measured against ecdbc15:

- The supervisor takes the wakes so far as seen when an attempt starts
  (`crates/ucr-integration/src/supervisor.rs:427`, `wanted.catch_up()`).
- After an attempt that failed it waits for the delay, a retry or a wake
  (`src/supervisor.rs:522`). After `Unauthorized` there is no delay, only the retry or the wake.
  `wanted.woken()` compares with the wakes seen at the start of the attempt, so a wake during the
  attempt ends the wait at once.
- A retry during an attempt is kept on purpose (`src/supervisor.rs:439`): the driver got new
  credentials while the attempt with the old ones ran.

## Goals / Non-Goals

**Goals:** refused credentials are tried once for each wake after the rejection.

**Non-Goals:** a change for an unreachable device, where a wake during the attempt makes the next
one at once, as documented: that attempt costs the device nothing.

## Decisions

- **Catch up on the wakes after the rejection.** The supervisor takes the wakes as seen when the
  attempt returned `Unauthorized`, before it reports the device. A wake that comes later ends the
  wait. Alternative: compare the time of the wake with the end of the attempt. Rejected: the
  count of wakes has no time, and the order in the supervisor's task is enough.
- **Retries stay as they are.** They are counted apart from the wakes and come from the driver,
  which knows when its credentials changed.

## Risks / Trade-offs

- [A user wakes the Remote while a refused attempt runs, after the user fixed the password on
  the device] → no new attempt until the next wake. The driver has no new credentials in this
  case, so the attempt would use the same ones; a password changed in the driver comes with a
  retry.

## Migration Plan

Nothing to do for drivers. Verified with an end-to-end test that fails without the change.
