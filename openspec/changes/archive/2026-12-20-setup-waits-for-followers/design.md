# Design

## Context

- `DeviceStore::change` writes the file, then publishes the new list in a `watch` channel
  (`crates/ucr-integration/src/config/devices.rs:389`). Each `DeviceChanges` holds a receiver and
  the list it has reported so far; `next` returns one difference at a time and waits while there is
  none (`config/devices.rs:460`).
- `Runner::store` is the one place where the standard flow changes the store
  (`setup/devices/runner.rs:842`); it returns `Event::Stored`, after which the flow ends and the
  engine sends `setup_stop` (`engine/core.rs:1104`).
- The guide and the rustdoc show the driver's follower as a loop over `changes.next()` that adds or
  removes the device and its entities in the loop body (`config/devices.rs:95`).

## Goals / Non-Goals

**Goals:** the setup ends after the driver has added the entities of a stored device, without a
new call for the driver; a driver that follows the list differently is not blocked for long.

**Non-Goals:** waiting for work a driver starts on other tasks, such as connecting the device;
waiting in setups that do not use the standard flow (they can call `settled` themselves).

## Decisions

- **Applied means "asked for the next change and there was none".** No acknowledgement call: the
  documented loop already has this point. A follower records the list it found without a
  difference; the list is compared by identity (`Arc::ptr_eq`), since each write publishes a new
  one. A new follower has applied nothing until it reads; a dropped one is forgotten.
- **`settled()` re-reads the current list** each time a follower records, so a write while it waits
  is waited for as well.
- **The setup waits at most 5 seconds,** then ends with a warning naming the limit. A Remote shows
  the setup as running meanwhile; 5 seconds is far above the time a driver needs to add its
  entities (53 in about 10 ms in the report) and well below the setup timeout of the Remote.
- **Rejected:** a `DeviceSetup` hook after the store write (each driver would repeat what its
  follower does already); waiting in `DeviceStore::change` itself (a follower that changes the
  store while it handles a change would wait for itself).

## Risks / Trade-offs

- A driver that creates a `DeviceChanges` and reads it late, or spawns the work of a change onto
  another task, gets no benefit or a delayed end of the setup. The rustdoc of `changes` and the
  guide say so.
