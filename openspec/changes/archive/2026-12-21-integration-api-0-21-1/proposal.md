# Proposal

## Why

The library implements Integration API 0.20.1 (`INTEGRATION_API_VERSION`). The specification is at
0.21.1 on the `main` branch of core-api:

- 0.20.2: a simple command name has up to 60 characters, no longer 20.
- 0.21.0: the HOME button of a web view can have an action (#217).
- 0.21.1: the clocks of `media_position_updated_at`, and the rules for drivers on when to send a
  position. The library already follows them: it keeps the driver's time, sends the position and
  its time together, and adds only a missing time.
- The `repeat` of `send_cmd_sequence` repeats the whole sequence: the library and its example
  already do.

What is left is the warning for simple command names of 21 to 60 characters, "longer than the
Integration API states" (#184). Since 0.20.2 the API states 60, so the warning is wrong.

## What Changes

- `INTEGRATION_API_VERSION` is `0.21.1`: drivers send it as `api` in the driver version and in
  the mDNS record.
- No warning for a simple command name of 21 to 60 characters; the check stays at 60.
- The docs of `with_simple_commands` and the media players chapter say up to 60 characters.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: no warning for simple command names up to 60 characters.

## Impact

- API: none. The constant has a new value.
- Behaviour: one warning fewer.
- CI: the contract test checks out the core-api tag `integration-api/v0.21.1`, which has to exist
  before the pull request can pass.
- Code: `lib.rs`, `entity/rules.rs`, `entity/handle.rs`, the docs of `entity/remote.rs` and
  `entity/media_player.rs`, a test comment in `entity/ui.rs`; `docs/book/media-players.md`;
  CHANGELOG.
