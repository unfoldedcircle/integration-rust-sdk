# Proposal

## Why

#248: a command waits while the connection of its device is released or being made, also when
it comes together with the wake (#237). `voice_start` does not: the engine starts the voice
handler before it looks at the connection. When the voice button wakes a Remote of a driver
that was suspended with it, `enter_standby`, `exit_standby` and `voice_start` are read together,
and the handler can take the released connection while the supervisor closes it. The command
then ends with `SERVICE_UNAVAILABLE`.

## What Changes

- While the device of a voice assistant entity is released, its voice handler starts once the
  driver reports the device again: the supervisor does so when the connect function of the old
  connection has ended. That time is limited by the release grace of the supervisor.
- The answer to `voice_start` stays immediate; the audio waits for the handler meanwhile, and the
  session timeout runs from `voice_start`.
- How long a handler waits for the next connection stays its own decision.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `voice-assistant`: a voice command starts its handler after the end of a released connection.

## Impact

- API: no change. No new dependency.
- Code: `src/engine/core.rs`, `src/engine/mod.rs`, `src/voice/session.rs` with unit tests; an
  end-to-end test in `tests/supervisor.rs`; the chapters "Voice assistants" and "Devices"; CHANGELOG.
