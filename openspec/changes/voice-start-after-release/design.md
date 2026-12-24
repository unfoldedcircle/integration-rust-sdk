# Design

## Context

Current state, measured against 8720b13:

- `Core::request` sends `voice_start` to `voice_start` before it looks at the device of the
  entity (`crates/ucr-integration/src/engine/core.rs:2161`); a command of another entity asks
  `connecting` whether it waits (`core.rs:2169`).
- `voice_start` answers with 200 and emits `Effect::StartVoice` (`core.rs:1649`); the engine
  spawns the handler at once (`src/engine/mod.rs:760`, `src/voice/session.rs:296`).
- A supervised device that was `Connected` when it stopped being wanted is `released` until the
  driver reports any connection (`core.rs:1794`, `core.rs:1903`). The supervisor reports
  `Disconnected` once the released connect function has ended, after at most the release grace,
  250 ms once the device is wanted again (`src/supervisor.rs:475`, `supervisor.rs:554`).
- Audio for a session without a running handler task is dropped (`mod.rs:776`).

## Goals / Non-Goals

**Goals:** a voice handler of a released device never sees the connection that is being
closed; the answer to `voice_start` stays immediate; no audio is lost.

**Non-Goals:** waiting for the next connection, as a command does within the connect wait. A
voice session lasts long and its handler can wait for the connection itself, as long as it
likes, within the session timeout.

## Decisions

- **The core names the released device in `Effect::StartVoice`; the voice task waits.** The task
  and its audio queue are made at once, so the frames that follow `voice_start` are kept in the
  queue. The task waits for the next change of the device's connection watch before it polls the
  handler. Alternative: the core keeps the start back until the report. Rejected: the engine has
  no task for the session meanwhile and would drop its audio.
- **Any report ends the wait, also the removal of the device.** Every report clears `released`
  in the core, and the first one after a release is the end of the old connection.
- **The wait is inside the session timeout and the abort.** A session that is aborted or runs
  out of time while it waits ends as before.

## Risks / Trade-offs

- [A released device that is not wanted again keeps the handler waiting up to the whole release
  grace, 5 seconds by default] → the session timeout and an abort still apply; the device is
  not used by the Remote then, which is rare for a voice command.
- [The audio queue fills while the handler waits] → 64 chunks hold more than the 250 ms a wake
  leaves the connect function; a full queue ends the session with an error as before.
