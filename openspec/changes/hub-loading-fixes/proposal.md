# Proposal

## Why

A review of the hubs of #232 found three places where the library and its documentation disagree
about when a hub counts as loaded or used:

1. A supervised hub that cannot be reached is `Unreachable` between attempts, but the supervisor
   reports `Connecting` before each attempt, and a hub that connects counts as loading. After
   every wake, the answers to `get_available_entities` and `get_entity_states` wait up to
   `refresh_wait` for a hub that is off, for the entities of all devices, and a hub that was
   never loaded is named `ENTITIES_LOADING` instead of `DEVICE_UNREACHABLE`.
2. A release unloads a supervised hub only when it is `Connected`. A connect function that gives
   its list before `Link::connected` leaves the hub loaded over a standby, and the answer after
   the wake comes at once from the list of an attempt that is being ended.
3. `RemoteInfo::awake` is true for a Remote that sent `disconnect`. The computation the docs show
   for "which entities to report" then counts a Remote that the library does not count as using
   the hub.

## What Changes

- The failure the driver reported last (`Unreachable`, `Unauthorized`) counts until it reports the
  hub connected or disconnected; `Connecting` keeps it. Such a hub is not waited for, and the
  reason in the error stays the failure.
- A supervised hub is unloaded whenever it stops being wanted, whatever its connection.
- `RemoteInfo::awake` is false after `disconnect` until `connect`; the list of Remotes changes at
  both.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `hub-devices`: a release unloads a hub that connects; a hub that failed is not waited for while
  the driver tries again.
- `error-codes`: the reason stays the failure while the driver tries again.
- `remote-information`: `awake` is false after `disconnect`.

## Impact

- API: no change of signatures. `RemoteInfo::awake` means "uses its entities". No new dependency.
- Code: `src/engine/core.rs`, `src/device.rs` (`hides_entities` becomes `failure_after`),
  `src/remotes.rs`; unit tests; the chapter "Hubs"; CHANGELOG.
