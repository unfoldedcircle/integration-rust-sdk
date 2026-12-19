# Design

## Context

- `Core::request` ends the standby of a Remote that sends a request in standby
  (`crates/ucr-integration/src/engine/core.rs:1487`). `Core::handle` calls `refresh_wanted` last
  (`core.rs:870`), so the `Effect::Use` of the wake follows the `Effect::Dispatch` of the command.
- The engine executes effects in order (`engine/mod.rs`): `Use` updates the device's `Wanted`
  watch, `Dispatch` hands a `Job` to the lane of the entity (`engine/mod.rs:207`).
- The lane worker runs one job at a time and drops a job whose `command_timeout` ran out while it
  waited (`entity/worker.rs:359`). Its queue holds 32 jobs (`worker.rs:29`).
- `DeviceRecord` keeps the last reported `DeviceConnection` (`core.rs:417`); a new device starts
  `Disconnected`, and nothing tells whether the driver ever reported a state.
- The supervisor sets `Connecting` when it starts an attempt after a wake.

## Goals / Non-Goals

**Goals:** the command that wakes a Remote reaches a connected device when the device connects
within the limit; no driver code; commands for other devices and for devices that will not connect
soon are not delayed.

**Non-Goals:** waiting for a device that is `Unreachable` or `Disconnected` without a wake; waiting
longer than the limit; changing what the handler gets.

## Decisions

- **The engine decides, the worker waits.** At dispatch the core knows whether the device is
  wanted, its connection, whether the request woke it, and how many connection reports it has had.
  It adds a gate `{ device, reports }` to the `Dispatch`. The engine turns it into a `watch` receiver
  of the device's connection and report count, with the limit; the worker waits on it before it
  calls the handler, in the order of the lane, so the device's later commands wait behind it.
- **When to wait:** the device has reported at least once, is not `Connected`, and is wanted and
  `Connecting`, or was woken by this request. The wait ends when a report after the dispatch is not
  `Connecting`, at the limit, at the command's deadline, or when the device is removed.
- **A woken device that is `Connected` is not held,** unlike a literal reading of the issue ("woken
  and no report since"): a driver that kept the connection through the standby reports nothing on
  the wake, and the command would wait for the whole limit.
- **Reports are counted,** also one with the same state, so that a stale `Disconnected` from before
  the standby is not taken for the answer to the wake.
- **The wake before the command:** when a request ended a standby, the core refreshes `wanted`
  before it builds the `Dispatch`, so `Use` comes first. Otherwise `refresh_wanted` stays at the end
  of `handle`, for the cost of a command.
- **Default 1.5 seconds:** longer makes the Remote's UI show timeouts; zero turns the hold off. The
  setting is checked in the engine, so the core stays free of timing.

## Risks / Trade-offs

- A driver that sets `Connecting` and never reports again delays each command of the device by the
  limit while it is wanted. The supervisor always reports the outcome of an attempt.
