# Tasks

## 1. Store

- [x] 1.1 `src/config/devices.rs`: followers record the list they applied, `DeviceStore::settled`, rustdoc of `changes`; unit tests: settled with a follower that reads, a write while waiting, a follower that does not read, a dropped follower

## 2. Setup

- [x] 2.1 `src/setup/devices/runner.rs`: wait for `settled` after a store, at most 5 seconds, warning after the limit; `tests/device_setup.rs`: the follower runs as a driver's, a test where the follower adds entities and the Remote gets all of them at the end of the setup

## 3. Docs and gates

- [x] 3.1 The devices chapter of the book, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`.
