# Tasks

## 1. Engine

- [x] 1.1 `src/device.rs`, `src/engine/core.rs`: keep the failure the driver reported last through
  `Connecting`; `loading` and `unloaded_reason` use it; unit tests
- [x] 1.2 `src/engine/core.rs`: a release unloads a supervised hub whatever its connection; unit test
- [x] 1.3 `src/engine/core.rs`, `src/remotes.rs`: `RemoteInfo::awake` is false after `disconnect`;
  the list changes at `disconnect` and `connect`; unit test

## 2. Docs and gates

- [x] 2.1 `docs/book/hubs.md`, rustdoc of `RemoteInfo::awake`, CHANGELOG
- [x] 2.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`, and after `hub-devices`: its
  deltas modify requirements that `hub-devices` adds.
