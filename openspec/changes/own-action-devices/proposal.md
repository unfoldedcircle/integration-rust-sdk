# Proposal

## Why

#194: an own menu action made with `MenuAction::for_device` may apply only to some of the
configured devices, such as "pair the apps" for the models that have apps. The device page lists
every configured device (`setup/devices/runner.rs`, `device`); only the library's `configure` is
limited. The user can choose a device the action does not apply to, and the driver can only end the
setup with an error.

## What Changes

- `DeviceSetup::action_applies(&self, action: &str, device: &Self::Device) -> bool`, default
  `true`, without I/O like `attention`.
- The device page of an own action lists only the devices it applies to; the menu leaves the action
  out when it applies to none. An answer with another device is refused as for `configure`.
- The rustdoc and the guide say that `menu_actions` is read each time the menu is shown.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-setup`: own actions for a device apply to the devices the driver names.

## Impact

- API: additive, a trait method with a default.
- Code: `setup/devices/mod.rs` (the method), `setup/devices/runner.rs` (menu and device page);
  `tests/device_setup.rs`.
