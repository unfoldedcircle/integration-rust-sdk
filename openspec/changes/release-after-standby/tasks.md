# Tasks

## 1. Releases

- [x] 1.1 `src/device.rs`, `src/engine/mod.rs`: the count of releases in `Use`;
  `Wanted::released()`; `DeviceHandle::supervise()` (crate-private)
- [x] 1.2 `src/engine/core.rs`: `Input::Supervise`; a released connection in `DeviceRecord`,
  set in `refresh_wanted`, cleared by a report; `connecting` holds commands for it; unit test
- [x] 1.3 `src/entity/worker.rs`, `src/engine/mod.rs`: the wait on a released connection ignores
  `Disconnected`

## 2. Supervisor

- [x] 2.1 `src/supervisor.rs`: tell the engine; release on the count; 250 ms of grace at a wake
- [x] 2.2 `tests/supervisor.rs`: the three cases of #229, on one and on four threads;
  `tests/devices.rs`: `Wanted::released()`

## 3. Docs and gates

- [x] 3.1 Rustdoc, `docs/book/devices.md`, CHANGELOG
- [x] 3.2 Gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
