# Proposal

## Why

The library ends a held button when no request of the Remote came for 300 ms, a constant. The
Remote repeats the request of a held button about every 150 ms, so a request that arrives about
150 ms late, for example on a weak WiFi connection, ends the hold with `KeepAliveTimeout`. The
next request starts a new hold: the handler gets a second `Hold`, and a held mute button toggles
twice (#255).

The Integration-API documentation of held buttons (unfoldedcircle/core-api#127) now says that
the repeat interval is not part of the API and will change, and that a driver uses 500 ms as the
default timeout and makes it easy to change.

## What Changes

- `IntegrationBuilder::hold_timeout(Duration)`: how long a held button stays held without a
  request of the Remote, for remote entities and media players with press-and-hold.
- The default changes from 300 ms to 500 ms.
- Binding fails with `Error::InvalidSetting` for a hold timeout of zero.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: a hold ends after the hold timeout of the driver, 500 ms by default, not after
  300 ms.
- `websocket-server`: a hold timeout of zero is an unusable setting.

## Impact

- API: one new builder method. A driver that sets nothing gets 500 ms instead of 300 ms: a hold
  whose release got lost ends 200 ms later. A normal release is not affected. No new dependency.
- Code: `src/integration.rs`, `src/engine/core.rs`, `src/engine/mod.rs`; the rustdoc of
  `Remote`, `MediaPlayer` and `ReleaseReason`; `tests/press_and_hold.rs`; the chapters
  "Entities" and "Packaging"; CHANGELOG.
