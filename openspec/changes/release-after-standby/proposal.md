# Proposal

## Why

#229: a driver that runs on the Remote is suspended with it. Its connection to the Remote stays
open, and `enter_standby` has no answer, so the system can suspend the driver before it has read
the event, or while it closes the connection to its device. When the driver goes on, it finds
`enter_standby` and `exit_standby` in its socket at once. The device has likely closed the
connection long ago, and the driver's own timers did not count the time of the suspend.

- The supervisor watches whether the device is wanted, a value. When it becomes false and true
  again before the supervisor runs, the supervisor never sees the false and keeps the old
  connection: in 60 of 60 rounds on one thread, 38 of 60 on four.
- The button press that wakes the Remote sends its command after `enter_standby`. The device
  still counts as connected, so the command reaches the handler on the old connection: 40 of 40
  rounds.
- A close that hangs on the dead connection delays the next connection by the whole release
  grace of five seconds.

## What Changes

- The library counts how often a device stopped being wanted. `Wanted::released()` waits for
  such a release, as `woken()` waits for a wake, also when the device is wanted again by now.
- The supervisor releases a connection when the device stopped being wanted since the attempt
  began, also when it is wanted again.
- The supervisor tells the library that it keeps the device connected. A supervised device that
  stops being wanted while it is connected counts as not connected for commands until the driver
  reports its connection again: a command that arrives meanwhile waits for the next connection,
  within the connect wait, and the `Disconnected` of the old connection does not end the wait.
- Once a Remote wants the device again, a released connect function has at most 250 ms of its
  grace left.

While another Remote uses the device, it stays wanted and nothing changes. A device without a
supervisor keeps today's behaviour for commands.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: a release that the supervisor did not see is not lost; a wake cuts
  the grace.
- `device-lifecycle`: a device tells each time it stopped being wanted; a command does not use
  a released connection.

## Impact

- API: one new method, `Wanted::released()`. No new dependency.
- Code: `src/device.rs`, `src/supervisor.rs`, `src/engine/core.rs`, `src/engine/mod.rs`,
  `src/entity/worker.rs`, with tests; `tests/supervisor.rs`, `tests/devices.rs`; the book;
  CHANGELOG.
- Behaviour: a supervised device reconnects at each standby of its last Remote, as it did
  already whenever the supervisor saw the standby. Hubs (#230) build on the count.
