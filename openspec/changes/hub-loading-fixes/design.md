# Design

## Context

Current state, measured against 747d288:

- `DeviceRecord::loading` is "not loaded, wanted, and the connection is not `Unreachable` or
  `Unauthorized`" (`crates/ucr-integration/src/engine/core.rs:572`). The supervisor reports
  `Connecting` before each attempt, also after `Unreachable` (`src/supervisor.rs:439`).
- `DeviceRecord::hidden` already keeps a failure through `Connecting`
  (`DeviceConnection::hides_entities`, `src/device.rs:50`), but not which failure.
- `unloaded_reason` names `DEVICE_UNREACHABLE` / `DEVICE_UNAUTHORIZED` from the current connection
  (`core.rs:629`), so not during an attempt.
- `refresh_wanted` marks a release and unloads the hub only when the device is `Connected`
  (`core.rs:1914`); `apply_list` loads a hub that is `Connecting` (`core.rs:1020`).
- `RemoteInfo::awake` is `!standby` (`core.rs:2723`); `uses_entities` also needs `connected`
  (`core.rs:460`); `disconnect` and `connect` do not change the list of Remotes (`core.rs:2318`).

## Goals / Non-Goals

**Goals:** a hub that is off delays no answer; a release never leaves a hub loaded; the documented
"which entities to report" computation agrees with what the library counts as used.

**Non-Goals:** the reason of a failed command during a retry (`failure()` of a command still
uses the current connection); the races of a refresh beside the push loop and of an ended refresh
(findings 3 and 4 of the review); a `Connected` report queued behind a release.

## Decisions

- **Replace `hidden: bool` with `failure: Option<DeviceConnection>`.** It is the same state with
  the kind of the failure kept, so `loading` and `unloaded_reason` read the failure Remotes see,
  and `hidden()` is `failure.is_some()`. Alternative: a second field beside `hidden`. Rejected: two
  fields for one fact.
- **A hub that failed is not waited for until it is connected or disconnected.** The first load
  of a hub that was never reached is still waited for (no failure yet). Alternative: wait for an
  attempt after a wake only. Rejected: nobody knows whether the hub is back, and a hub that does
  not answer delays every wake by the whole refresh wait.
- **Unload on any release of a supervised hub.** `released` stays tied to `Connected`: it is what
  a command waits on, and an attempt that never reported up is ended at once by the supervisor.
- **Fold `connected` into `awake`.** The field then means "uses its entities", which is what a
  driver needs it for. Alternative: a new field. Rejected: a second flag that every driver has to
  combine with `awake`, for no other use.

## Risks / Trade-offs

- [A driver that used `awake` for "not in standby" sees a Remote after `disconnect` as not awake]
  → the Remote uses no entities then; the docs and the CHANGELOG say so.
- [A hub that comes back is shown unavailable until `Connected`] → as before for its entities; the
  answer no longer waits for it, and the states follow as events.
