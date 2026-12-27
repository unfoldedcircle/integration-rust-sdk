# Proposal

## Why

A driver for a home automation hub that disconnects in standby reads the whole hub after each
wake, because only `EntityList::replace_all` makes a hub loaded: 297 kB for an installation with
656 entities, while a Remote uses a few of them. Many hubs can be asked for single entities, and
then only for their changes (1.1 kB for five entities). Such a driver wants to read the entities
the Remotes subscribed to after a connect, and the whole list only when a Remote asks for the
available entities (#253).

Two pieces are missing:

1. A list for a part of the hub that makes it loaded. `replace_all` removes every entity that is
   not in the list. `apply` removes nothing and does not make the hub loaded, so a request for the
   entity states waits until its limit and is answered with the old states.
2. A refresh for a request that waited for the load. `start_refreshes` skips a hub that is not
   loaded, which is right while loading means that the whole list was read. With a part, a request
   for the available entities that came while the driver connected would be answered with the
   part: right after a setup, an empty list.

## What Changes

- `EntityList::replace(ids)`: gives the list as the current state of the entities `ids`. The
  entities of the hub with one of the ids that are not in the list are removed, the other
  entities of the hub stay, and the hub is loaded until its connection ends. An entity of the
  list that is not one of `ids` is `Error::InvalidEntity`, and nothing is changed. `ids` can be
  empty.
- After a part, waiting `get_entity_states` are answered; waiting `get_available_entities` get a
  refresh with `RefreshRequest::AvailableEntities` first. The refresh wait still counts from the
  request. After `replace_all` nothing changes.
- As long as the full list of a hub was never given since the start: `get_available_entities` is
  answered with the 503 error of missing entities instead of the part, `get_entity_states` with
  what the registry has, and a command for an unknown entity with 503 instead of 404.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `hub-devices`: a part of the list loads a hub; waiting available entities get a refresh after a
  part; a part is not the available entities until the full list was given once.
- `entity-registry`: a part replaces the entities of its ids.

## Impact

- API: one new method, `EntityList::replace`. No change of existing signatures, and no change for
  drivers that do not call it. No new dependency.
- Code: `src/hub.rs`, `src/engine/core.rs`, `src/engine/mod.rs`; unit and end-to-end tests; the
  chapter "Hubs"; CHANGELOG.
