# Proposal

## Why

#222: the Home Assistant driver passes the `timeout` of `voice_start` on to its assistant, where
it becomes the time limit of the Assist pipeline run. The library applies that limit to the
handler, but a handler cannot read it: a run at the assistant goes on after the handler was
dropped, up to the assistant's own limit of 300 seconds.

## What Changes

- `VoiceSession::timeout()` returns the time limit the library applies to the session: the
  `timeout` of `voice_start`, or 30 seconds when the Remote sent none.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `voice-assistant`: the session that a handler gets has its time limit.

## Impact

- API: one new method on `VoiceSession`. No new dependency.
- Code: `src/voice/session.rs` with its tests, `tests/voice.rs`; the book; CHANGELOG.
