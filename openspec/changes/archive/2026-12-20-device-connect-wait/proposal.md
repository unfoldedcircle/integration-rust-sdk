# Proposal

## Why

#208: the connect wait of #192 is one value for all devices of a driver, set before the driver
starts (`IntegrationBuilder::connect_wait`). Devices of one driver differ in how long they take
after a wake: in the Android TV driver a key press that wakes the Remote reaches a Chromecast
within 1.5 seconds, an NVIDIA SHIELD took longer, and the key was lost without an error. Raising
the builder's value would hold the commands of every other device longer too. The driver wants to
offer the wait as an option of each device, applied at once.

## What Changes

- `DeviceHandle::set_connect_wait(Option<Duration>)` sets the wait of one device, overriding the
  builder's value. `None` returns to the builder's value; zero turns the wait off for the device.
- A change applies to commands that arrive after it; a command that waits keeps its limit.
- Setting it on the handle of a removed device does nothing, as `set_connection` does.
- Otherwise the rules of #192 stay: when a connection is "being made", the wait counts toward
  `command_timeout`, later commands of the device wait behind the held one.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-lifecycle`: the wait for a connection can be set per device.

## Impact

- API: additive, `DeviceHandle::set_connect_wait`.
- Behaviour: none for drivers that do not call it.
- Code: `engine/mod.rs` (the wait of each device, read at dispatch), `device.rs` (the setter);
  tests in `tests/devices.rs`; the devices chapter of the book.
