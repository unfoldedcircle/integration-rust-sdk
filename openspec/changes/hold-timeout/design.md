# Design

## Context

Current state, measured against e04c7f8:

- The limit is the constant `HOLD_KEEP_ALIVE`, 300 ms (`crates/ucr-integration/src/engine/core.rs:61`).
- The core emits `Effect::StartHoldTimer` for every request of a held button
  (`src/engine/core.rs:2467`) and ends the hold on `Input::HoldTimeout` of the last timer
  (`src/engine/core.rs:1199`). It does not know the duration.
- The engine sleeps for the constant and reports the timeout (`src/engine/mod.rs:802`).
- The builder's durations, such as `command_timeout` and `refresh_wait`, are passed to
  `engine::run` (`src/integration.rs:723`); `check_settings` rejects a command timeout of zero
  (`src/integration.rs:630`).

## Goals / Non-Goals

**Goals:** the driver sets the hold timeout; 500 ms by default; zero is rejected.

**Non-Goals:** a timeout per entity or per device; adapting the timeout to the interval the
Remote repeats at; an upper limit.

## Decisions

- **A builder setting, passed to the engine like `refresh_wait`.** The timer runs in
  `engine::run`, so the core and its tests stay as they are. Alternative: a field of the core
  that `StartHoldTimer` carries. Rejected: nothing in the core depends on the duration.
- **One timeout for the driver.** How long a lost release may take to end depends on the device,
  and a driver serves one kind of device. Alternative: a setting per entity. Rejected: no driver
  has asked for it, and it can be added later.
- **No upper limit.** A long timeout only lets a hold whose release got lost last longer, and
  every other stop condition still ends it. `tokio::time::sleep` takes any duration.

## Risks / Trade-offs

- [A driver sets a short timeout] → holds end too early when a request is delayed; the rustdoc
  and the book say so.
- [The default is longer] → a hold whose release got lost ends 200 ms later than before.

## Migration Plan

Nothing to do for drivers. Verified with a unit test for the rejected value and end-to-end tests
for the default, a configured value and requests at different intervals.
