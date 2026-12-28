# Proposal

## Why

At the log level trace, a driver log holds every WebSocket message in full. The library hides
secrets in its own message lines (`ucr_integration::msg`), but the crate `tungstenite` logs the
same messages at trace through the `log` facade, with nothing hidden: `Received message {...}`
for each message read, and `Sending frame: ...` with the payload for each message sent. A user
who sets `UC_LOG_LEVEL=trace`, or chooses "Trace" on a setup page made with `override_field`,
and shares the log, shares setup values (passwords, pins, tokens) and backup data (#252).
`tokio_tungstenite` adds about ten lines for each message, without its text.

## What Changes

- The log output of `logging::init` lets the records of `tungstenite` and `tokio_tungstenite`
  through only from info, as it does for `mdns_sd`, unless `RUST_LOG` or a filter of the driver
  names them. Below a lower default level they log at that level.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `logging`: the WebSocket crates log at most at info by default.

## Impact

- API: none. A driver at debug or trace no longer gets the debug and trace records of the two
  crates; `RUST_LOG=trace,tungstenite=trace` brings them back. No new dependency.
- Code: `src/logging.rs` with a unit test; the chapter "Logging"; CHANGELOG.
