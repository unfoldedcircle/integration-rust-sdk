# Tasks

## 1. Model and remote entity

- [x] 1.1 `Cargo.toml`: `uc_api` v0.27.0; `src/entity/remote.rs`, `src/engine/core.rs`: `IntgRemoteFeature::PressAndHold`; docs of `stop_send` with its command
- [x] 1.2 `tests/press_and_hold.rs`: the feature name, `stop_send` with the command, and one without

## 2. Media player

- [x] 2.1 `src/entity/media_player.rs`: `MediaPlayerFeature::PressAndHold`, `with_press_and_hold`, `Hold` and `Release`, `held`, the parser for `stop_send`, which commands can be held; unit tests
- [x] 2.2 `src/engine/core.rs`: holds of media players in `press_and_hold`, `stop_send` with nothing held answered `OK`; unit tests
- [x] 2.3 `tests/press_and_hold.rs`: the scenarios of the media player with the test client

## 3. Example, docs and gates

- [x] 3.1 The example `long_command` with a media player; the entities chapter of the book; CHANGELOG; gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
