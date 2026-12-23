# Proposal

## Why

#230: the entities of a TV or a receiver are known when the driver is set up. Those of a home
automation hub are the devices of the user: tens to thousands, known only after the driver has
connected, and changed by the user at any time. The first such driver on this library is the one
for Home Assistant, which is being ported. Four things are missing for it:

- A hub is never wanted before it has entities. A device is wanted while a Remote is subscribed
  to one of its entities. After a setup and after a restart a hub has none, so a driver that
  waits for `wanted` never connects.
- The library answers `get_available_entities` and `get_entity_states` from what it keeps, at
  once. Before the first connection that is an empty list with code 200, as if the hub had no
  devices. After a standby it is the state of before the standby: the Remote asks right after
  `exit_standby`, before the driver has connected again.
- A driver cannot say "this is the list now". It works out itself what is new, changed and gone,
  with one call and one step of the engine per entity. `redefine` with the definition the entity
  has still sends `entity_available`.
- A driver does not know which entities a Remote subscribed to, nor its host name and language
  outside of a setup. A hub that pushes changes only for chosen entities needs the first, texts in
  the language of the user the last.

## What Changes

- **A hub.** `IntegrationHandle::add_hub(id)` adds a device that is a hub and returns a
  `HubHandle`. A hub is wanted while at least one Remote is connected, authenticated, awake and
  has not sent `disconnect`, also without entities and subscriptions. Wakes, releases, the
  supervisor and the wait of a command work as for any device (#229).
- **The whole list in one step.** `HubHandle::entity_list()` collects entities with `put`.
  `apply()` adds new entities and changes the ones that differ. `replace_all()` also removes the
  entities of the hub that are not in the list, and tells the library that the hub is loaded. An
  entity that did not change sends nothing. The list is one step of the engine and one item in the
  queue of a Remote, however long it is.
- **An answer waits for a hub that is loading.** The library knows whether a hub is loaded: from
  `replace_all` until its connection ends. While a Remote uses a hub that is not loaded and can be
  reached, the answers to `get_available_entities` and `get_entity_states` wait for the load, at
  most `IntegrationBuilder::refresh_wait`, 5 seconds by default. Then the library answers with
  what it has. Only the answer waits; every other message is handled.
- **No entities is not an empty list.** If a hub was never loaded and the driver has no entity at
  all, the answer is an error with code 503 instead of an empty list.
- **An error names its reason.** The text code in `msg_data.code` of an error response becomes a
  typed part of the API, `ErrorCode`. Three codes are new, all with status 503:
  `DEVICE_UNREACHABLE`, `DEVICE_UNAUTHORIZED` and `ENTITIES_LOADING`; `SERVICE_UNAVAILABLE` stays
  the fallback. The library sets them from the connection of a device and the state of a hub: for
  the 503 above, for a request for an entity that is not loaded yet, and for a command or browse
  request that is answered as unavailable while its device cannot be reached. A handler can name
  one itself with `CommandError::DeviceUnreachable` and `DeviceUnauthorized`. To tell the two
  apart, `DeviceConnection::Unauthorized` is new, and the supervisor reports it for refused
  credentials. A client that does not know a code uses the status code, as today.
- **A refresh on request** (optional). `HubHandle::set_refresh` sets a function that the library
  calls before it answers one of the two requests for a hub that is loaded. It is for a hub that
  does not push every added or removed entity and has to be read again.
- **Changes are not sent twice.** While the answer to `get_entity_states` of a Remote waits, the
  library sends that Remote no `entity_change`: the answer has every state.
- **The connected Remotes.** `IntegrationHandle::remotes()` gives the authenticated Remotes as a
  value that can be waited on: an id, the host name, the language, whether it is awake, and what it
  subscribed to. The library asks a Remote for its localization again at each `connect` and at
  each end of a standby, since the Integration API has no event for a changed language.
- **`redefine` with the same definition sends nothing.** Independent of hubs.
- A supervisor waits until a connect function it ended has stopped, before it reports the end of
  the connection. Nothing of an ended connection then arrives after the next one began.

Not part of it:

- **The list of codes in the Integration API.** The names have to be defined there, and the
  maintainers prepare that change. `design.md` lists what it needs. This change edits no other
  repository.
- **Error codes of setup and voice.** The Integration API has lists of their own for them.
- **A refresh limit per hub.** One limit for the driver, until a hub needs another.
- **Keep-alive, polling and reading from the hub.** They differ per hub and stay in the driver.
- **Events of a Remote for the driver** (`subscribe_events`, standby, the two requests). Declined
  in #18, and still: each driver would handle several Remotes, standby and time limits itself.

## Capabilities

### New Capabilities

- `hub-devices`: devices whose entities are known only after connecting: when they are wanted,
  when they count as loaded, how the answers about entities wait for them, and the refresh.
- `remote-information`: what a driver can read about the connected Remotes.
- `error-codes`: the text code of an error response: the list, its status codes, and where the
  library names a finer reason.

### Modified Capabilities

- `entity-registry`: a list of entities in one step; a definition that did not change sends
  nothing; the handle of an entity that a list put.
- `entity-state`: no `entity_change` for a Remote while its entity states wait.
- `device-lifecycle`: a hub is wanted without a subscription; a device that refused the
  credentials makes its entities unavailable.
- `connection-supervisor`: a connect function that was ended has stopped before the supervisor
  reports; refused credentials are reported as such.
- `driver-information`: the localization of a Remote is asked for again.

## Impact

**Integration API.** The change uses `get_available_entities`, `get_entity_states`,
`entity_command`, `browse_media`, `search_media`, `result`, `entity_available`, `entity_removed`,
`entity_change`, `get_version` (`hostname`) and `get_localization_cfg` (`language_code`), all of
API 0.21.1 and older. No new message and no new field. A Remote that reports an older version gets
the same messages. A Remote that does not list the `webview` entity type gets no
`entity_available` and `entity_removed`, as today, and reads the entities with its next request.

The three new text codes are values of the existing field `msg_data.code` of `result`. The API
defines that field as a free string and has no list of codes yet, so they need no API version: a
Remote of any version reads the status code 503. The list itself is to be added to the API.

**What a Remote notices.** An answer about entities can take up to the refresh wait, within the
10 seconds a Remote waits for it. A driver without any entity whose hub never loaded answers 503.
A Remote shows that as "Integration not available" for the available entities, and asks for the
entity states again after 2, 5, 10 and then every 30 seconds while it has an unavailable entity. A
command for an entity that is not loaded yet is answered with 503 in place of 404.

**Public API.** New, not breaking: `IntegrationHandle::add_hub` and `remotes`,
`IntegrationBuilder::refresh_wait`, the module `hub` with `HubHandle`, `EntityList`, `Refresh`,
`RefreshRequest` and `RefreshError`, the types `Remotes`, `RemoteInfo`, `RemoteId` and
`Subscribed`, `ErrorCode`, `CommandError::code` (public now), `CommandError::DeviceUnreachable`
and `DeviceUnauthorized`, and `DeviceConnection::Unauthorized`. The three enums that get a variant
are `non_exhaustive` already.

**What a driver without a hub notices.** `EntityHandle::redefine` with an unchanged definition
sends no event. A handler's `ServiceUnavailable` for an entity of a device that is unreachable is
sent with the code `DEVICE_UNREACHABLE`, with the same status 503. A supervisor reports refused
credentials as `Unauthorized`; the entities are unavailable as before.

**Code.** `src/engine/core.rs`, `src/engine/mod.rs`, `src/device.rs`, `src/integration.rs`,
`src/error.rs`, `src/protocol/outgoing.rs`, `src/entity/mod.rs`, `src/entity/handle.rs`,
`src/entity/worker.rs`, `src/media.rs`, `src/supervisor.rs`, and new `src/hub.rs` and
`src/remotes.rs`. The Remote simulator is not changed. Tests in the engine and a new
`tests/hubs.rs`. A new chapter "Hubs" in the book, an example `hub`, the changelog.

**Dependencies.** None new.

**Builds on** the change `release-after-standby` (#229, merged as `3c1f9ac`): its count of
releases and its mark of a released connection.
