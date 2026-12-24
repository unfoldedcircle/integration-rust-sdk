# Design

## Context

Current state, measured against 8dd17cb:

- The engine publishes whether a device is wanted and the count of its wakes in one `watch`
  value (`Use`, `crates/ucr-integration/src/device.rs:313`; updated at
  `src/engine/mod.rs:544`). A `watch` keeps only the last value.
- The supervisor ends a connection when the value becomes false
  (`src/supervisor.rs:429`, `wanted.wait_for(false)`), and gives the function the whole grace
  (`src/supervisor.rs:438`).
- A command waits for its device only if the device is not `Connected`
  (`src/engine/core.rs:1437`). The wait ends at the first report other than `Connecting`
  (`src/entity/worker.rs:72`).

## Goals / Non-Goals

**Goals:** the supervisor releases the connection at each standby of the last Remote that uses
the device, whatever the scheduling; the command that wakes the Remote reaches the next
connection; a dead connection does not delay the next one by the whole grace.

**Non-Goals:** detecting a suspend from the clock; changing the behaviour of devices without a
supervisor for commands; a keep-alive of the device's connection.

## Decisions

- **A count of releases next to the count of wakes.** The engine increases it when a device
  goes from wanted to not wanted, in the same `watch` step as the value. The supervisor and
  `Wanted::released()` compare counts, so a release is never lost. Alternative: an
  `mpsc` of transitions. Rejected: unbounded state per receiver, and `Wanted` is cloned freely.
- **Release at every standby, also when the Remote is back.** The supervisor cannot tell a
  suspend from a short standby. It released at every standby it saw already; now the result no
  longer depends on the scheduling. The cost is a reconnect after a short standby that the
  supervisor did not see, which it made already when it saw one.
- **Opt-in for the command wait: the supervisor tells the engine.** `Supervisor::run` sends
  `Input::Supervise`. Only for such a device does a release while `Connected` mark the
  connection as released (`DeviceRecord::released`), and any report of the driver clears the
  mark. Alternative: mark every device. Rejected: a driver without a supervisor that keeps its
  connection over a standby never reports again, and each command after a wake would wait the
  whole connect wait.
- **A released device counts as connecting while it is wanted.** Also when `exit_standby` came
  before the command, which then wakes nothing, the command waits.
- **The wait of a command on a released connection ignores `Disconnected`.** The command
  captures at dispatch whether the device reported `Connected` last, which happens only for a
  released connection, since a connected device does not hold commands. Then the end of the old
  connection does not end the wait, the next connection or `Unreachable` does.
- **250 ms of grace at a wake.** Once the device is wanted again, at the release or during the
  grace, the function has at most 250 ms left. Enough to send a close frame on a live
  connection; a close that hangs is on a dead one, and the Remote waits for the next.
  Alternative: start the next attempt while the old function closes. Rejected: two connect
  functions of one device at a time, which devices with a single connection refuse.

## Risks / Trade-offs

- [A live connection with a slow close is cut after 250 ms at a wake] → the device may keep a
  session open for a while; the next connection works on every device we know. A driver can set
  a longer `release_grace`, which still applies without a wake.
- [The command wait after a release adds the reconnect time to the command] → within the
  connect wait of 1.5 s by default; without it the command was lost on the dead connection.

## Migration Plan

Nothing to do for drivers. A driver without a supervisor that closes its connection on
standby can use `Wanted::released()` in place of `wait_for(false)`. Verified with unit tests in
the engine and end-to-end tests that hold back what the Remote sends, as the socket of a
suspended driver does, on one and on four threads; the new tests fail without the change.
