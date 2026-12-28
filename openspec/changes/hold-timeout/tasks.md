# Tasks

## 1. Setting

- [x] 1.1 `src/integration.rs`: `IntegrationBuilder::hold_timeout`, 500 ms by default, a zero
  rejected in `check_settings`; rustdoc; unit test
- [x] 1.2 `src/engine/core.rs`, `src/engine/mod.rs`: the timer sleeps for the setting in place of
  `HOLD_KEEP_ALIVE`
- [x] 1.3 `tests/press_and_hold.rs`: the default, a configured value, requests at different
  intervals below the timeout

## 2. Docs and gates

- [x] 2.1 Rustdoc of `Remote`, `MediaPlayer` and `ReleaseReason`; `docs/book/entities.md`,
  `docs/book/packaging.md`, CHANGELOG
- [x] 2.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
