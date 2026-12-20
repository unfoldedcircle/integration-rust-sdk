# Tasks

## 1. Engine and API

- [x] 1.1 `src/engine/mod.rs`: the wait of each device in `Workers`, read at dispatch, dropped with the device; the command `SetConnectWait`
- [x] 1.2 `src/device.rs`: `DeviceHandle::set_connect_wait`; `src/integration.rs`: point `connect_wait` to it

## 2. Tests

- [x] 2.1 `tests/devices.rs`: the scenarios of the spec with the test client

## 3. Docs and gates

- [x] 3.1 The devices chapter of the book, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
