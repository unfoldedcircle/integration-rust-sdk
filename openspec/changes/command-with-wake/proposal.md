# Proposal

## Why

#234: a command that a driver reads together with `exit_standby` is not held for the connection
of its supervised device. Its handler is called at once, finds no connection, and the Remote gets
503. This is what a driver on the Remote finds after it was suspended in standby, when the button
that wakes the Remote is the command, and the supervisor has reported the end of the connection
for the standby already: 0 of 5 commands were carried out.

The engine takes both messages before the supervisor has a turn. The device is wanted again, but
it is `Disconnected` and not yet `Connecting`; the mark of a released connection was cleared by
the supervisor's report; and the command did not end the standby itself. None of the conditions
to wait holds.

## What Changes

- A command for a device with a supervisor that is wanted and `Disconnected` waits for the
  connection of the device, within the connect wait: the supervisor connects it next.
- A device whose last attempt failed, `Unreachable` or `Unauthorized`, stays as it is.
- A device without a supervisor stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: when a command waits for the connection of a supervised device.

## Impact

- API: no change. No new dependency.
- Behaviour: the command that wakes a Remote reaches the new connection of a supervised device
  instead of failing with 503.
- Code: `src/engine/core.rs` with its unit tests, `tests/supervisor.rs`; rustdoc of
  `IntegrationBuilder::connect_wait`; the book; CHANGELOG.
