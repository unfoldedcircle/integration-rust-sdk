# Design

## Context

- `Runner::menu` builds the own actions with `own_actions`, which keeps an action for a device only
  when a device is configured (`crates/ucr-integration/src/setup/devices/runner.rs:257`).
- `Runner::device` lists all configured devices, for `configure` only those with a settings form
  (`runner.rs:326`), skips the page with one device except for `remove`, and refuses an answer that
  is not in the list.
- `DeviceSetup::attention` is the model for a synchronous per-device question
  (`setup/devices/mod.rs:290`).

## Goals / Non-Goals

**Goals:** a driver limits an own action to the devices it applies to; the user never sees an
action that applies to no device.

**Non-Goals:** limits for the library's actions; a reason shown for a device that is left out.

## Decisions

- **One method with the action id,** like `action` receives it, instead of a predicate on
  `MenuAction`: a `MenuAction` is plain data that a driver builds anew each time.
- **Filtered like `configure`:** the menu checks whether any configured device applies, the device
  page lists those that do, and with one it is chosen without a page.
