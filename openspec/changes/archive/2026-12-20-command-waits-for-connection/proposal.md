# Proposal

## Why

#192: a command that wakes a Remote is handled before its device can connect. On the Remote, a
button press in standby sends `entity_command` before `exit_standby`. The library ends the standby,
so the device becomes wanted and the driver starts to connect, but the handler is called at once,
finds the device not connected, and the press that woke the Remote fails (reported for the Android
TV driver, unfoldedcircle/integration-androidtv#108). Each driver would have to write the wait in its
own handler.

## What Changes

- The command worker of a device holds a command while the device's connection is being made, and
  calls the handler once the device reports a state other than `Connecting`, or when the wait limit
  has run out. The handler then answers as today.
- "Being made": the device has reported a connection state before, is not `Connected`, and either
  is wanted and `Connecting`, or this command woke it (it was not used by a Remote before).
- `IntegrationBuilder::connect_wait(Duration)`, default 1.5 seconds; zero turns the hold off. The
  wait counts toward `command_timeout`.
- The request that ends a standby tells the driver of the wake (`Use`) before its command is handed
  to the worker.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: a command waits while its device connects.

## Impact

- API: additive, `IntegrationBuilder::connect_wait`.
- Behaviour: a command for a device that connects is answered up to 1.5 seconds later, and then
  usually succeeds instead of failing. Commands for devices that are connected, unreachable,
  disconnected without a wake, or never report a connection are not delayed.
- Code: `engine/core.rs` (the decision, the order of `Use`, the connection reports),
  `engine/mod.rs` (the connection of each device for the workers), `entity/worker.rs` (the wait),
  `integration.rs` (the setting); tests in these files and `tests/devices.rs`.
