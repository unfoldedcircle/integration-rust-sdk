# Design

## Context

Current state, measured against 28ec025:

- `QUIET_TARGETS` holds `mdns_sd` with info (`crates/ucr-integration/src/logging.rs:64`).
- `Filter::targets` adds a quiet target with its level, at most the default level, unless the
  filter names it (`src/logging.rs:261`). Both outputs, the lines and the journal, use it.
- `tungstenite` 0.30 logs `Received message {message}` and `Sending frame: {frame:?}` at trace
  (`tungstenite/src/protocol/mod.rs:475`, `:768`), through `log`; `init` passes `log` records to
  the same filter.

## Goals / Non-Goals

**Goals:** "No secrets in the log" holds at every level a driver or a user sets, unless
`RUST_LOG` or a filter names the WebSocket crates.

**Non-Goals:** redacting the records of `tungstenite`; quieting other crates; a filter that a
driver with its own log output gets.

## Decisions

- **Two more quiet targets at info.** The mechanism exists, is tested, and is what the issue
  asks for. `tungstenite` and `tokio_tungstenite` log nothing at info and above that a driver
  needs to hide; their warnings stay. Alternative: drop their records altogether. Rejected: a
  warning of the WebSocket crate helps with a connection problem.
- **`tokio_tungstenite` too.** Its records hold no message text, but about ten trace lines for
  each message bury the driver's own trace records.

## Risks / Trade-offs

- [Someone needs the frames of the WebSocket crate] → `RUST_LOG=trace,tungstenite=trace`, at
  the price of secrets in the log; the book says so.
- [A driver with its own log output] → not covered; `init` is the only output of the library.

## Migration Plan

Nothing to do for drivers. Verified with a unit test and a driver run at trace.
