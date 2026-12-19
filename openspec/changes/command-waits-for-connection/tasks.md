# Tasks

## 1. Engine

- [x] 1.1 `src/engine/core.rs`: count connection reports, tell the engine of each, the gate in `Dispatch`, `Use` before `Dispatch` for a request that ended a standby; unit tests of the gate and the order
- [x] 1.2 `src/engine/mod.rs` and `src/entity/worker.rs`: the connection watch per device, the wait in the lane with the limit and the deadline; `src/integration.rs`: `connect_wait`

## 2. Tests

- [x] 2.1 `tests/devices.rs`: the scenarios of the spec with the test client

## 3. Docs and gates

- [x] 3.1 The devices chapter of the book, rustdoc, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
