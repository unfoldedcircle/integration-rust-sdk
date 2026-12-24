# Design

## Context

Current state, measured against 672ca83:

- The engine computes the limit from `voice_start`, 30 seconds by default
  (`crates/ucr-integration/src/engine/core.rs:1221`), and puts it into `VoiceStartInfo`, which
  the `VoiceSession` holds (`src/voice/session.rs:110`).
- The task of the handler drops it when the limit is over, counted from the call of the handler
  (`src/voice/session.rs:333`).

## Goals / Non-Goals

**Goals:** a handler can read the limit the library applies.

**Non-Goals:** telling the default from a value of the Remote; a time limit the driver sets.

## Decisions

- **The applied limit, not the value of the Remote.** `timeout()` returns a `Duration`, with the
  default when the Remote sent none. Alternative: `Option<Duration>` with the value of the
  Remote. Rejected: the driver of #222 wants the limit the session really has, and no driver
  has asked for the difference.

## Risks / Trade-offs

- [The handler starts its assistant late in the session] → the full limit is too long for the
  assistant; the rustdoc says the limit counts from the call of the handler.

## Migration Plan

Nothing to do for drivers. Verified with a unit test and the end-to-end voice test.
