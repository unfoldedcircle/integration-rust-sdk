# Design

## Context

Current state, measured against ecdbc15:

- `Core::connecting` holds a command when the device has reported a connection before, is not
  connected, and is wanted and `Connecting` or released, or the command woke it
  (`crates/ucr-integration/src/engine/core.rs:1843`).
- A supervisor reports `Disconnected` when it closed a released connection
  (`src/supervisor.rs:466`); the report clears the mark of the release
  (`src/engine/core.rs`, `set_connection`).
- With the device wanted, the supervisor's next step is `Connecting` (`src/supervisor.rs:430`).
  The supervisor reports `Disconnected` for a wanted device only in that moment: after a failed
  attempt it reports `Unreachable` or `Unauthorized`.

## Goals / Non-Goals

**Goals:** a command that arrives with the wake reaches the next connection of a supervised
device, also when the engine handles the wake before the supervisor runs.

**Non-Goals:** a change for devices without a supervisor, whose driver may never connect a
disconnected device; a change after a failed attempt.

## Decisions

- **Disconnected and wanted counts as connecting for a supervised device.** The engine knows
  which devices a supervisor keeps connected (`DeviceRecord.supervised`) and that the supervisor
  connects a wanted device next. Alternative: have the supervisor report `Connecting` for the
  device when it reports the release. Rejected: the device would show as connecting while no
  Remote uses it, and the order of the engine's steps and the supervisor's would still decide.
- **The wait ends as for any connecting device:** at the first report other than `Connecting`.
  The command does not wait on a released connection, so `Disconnected` ends it, as when the
  attempt is given up.

## Risks / Trade-offs

- [The supervisor ended while the device stays] → it ends only when the device is removed or the
  driver stops, so the wait has an end in both cases; at most it is the connect wait.

## Migration Plan

Nothing to do for drivers. Verified with a unit test of the engine and an end-to-end test on one
and on four threads, both failing without the change.
