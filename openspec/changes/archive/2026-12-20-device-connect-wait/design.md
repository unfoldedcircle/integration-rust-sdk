# Design

## Context

- `Workers::dispatch` builds the `ConnectWait` of a command from the builder's `connect_wait`, with
  `until = now + connect_wait`, and skips it for zero (`crates/ucr-integration/src/engine/mod.rs:226`).
- The engine keeps the connection watch of each device in `Workers::connections` and drops it when
  the device is removed (`engine/mod.rs:400`).
- `DeviceHandle::set_connection` sends its input without a reply and does nothing on the handle of
  a removed device (`crates/ucr-integration/src/device.rs:219`).

## Goals / Non-Goals

**Goals:** a wait per device that overrides the builder's value and applies to later commands.

**Non-Goals:** a wait per entity or per command; changing when a connection is "being made".

## Decisions

- **The engine keeps the waits, next to the connections.** `Workers` gets a map from device id to
  the device's wait. `dispatch` takes the device's wait, or the builder's value without one. The
  core is not involved: it decides whether a command waits, not for how long.
- **A command keeps its limit:** `until` is computed at dispatch, so a later change does not touch a
  command that waits.
- **Same shape as `set_connection`:** a new engine command `SetConnectWait { device, instance, wait }`
  without a reply. The engine applies it only to the current device with that instance, so the
  handle of a removed device changes nothing, also when a device with the same id was added since.
  Removing the device drops its wait.

## Risks / Trade-offs

- A long wait makes the Remote's UI show a timeout for the key press; the command is still carried
  out once the device connects within the wait. The rustdoc keeps this note.
