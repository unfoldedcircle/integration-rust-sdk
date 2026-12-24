# Tasks

## 1. Engine and voice task

- [x] 1.1 `src/engine/core.rs`: `Effect::StartVoice` names the device of the entity while it is
  released; unit test
- [x] 1.2 `src/engine/mod.rs` and `src/voice/session.rs`: the voice task waits for the next
  report of that device before it polls the handler; the audio queue and the timeout start at
  once; unit test

## 2. Tests, docs and gates

- [x] 2.1 End-to-end test in `tests/supervisor.rs`: `voice_start` together with the wake does
  not reach the released connection
- [x] 2.2 `docs/book/voice.md`, `docs/book/devices.md`, CHANGELOG
- [x] 2.3 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
