# Design

## Context

Current state, measured against 2803f5f:

- `Hub` has `loaded` (full list over a connection that still lasts) and `loaded_once` (full list
  since the start) (`crates/ucr-integration/src/engine/core.rs:548`).
- `apply_list` takes `replace: bool`; with it, it removes the entities of the device that are not
  in the list and sets `loaded_once` and `loaded` (`core.rs:951`, `core.rs:1027`). `EntityList`
  sends it as `Command::ApplyList { replace }` (`src/hub.rs:574`, `src/engine/mod.rs:85`).
- `unloaded_reason` looks at the hubs with `!loaded_once` and names `ENTITIES_LOADING` when one
  of them is `loading()`, that is not loaded, wanted and without a failure (`core.rs:629`,
  `core.rs:574`). `answer` returns that error only when the registry has no entity
  (`core.rs:2584`); `unknown_entity` returns it for a command for an unknown id (`core.rs:2756`).
- `start_refreshes` starts a refresh for each loaded, wanted hub with a refresh function, when a
  request arrives (`core.rs:2651`). `hub_pending` keeps an answer while a hub is loading or a
  refresh of the request's kind runs or is queued (`core.rs:2747`).

## Goals / Non-Goals

**Goals:** a driver can load a hub with the entities the Remotes use; the answers stay correct:
no part is ever presented as the available entities of a hub whose full list is not known.

**Non-Goals:** reading the subscriptions for the driver (it has `IntegrationHandle::remotes`); a
refresh when a Remote subscribes to more entities (the `EntityStates` refresh already runs before
the answer, and `remotes()` has the subscription by then); changing what `apply` means.

## Decisions

- **`Replaces { Nothing, These(ids), All }` replaces `replace: bool`** in `apply_list` and
  `Command::ApplyList`. The removal filter is "of the device, replaced, and not listed".
  Alternative: a second bool. Rejected: three states in two flags, one combination meaningless.
- **A listed entity that is not one of `ids` is taken, with a warning.** `ids` only decides
  what is removed: "in `ids` and not listed". Such an entity is added or changed as by `apply`,
  which is what the driver meant; `EntityList::replace` logs the ids so that the driver's
  inconsistency is seen. Alternative: `Error::InvalidEntity` and nothing changed (#253).
  Rejected: it turns a harmless inconsistency into a failed load, and the hub stays unloaded.
- **`Hub::part_once` beside `loaded_once`.** `loaded` is set by a part as by the full list (and
  not for a released connection). `Hub::lacks(what)` is true when the full list was never given,
  and for `EntityStates` also no part. `unloaded_reason(devices, what)` looks at the hubs that
  lack entities for `what`; a command for an unknown id asks for `AvailableEntities`.
- **"Loading" in the reason becomes "wanted and without a failure"** for a hub that lacks
  entities. For a hub that was never loaded this is what `loading()` was (it is never loaded);
  for a hub loaded with a part it gives `ENTITIES_LOADING`, as #253 asks, and a reported failure
  still names itself, as the error-codes requirement says.
- **`answer` returns the error for `get_available_entities` also with entities** while a hub has
  only been given parts (`Hub::partial`).
- **A part starts an `AvailableEntities` refresh of its hub only, and only if an answer of that
  kind waits.** `start_refresh` is the body of `start_refreshes` for one device. The answer then
  waits by the existing `hub_pending` rule, and its timer, started at the request, still applies.
  Alternative: start refreshes for every hub. Rejected: the others were not waited for.

## Risks / Trade-offs

- [A driver gives parts but sets no refresh function] → until its first `replace_all`, the
  available entities are a 503 at once; afterwards, the registry as it is. The rustdoc and the
  chapter say that a driver that gives parts sets a refresh that reads the full list.
- [A refresh for `AvailableEntities` that gives a part again] → the hub still lacks its full list,
  and the answer is a 503 until the limit. Documented: the refresh gives the full list.
