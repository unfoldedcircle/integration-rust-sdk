# Proposal

## Why

#183: the standard setup flow writes the device store and ends the setup at once
(`setup/devices/runner.rs`, `store`; `engine/core.rs`, `setup_stop`). The driver learns of the
change later, on its own task, and adds the device's entities only then. A Remote that asks for the
available entities right after the end of the setup can get only some of them; one that does not
get `entity_available` events then does not show the others. The driver has no way to hold the end
of the setup.

## What Changes

- A follower of a `DeviceStore` (`DeviceChanges`) counts as having applied the list once it asks for
  the next change and there is none: the usual loop has handled each change by then.
- `DeviceStore::settled()` waits until every follower of the store has applied the current list.
- The standard setup flow waits for `settled()` after it stored the devices and before it ends the
  setup, at most 5 seconds; then it ends the setup with a warning in the log.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: the end of a setup waits until the driver has applied the stored change.

## Impact

- API: additive, `DeviceStore::settled`.
- Behaviour: a setup of the standard flow ends after the driver's followers have handled the
  change. A driver that keeps a `DeviceChanges` it does not read delays the end of each setup by the
  limit.
- Code: `config/devices.rs` (followers, `settled`), `setup/devices/runner.rs` (the wait); tests
  there and in `tests/device_setup.rs`, whose follower now runs as a driver's does.
