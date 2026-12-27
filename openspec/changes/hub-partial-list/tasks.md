# Tasks

## 1. Engine and API

- [x] 1.1 `src/engine/core.rs`, `src/engine/mod.rs`: `Replaces` in place of `replace: bool`;
  `Hub::part_once`, `lacks`, `partial`; `unloaded_reason` by kind; the error for the available
  entities after a part; the refresh of a part for waiting available entities; unit tests
- [x] 1.2 `src/hub.rs`: `EntityList::replace(ids)` with its check; rustdoc; end-to-end test in
  `tests/hubs.rs`

## 2. Docs and gates

- [x] 2.1 `docs/book/hubs.md`, CHANGELOG
- [x] 2.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`, and after `hub-devices`: its
  deltas add requirements to the capability that `hub-devices` creates.
