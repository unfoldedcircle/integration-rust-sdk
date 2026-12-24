# Design

## Context

Current State Analysis, measured at commit `3c1f9ac` (`main`, with #229 merged). Paths are relative
to `crates/ucr-integration/src/`.

**Wanted.** `Core::refresh_wanted` (`engine/core.rs:1467`) takes a device as used by a session only
if the session is subscribed to one of its entities (`engine/core.rs:1473`). A device without
entities is never wanted. `add_device` runs no `refresh_wanted` (`engine/mod.rs:383`).

**Releases (#229).** `Use` has `wanted`, `wakes` and `releases` (`device.rs:329`). The engine counts
a release when a device goes from wanted to not wanted (`engine/mod.rs:546`). `DeviceRecord` has
`supervised` and `released` (`engine/core.rs:453`): `refresh_wanted` sets `released` when a supervised
device stops being wanted while it is `Connected` (`engine/core.rs:1489`), any report of a connection
clears it (`engine/core.rs:1394`). The supervisor selects on `wanted.released()`
(`supervisor.rs:443`), ends the function (`supervisor.rs:455`) and then reports the connection
(`supervisor.rs:461`). `Attempt` aborts its task when dropped and does not wait for it
(`supervisor.rs:557`).

**The two requests.** `get_available_entities` (`engine/core.rs:1664`) and `get_entity_states`
(`engine/core.rs:1728`) are answered in the step they arrive in, from the registry. Nothing tells
the driver. Before the first connection of a hub the answer is an empty list with code 200.

**Entity changes.** `send_change` (`engine/core.rs:1537`) sends a change to each subscribed session,
or notes it in `missed_changes` (`engine/core.rs:374`) for a session in standby. `end_standby`
(`engine/core.rs:2076`) replays them. The answer to `get_entity_states` clears `missed_changes` and
sets `read_states` (`engine/core.rs:1746`); until `read_states` is set, a new subscription sends no
states (`engine/core.rs:1685`).

**Definitions.** `redefine_entity` replaces the definition and announces it without comparing
(`engine/core.rs:729`, `:732`). An added entity is announced, and its attributes are sent to the
sessions that subscribed to its id (`engine/core.rs:702`).

**One step, one queue item.** The engine collects what one step sends to a connection in
`Links::send` (`engine/mod.rs:151`) and queues it as one batch at the end of the step
(`Links::flush`, `engine/mod.rs:168`, called at `engine/mod.rs:648`). The queue of a connection
holds `OUTBOUND_QUEUE` = 256 batches (`engine/mod.rs:39`, `transport.rs:275`); a full queue closes
the connection. The writer takes one batch and writes its messages one after the other
(`transport.rs:307`, `:464`), each within `WRITE_TIMEOUT` = 10 s (`transport.rs:44`). The unit test
`a_step_counts_once_however_much_it_sends` (`engine/mod.rs:707`) covers 1000 messages in one batch.

So the claim of #230 holds for a list that is one command: it is one step and one queue item, of
any length. Today it does not: 2000 calls of `add_entity` are 2000 commands and 2000 steps, each
with up to two messages per Remote. The driver waits for the engine after each call, not for the
writer. A Remote that reads slower than the driver adds has 256 batches waiting after a moment and
is closed as a slow consumer.

**Handlers.** `add_with` registers the handler in the lane of the device before the engine knows
the entity (`entity/handle.rs:94`, `entity/worker.rs:200`, a queue of 8, `entity/worker.rs:32`). A
command carries the registration key of its entity; a key that is gone is answered as not found
(`entity/worker.rs:408`, `:446`). A handle has an instance number of its own
(`entity/handle.rs:301`), and the engine acts only for the instance the entity was added with.

**What a Remote told.** The engine asks a Remote for its version, entity types and localization
after the authentication (`engine/core.rs:1566`) and keeps `api`, `core`, `os`
(`engine/core.rs:1854`) and `language_code` (`engine/core.rs:1878`), not the `hostname`. A driver
cannot read any of it.

**Error codes.** An error response is built from a status code and a text code given as two loose
values (`protocol/outgoing.rs:67`). Of its 15 call sites in `engine/core.rs`, 13 pass string
literals (`BAD_REQUEST`, `UNAUTHORIZED`, `NOT_FOUND`, `NOT_IMPLEMENTED`, `SERVICE_UNAVAILABLE`) and
2 the values of a `CommandError` (`engine/core.rs:850`, `:895`), whose `code` maps its seven
variants to strings and is crate-private (`entity/mod.rs:284`). The
supervisor reports `Unreachable` also for refused credentials (`supervisor.rs:501`), so the engine
cannot tell the two apart. The Integration API (0.22.0) defines the error object of `result` as two
strings, `code` and `message`, without a list of codes; its example uses `INV_ARGUMENT`.

**The Remote**, as the maintainers verified it in its firmware:

- It waits 10 seconds for the answer to `get_available_entities` and `get_entity_states`.
- It sends `get_entity_states` at every `device_state` event with the state `CONNECTED`, also an
  unchanged one. The library sends that event at `exit_standby` and at `connect`. A newer request
  replaces the one that waits; an answer to the older one is still taken.
- It asks for the entity states again after an error answer or an answer without states, after 2,
  5, 10 and then every 30 seconds, but only while it has an entity in the state `UNAVAILABLE`, as
  after the start of a driver. After a standby there is no retry.
- For `get_available_entities` it maps code 503 to "Integration not available" and any other error
  to an internal error. It keeps the available entities for 30 seconds and asks again on a reload,
  on an empty list, or after that time. It adds each `entity_available` to that list.
- For every error answer it reads the status code. It reads `code` and `message` of the error
  object only for its log, and the message for some status codes.
- For each `entity_available` it writes a log line and looks the entity up in its database.
  `entity_removed` makes a configured entity unavailable.
- A driver that runs on the Remote gets `exit_standby` after a wake, and no `connect`.

## Goals / Non-Goals

**Goals:**

- A hub connects without entities, and a Remote gets current answers about its entities after a
  wake and after a start, within the time it waits.
- A hub driver gives its list in one call, keeps no second list, and writes no code for the
  requests of a Remote.
- A list of 2000 entities costs one step and sends only what changed.
- An error tells its reason with a typed code.
- Nothing changes for a driver without a hub, except `redefine` with an unchanged definition and
  the finer error code of an unavailable device.

**Non-Goals:**

- A refresh limit per hub (open point 2 of #230).
- Keep-alive, polling and reading from the hub.
- Events of a Remote for the driver.
- Fewer `entity_available` events at the first load of a hub. See Risks.
- Error codes for setup and voice: the Integration API has lists of their own for them.

## Public API

Nothing here breaks existing code. `DeviceConnection`, `CommandError` and `Error` are
`non_exhaustive` already.

```rust
// crate root
impl IntegrationHandle {
    /// Adds a device that is a hub.
    pub async fn add_hub(&self, id: impl Into<String>) -> Result<HubHandle, Error>;
    /// The authenticated Remotes, as a value that can be waited on.
    pub fn remotes(&self) -> Remotes;
}

impl IntegrationBuilder {
    /// How long an answer about entities waits for a hub. Default 5 s; zero: no wait.
    pub fn refresh_wait(self, wait: Duration) -> Self;
}

pub enum DeviceConnection {
    // Connected, Connecting, Disconnected, Unreachable, and new:
    /// The device refused the credentials of the driver. Its entities are shown as unavailable.
    Unauthorized,
}

/// The text code of an error response. Each code belongs to one status code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    BadRequest, Unauthorized, NotFound, Timeout, Conflict, InternalError, NotImplemented,
    ServiceUnavailable, DeviceUnreachable, DeviceUnauthorized, EntitiesLoading,
}
impl ErrorCode {
    pub fn status(self) -> u16;            // 503 for the last four
    pub fn as_str(self) -> &'static str;   // "DEVICE_UNREACHABLE"
}
impl fmt::Display for ErrorCode {}

#[derive(Debug, Clone)]
pub struct Remotes { /* a watch */ }
impl Remotes {
    pub fn get(&self) -> Vec<RemoteInfo>;
    pub async fn changed(&mut self) -> Result<Vec<RemoteInfo>, Error>; // Error::Stopped
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemoteInfo {
    pub id: RemoteId,
    pub hostname: Option<String>,
    pub language: Option<String>,
    pub awake: bool,
    pub subscribed: Subscribed,
}

/// Identifies a Remote for as long as its connection lasts: the `conn` of the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RemoteId(u64);
impl fmt::Display for RemoteId {}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Subscribed {
    /// These ids, also of entities that do not exist.
    Only(Arc<BTreeSet<String>>),
    /// All entities but these ids.
    AllBut(Arc<BTreeSet<String>>),
}
impl Subscribed {
    pub fn contains(&self, entity_id: &str) -> bool;
}

// module `entity`
pub enum CommandError {
    // the seven variants of today, and new, both with status 503:
    DeviceUnreachable(String),
    DeviceUnauthorized(String),
}
impl CommandError {
    pub fn code(&self) -> ErrorCode;       // public now, typed
}

// module `hub`
#[derive(Debug, Clone)]
pub struct HubHandle { /* a DeviceHandle */ }
impl HubHandle {
    pub fn id(&self) -> &str;
    /// The hub as a device: its connection, `wanted`, the supervisor, single entities, `remove`.
    pub fn device(&self) -> &DeviceHandle;
    pub fn entity_list(&self) -> EntityList;
    pub async fn set_refresh(&self, refresh: impl Refresh) -> Result<(), Error>;
}

pub struct EntityList { /* the hub and the entities put so far */ }
impl EntityList {
    pub fn put<K: EntityKind>(
        &mut self, entity: Entity<K>, handler: impl CommandHandler<K>,
    ) -> Result<EntityHandle<K>, Error>;
    pub fn put_media_player<H>(
        &mut self, entity: Entity<MediaPlayer>, handler: H,
    ) -> Result<EntityHandle<MediaPlayer>, Error>
    where H: CommandHandler<MediaPlayer> + MediaBrowser;
    pub fn put_voice_assistant(
        &mut self, entity: Entity<VoiceAssistant>, handler: impl VoiceHandler,
    ) -> Result<EntityHandle<VoiceAssistant>, Error>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    /// Adds and changes. The other entities of the hub stay.
    pub async fn apply(self) -> Result<(), Error>;
    /// Adds, changes and removes the other entities of the hub: the hub is loaded.
    pub async fn replace_all(self) -> Result<(), Error>;
}

pub trait Refresh: Send + Sync + 'static {
    fn refresh(&self, what: RefreshRequest)
        -> impl Future<Output = Result<(), RefreshError>> + Send;
}
// Also implemented for `Fn(RefreshRequest) -> impl Future<Output = Result<(), RefreshError>>`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefreshRequest { AvailableEntities, EntityStates }

/// Why a refresh failed. For the log: a Remote is answered with what the library has.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RefreshError(String);
impl RefreshError { pub fn new(reason: impl Into<String>) -> Self; }
```

A hub driver, shortened:

```rust
let hub = handle.add_hub("home").await?;
let list_hub = hub.clone();
Supervisor::new(hub.device()).run(move |link| connection(link, list_hub.clone()));

async fn connection(link: Link, hub: HubHandle) -> Result<(), ConnectError> {
    let mut client = Client::connect().await?;      // Unreachable or Unauthorized
    link.connected().await;                          // commands reach the hub from here on
    let mut list = hub.entity_list();
    for device in client.read_all().await? {
        let light = Light::entity(device.id, device.name).with_attributes(device.state);
        match list.put(light, LightHandler::new(&client)) {
            Ok(handle) => client.remember(handle),
            Err(error) => warn!(%error, "an entity of the hub is left out"),
        }
    }
    list.replace_all().await.ok();                   // the hub is loaded
    loop {
        tokio::select! {
            () = link.released() => return Ok(client.close().await),
            event = client.next_event() => { /* handle.update(..), or a list with `apply` */ }
        }
    }
}
```

## Decisions

### 1. A hub is a flag of a device; its handle is a type of its own

`add_hub` adds a device with the flag `hub`. In `refresh_wanted` a session uses a hub whenever
`Session::uses_entities` holds, without looking at subscriptions. That is the only change to the
rule: `using`, the wakes, the releases, `supervised` and `released` of #229 work as they are.
`Command::AddDevice` runs `refresh_wanted` for a hub, since a hub can be wanted the moment it is
added.

`HubHandle` wraps a `DeviceHandle`. What only a hub can do is on `HubHandle`: `entity_list` and
`set_refresh`. Everything a device does is reached with `device()`.

- Alternative: `add_hub` returns a `DeviceHandle`, as #230 shows. Rejected: `set_refresh` and "the
  hub is loaded" would be methods of every device and fail or do nothing at run time for a TV.
- Alternative: `Deref` to `DeviceHandle`. Rejected: the API guidelines keep `Deref` for smart
  pointers, and `hub.device()` is one word more.
- Alternative: lists for every device. Left out: nobody asked, and it can be added without a break.

A hub is wanted by every awake Remote, also by one that has none of its entities configured, and
during a setup. That is wanted: the available entities are needed right after a setup.

### 2. The library knows whether a hub is loaded

#230 lets the driver decide in a `refresh` function whether the entities are up to date. For the
main case, the wake, that function would be "wait until connected and loaded" in every driver. The
library has all it needs to know this itself:

- A hub is **loaded** from a `replace_all` that the engine takes while the hub is not `released`.
- It stops being loaded when the engine sets `released` in `refresh_wanted` (a supervised hub stops
  being wanted while `Connected`), and at each report of a connection other than `Connected`.
- `loaded_once` is set with the first load and never cleared. It decides between an old answer and
  an error.

So "loaded" means: the registry has the full list, read over a connection that still lasts.

A hub **is loading** while it is wanted, not loaded, and its connection is neither `Unreachable`
nor `Unauthorized`. This includes `Disconnected` and `Connected`: after a wake the supervisor has
not reported yet, and after `Link::connected` the driver still reads the list.

Why the release, and not only what the driver reports: the socket of a suspended driver has
`enter_standby`, `exit_standby` and `get_entity_states` in it at once (#229). The engine handles
all three before the supervisor runs. Only the engine can know at the third message that the
connection is gone.

Why only for a supervised hub: the same reason as in #229. A driver without a supervisor may keep
its connection over a standby, and its pushes keep the registry current. It never reports again,
so each answer after a wake would wait the whole limit. Such a hub stays loaded. A driver that
closes its connection without a supervisor reports `Disconnected`, which ends the load; if it was
suspended, the first answer after the wake can be old, and the changes follow as events. The book
recommends the supervisor for a hub.

- Alternative: the `refresh` function of #230 decides. Rejected for the wake, kept as an option for
  a re-read, see decision 5.
- Alternative: every release ends the load. Rejected, see above.
- Alternative: a method `set_loaded`. Not needed: `replace_all` says it.

### 3. An answer waits in the core, the engine does not

`get_available_entities` and `get_entity_states` are answered at once unless a hub is pending
for the request. A hub is **pending** for a request while it is loading, or while a refresh of the
kind of the request runs or waits for it (decision 5).

If a hub is pending, the core keeps the request: connection, request id, kind and filter. It asks
the engine for a timer (`Effect::StartAnswerTimer`, as the authentication timer) and goes on. At the
end of each step that can change a hub (a list, a report of a connection, a change of `wanted`, a
finished refresh, a removed device, a timer) the core looks at the kept requests and answers each
one for which no hub is pending anymore, or whose timer fired. The answer is built then, from the
registry of that moment.

This is how the media browser works: the engine never waits (ADR 0002), a later input brings the
answer. Other messages of the Remote are handled in between.

- The limit is `refresh_wait`, 5 seconds by default: half of the 10 seconds the Remote waits. Zero
  turns the wait off.
- A hub that is `Unreachable` or `Unauthorized` is not pending. Its entities are unavailable
  already, and the supervisor is waiting for its next attempt. A hub that becomes unreachable ends
  the wait.
- At most 8 answers of one Remote wait. A further request is answered at once.
- A waiting answer is sent also when the Remote went to standby meanwhile: it is a response, not
  an event. With that standby the hub may stop being wanted, which ends the wait.

### 4. No entities and a hub that never loaded: an error

When an answer is built, the driver has a hub with `loaded_once` false, and the registry has no
entity at all, the answer is `result` with code 503 and a reason (decision 9).

With at least one entity the answer is 200 with what there is. This is open point 1 of #230 as the
maintainers decided it: two hubs of which one never loaded give 200 with the entities of the other.
The same holds for a driver with a fixed entity next to its hub, and for entities that `apply`
added before the first `replace_all`. The rest reaches a Remote as `entity_available` and
`entity_change` when the hub loads.

The Remote asks for the entity states again after a 503 while it has an unavailable entity, which
is the case after the start of a driver.

### 5. The refresh function is for a hub that is loaded

`Refresh::refresh(what)` is called when one of the two requests arrives for a hub that is wanted
and loaded. It brings the entities up to date and returns; the answer waits for it within the same
limit. It is not called for a hub that is not loaded: the driver is loading it anyway, and the
library waits for that.

Its use: a hub that does not push every added or removed entity. For the Home Assistant driver
with its component, `refresh(AvailableEntities)` reads the list again and gives it to
`replace_all`; `refresh(EntityStates)` returns at once.

- One refresh of a hub runs at a time, in a task of its own. A request of the same kind that
  comes meanwhile waits for the running one, with its own limit. A request of the other kind is
  queued: at most one refresh per kind waits per hub.
- An error is logged and the answer is sent. A panic counts as an error. The limit does not end the
  function: it goes on, and what it changes is sent as events.
- A refresh is ended when its hub stops being loaded or is removed. A function that hangs lives as
  long as its connection, not longer.
- `RefreshError` carries a text for the log and no error code. It cannot reach a Remote: the hub
  it belongs to is loaded, so the answer is 200. The reason for missing entities comes from the
  connection of the hub (decision 9).

- Alternative: call it for every request and every hub, as #230. Rejected: see decision 2.
- Alternative: only `AvailableEntities`. Kept both: a hub that is polled reads its states here, and
  an enum with one variant says less than it costs.

### 6. A list is one command

`EntityList::put` checks the entity as `add_entity` does (an empty id, `EntityKind::validate`) and
refuses an id that is in the list already. It is synchronous and returns the handle. `apply` and
`replace_all`:

1. send the handlers of the list to the lane of the hub in one message (the control message of
   a lane carries a list of registrations);
2. send one `Command::ApplyList` with the definitions, attributes, executors and the flag
   `replace`, and wait for the reply.

`Core::apply_list` runs in one step:

1. The hub exists with the instance of the handle, else `Error::UnknownDevice`.
2. No id of the list belongs to an entity of another device or without a device, else
   `Error::DuplicateEntity` and nothing is changed.
3. With `replace`: each entity of the hub that is not in the list is removed, as `remove_entity`.
4. Each entity of the list, in order:
   - not there: added, as `add_entity`;
   - there, in this hub and with the same entity type: the definition is replaced and announced
     if it differs; the attributes are taken as an update, which sends what differs; the reply
     names its instance (decision 7);
   - there with another entity type: removed and added.
5. With `replace`, and the hub not `released`: the hub is loaded.
6. `refresh_wanted`, and the look at the kept requests.

The engine then gives the lane what the core decided: a new entity gets its executor, the executor
of a kept entity is dropped, the executors of removed entities are cancelled.

**An entity that is kept keeps its handler**, its media browser and its voice handler. The ones in
the list are dropped. A command carries the key of the registration it was dispatched for. If a
list replaced the handler, a command that waits in the lane, as the button press that woke the
Remote and waits for the connection, would find its key gone and be answered as not found. The
handler of a hub entity therefore reaches the connection through shared state, as the book
describes it for every device ("The connection and the commands").

- Alternative: replace the handler. Rejected for the reason above; keeping commands alive over a
  replaced registration would change the lane, which also orders holds and releases.
- Alternative: `put` is infallible and `apply` reports invalid entities. Rejected: one odd entity
  of 2000 would fail the whole list. With a result per `put` the driver leaves it out and logs it.

**What a list sends.** At most one `entity_removed` or `entity_available` and one `entity_change`
per entity and Remote, all in one batch per Remote. An unchanged list sends nothing. A Remote in
standby gets the changes when it wakes up, as today.

**`redefine`** compares as well: the same definition sends nothing. The comparison is the equality
of `EntityDef`, so the order of the features counts. A driver builds its definitions the same way
each time.

### 7. A list returns a handle of the entity the hub has

`put` returns a handle before the engine has seen the list, and the handles of earlier lists have
to stay valid. One rule holds for every entity, listed or not: a handle acts on the entity it
belongs to until that entity is removed, and never on one that was added later with the same id.

A handle therefore no longer copies its instance number: it shares it with its clones in a cell.
`put` gives the handle a new instance, as `add_entity` does. The engine answers a list with the
instance of each entity that it kept, and the list writes those into the cells of its handles
before `apply` or `replace_all` returns:

- an entity that is new keeps the instance of its handle. Its handler was registered with that
  handle, so a command that arrives right after the step finds a valid handle;
- an entity the hub had already, with the same entity type, keeps its instance, and the handle of
  the list gets it: one more handle of the same entity. The handles of earlier lists and of an
  `add_entity` stay valid, and the entity keeps its handler (decision 6);
- an id that changes its entity type is removed and added, and the old handles are stale, as after
  any `remove`;
- an entity that a full list removed and a later list puts again is a new entity: the old handles
  are stale, the later list returns new ones. A driver takes the handles from each list.

Until its list is given, the handle of an entity that exists already has an instance that matches
nothing, so a report through it is ignored. The rustdoc of `put` says so.

- Alternative: derive the instance from the hub, the id and the entity type, so that an old handle
  works again when an entity comes back. Rejected by the maintainers: a second rule for stale
  handles, for listed entities only, is an inconsistency that drivers trip over.
- Alternative: `entity_list()` asks the engine for the instances the hub has. Rejected: a call
  that waits, a copy of 2000 ids per list, and an entity that is removed between that call and the
  list would come back with its old instance.
- Alternative: `apply` returns the handles instead of `put`. Rejected: the handles are typed and a
  list is not, so each `put` would return a typed ticket to redeem later.

### 8. No `entity_change` while the entity states wait

A session counts the `get_entity_states` requests it has waiting. While the count is not zero:

- `send_change` skips the session: no event, and no entry in `missed_changes`;
- a new subscription sends no states, as before the first `get_entity_states` of a session.

When an answer is sent, it clears `missed_changes` and sets `read_states`, as today, and the count
goes down.

A change is never lost. Let a subscribed entity change in step *t*.

- The count is zero and the session is awake: an event is sent in *t*, as today.
- The count is zero and the session is in standby: the entity is in `missed_changes`, and is
  replayed by `end_standby` or contained in the next answer, as today.
- The count is not zero: an answer of this session is built in a step *t'* ≥ *t*, when no hub is
  pending or at its timer at the latest. It lists every subscribed entity with all attributes, and
  the `UNAVAILABLE` of a hidden device, as they are in *t'*. The change of *t* is in the registry
  then. A withdrawn attribute is kept as `null` and is in the answer too.
- The answer is a 503 only when the registry is empty in *t'*, so no entity changed.
- The session is gone before *t'*: nothing is owed.

With two waiting requests, the changes between the first and the second answer are in the second.
Entities a session subscribes to during the wait are in the answer, because the answer follows the
subscriptions of *t'*. `entity_available` and `entity_removed` are not held back.

What it saves: after a wake, each entity that changed during the standby would be sent as an event
when the list arrives and again in the answer that follows in the same step.

### 9. Error codes are typed, and the library names the reason it knows

`ErrorCode` is the one list of text codes the library sends. Each code has its status code, so the
two cannot disagree: `outgoing::error` takes a code and a message, and the 13 literals in the core
go. ADR 0013 records where codes come from and how they are named.

Three codes are new, all with status 503, next to the generic `SERVICE_UNAVAILABLE`:

| Code | Meaning |
| --- | --- |
| `DEVICE_UNREACHABLE` | The driver cannot reach the device or hub behind the request. |
| `DEVICE_UNAUTHORIZED` | The device or hub refused the credentials of the driver. Not 401: that is about the credentials of the client itself. |
| `ENTITIES_LOADING` | The driver is connecting to a hub or reading its entities. Asking again soon helps. |

To tell refused credentials from an unreachable device, the driver reports them:
`DeviceConnection::Unauthorized` is new, hides the entities as `Unreachable` does, and is what the
supervisor reports after `ConnectError::Unauthorized`. A driver without a supervisor sets it with
`set_connection`.

**Where the library sets a code.**

| Response | When | Code |
| --- | --- | --- |
| to `get_available_entities`, `get_entity_states`: 503 of decision 4 | a hub that never loaded is loading | `ENTITIES_LOADING` |
| | else one is `Unauthorized` | `DEVICE_UNAUTHORIZED` |
| | else one is `Unreachable` | `DEVICE_UNREACHABLE` |
| | else, such as after `disconnect` | `SERVICE_UNAVAILABLE` |
| to `entity_command`, `browse_media`, `search_media` for an id the driver does not have, while a hub never loaded | as above | as above, with 503 in place of 404 |
| to `entity_command`, `browse_media`, `search_media`: the handler or the library answered `ServiceUnavailable` | the device of the entity is `Unreachable` | `DEVICE_UNREACHABLE` |
| | it is `Unauthorized` | `DEVICE_UNAUTHORIZED` |
| | else, also for an entity without a device | `SERVICE_UNAVAILABLE` |
| every other error response | | the generic code of its status, as today |

The first that applies counts. "Loading" comes first because it is the one reason that ends by
itself.

**How a driver names a more exact one.**

- For a command or a browse request: `CommandError::DeviceUnreachable(text)` and
  `CommandError::DeviceUnauthorized(text)`. The library sends them as they are, whatever the
  connection of the device, for a device behind a bridge for example. `ServiceUnavailable` is the
  generic answer, and the only one the library refines. `CommandError::code()` is public and
  returns the `ErrorCode`.
- For missing entities: through the connection of the hub, `ConnectError::Unauthorized` or
  `DeviceConnection::Unauthorized`. `RefreshError` names none, see decision 5.

For the second and third row the core needs the entity of a finished command:
`Input::CommandFinished` and `Input::MediaFinished` get its id.

A client that does not know a code uses the status code, which is 503 for all four. The Remote
reads only the status code today, so nothing changes for it.

- Alternative: codes as strings a driver passes. Rejected: a typo is a new code, and status and
  code can disagree.
- Alternative: the supervisor tells the engine the reason beside `Unreachable`. Rejected: a driver
  without a supervisor needs a way too, and one typed connection state serves both.
- Alternative: leave an unknown entity at 404 while a hub never loaded. Rejected: right after the
  start of the driver, the entity of a pressed button is not "not found", it is not loaded yet.

**What the Integration API needs** (a change of `core-api` that the maintainers prepare; this
change edits no other repository):

1. The `code` of the error object (`components/schemas/error`, the `msg_data` of `result`) is an
   extensible enum in upper snake case: the known values, and any other string for later ones.
2. The rule: a text code refines the status code. Each text code is sent with one status code
   only. A client that does not know a text code acts on the status code.
3. The generic codes that drivers send already, one per status code, valid for the `result` to any
   request:

   | `code` | Status | Meaning |
   | --- | --- | --- |
   | `BAD_REQUEST` | 400 | The request or its `msg_data` is not valid. |
   | `UNAUTHORIZED` | 401 | The client has not authenticated. |
   | `NOT_FOUND` | 404 | What the request names does not exist. |
   | `TIMEOUT` | 408 | The device did not answer in time. |
   | `CONFLICT` | 409 | The request conflicts with one that is running. |
   | `INTERNAL_ERROR` | 500 | The driver failed for another reason. |
   | `NOT_IMPLEMENTED` | 501 | The driver or the entity does not support the request. |
   | `SERVICE_UNAVAILABLE` | 503 | Not available at the moment, without a finer reason. |

4. The new codes, all with status 503, valid for the `result` to `get_available_entities`,
   `get_entity_states`, `entity_command`, `browse_media` and `search_media`:

   | `code` | Meaning |
   | --- | --- |
   | `DEVICE_UNREACHABLE` | The driver cannot reach the device or hub behind the request. |
   | `DEVICE_UNAUTHORIZED` | The device or hub refused the credentials of the driver. The user has to set the driver up again. |
   | `ENTITIES_LOADING` | The driver is connecting to its hub or reading its entities: the entities are not known yet. A client may ask again. |

5. `get_available_entities` and `get_entity_states` can be answered with a `result` with code 503
   in place of their response. The Remote handles both today.
6. The example of `result` uses `BAD_REQUEST` in place of `INV_ARGUMENT`.

No message, field or API version is needed for this change to work.

### 10. The connected Remotes are a watch value

The core marks its list of Remotes as changed when a session authenticates or ends, when its
standby, host name or language changes, and when a subscription changes. After a step with such a
change the engine publishes a new list on a `watch` channel. `IntegrationHandle::remotes()` hands
out a receiver. A handle of no running driver, as in a setup script, has an empty list that never
changes.

- `Subscribed` holds its ids in an `Arc`. A session keeps the set it published last, so a step
  that changed only the standby copies no ids.
- The `hostname` of the `get_version` answer is kept.
- `get_localization_cfg` is sent again at each `connect` event and at each end of a standby,
  unless such a request is not answered yet. The first `connect` of a session usually finds the
  first request unanswered or just answered; one extra request there does no harm.

Reading subscriptions does not undo ADR 0005: the library still decides what each Remote is sent.
A driver reads them to tell its hub what to push.

- Alternative: only at `connect`, as #230. Extended: a driver that runs on the Remote gets
  `exit_standby` after a wake and no `connect`, so it would never ask again.

### 11. The supervisor waits for a function it ended

`Attempt` gets `end()`, which aborts the task and waits until it has stopped. The supervisor calls
it where it drops the attempt today (`supervisor.rs:455`). A task that is being aborted on another
thread could otherwise still send a list after the supervisor reported `Disconnected` and
`Connecting`, and the list would count as the load of the next connection. With the wait, everything
an ended function sent is in the queue of the engine before the report, and the rule of decision 2
is sound. A `replace_all` of the old connection either finds the hub `released` and does not load
it, or it loads it and the report that follows ends the load.

It also gives what #229 wanted: never two connect functions of one device at a time. A function
that blocks its thread without an await cannot be aborted either way; it now delays the next
attempt instead of running beside it.

## Bounds

| Bound | Value | When it is exceeded |
| --- | --- | --- |
| Wait of an answer for its hubs (`refresh_wait`) | 5 s, set by the driver; 0 turns it off | the answer is sent with what the registry has, or the 503 of decision 4 |
| Answers of one Remote that wait | 8 | a further request is answered at once |
| Refreshes of one hub | 1 running, 1 waiting per kind | a further request waits for the same one |
| Life of a refresh | until the hub stops being loaded or is removed | the task is ended |
| Entities in a list | none | one command and one step; time and memory grow with the list |
| What a list sends to one Remote | 2 messages per entity, in one batch | counts once toward the 256 batches of a connection |
| Localization requests of a Remote | 1 unanswered | no further one is sent |

Measured before, on x86-64 with `add_entity`: 3.0 kB of heap per entity, 2000 entities registered
in 36 ms and answered in 3.3 ms.

Measured with this change, on an ARM laptop of 2021, with the Remote simulator: a list of 2000
switches and three Remotes, of which one subscribed to all entities, one to none, and one is in
standby. Five runs each; the test `a_list_of_two_thousand_entities_is_one_step_for_every_remote`
of `tests/hubs.rs` prints the numbers.

| | Debug build | Release build |
| --- | --- | --- |
| `replace_all` of 2000 new entities, from the call to its return | 28 to 34 ms | 6.2 to 6.8 ms |
| until the two awake Remotes have read their 6000 events | 115 to 122 ms | 28 to 44 ms |
| `replace_all` of the same list again, which sends nothing | 8 to 11 ms | 2 to 12 ms |
| `get_entity_states` with 2000 states, request to response | 13 to 14 ms | 2.2 to 2.9 ms |

The call includes the registration of 2000 handlers in the lane and the step of the engine. The
Remotes read nothing while the list is taken, and all three stay connected: the list is one item
in the queue of each. A Remote is slower than the simulator; that is to be measured with the
ported driver.

## Risks / Trade-offs

Failure Mode Analysis. The change touches dispatch and ordering, standby and reconnect, and what is
queued for the transport.

- [The driver never calls `replace_all`, or the hub hangs while it reads] → each of the two
  requests waits the limit and is answered then, with a line in the log at info level. The book
  says that a hub has to give its full list.
- [The hub is slow, more than 5 s] → the answer has the old states; the list sends the changes as
  events. After the start of the driver the answer is a 503, and the Remote asks again.
- [`replace_all` with an incomplete list] → the missing entities are removed and a Remote shows the
  configured ones as unavailable, until a later list brings them back, with new handles
  (decision 7). The driver's matter: `apply` until the hub is ready, as the book says.
- [A list of an old connection arrives late] → it is taken, as any update of an old connection is;
  it does not make the hub loaded (decisions 2 and 11), and the next full list corrects it.
- [A driver task that outlives its connect function gives a full list of the old connection] → the
  hub counts as loaded with old entities until the next full list. Not prevented; the book says to
  end such tasks with the function.
- [A Remote disconnects while its answer waits] → the kept request goes with the session; the
  timer finds nothing.
- [A Remote sends many of the two requests] → 8 wait, the rest are answered at once.
- [A refresh function hangs or panics] → the answers are sent at the limit; the task ends with the
  connection of the hub; a panic is caught and logged.
- [A command arrives while a list is taken] → the list is one step; the command is dispatched
  before or after it, to a handler that stays (decision 6).
- [A Remote reads a large batch slowly] → the batch is one queue item, and each message has the
  write timeout of 10 s. The steps that follow queue behind it: a Remote that has not read the
  batch after 256 further steps with messages for it is closed, as today. Updates of entities the
  Remote did not subscribe to are no steps for it.
- [The engine is busy with one long step] → a list of 2000 entities is one step, measured in
  phase B. The step grows with the list, and no size limit is introduced: a full list has to be one
  list. The book names the measured numbers.
- [The first load sends one `entity_available` per entity to each Remote that knows the event] →
  as 2000 calls of `add_entity` do today, now in one batch. The Remote writes a log line and makes
  a database lookup for each. It happens once per start of the driver. See Open Questions.
- [A driver keeps the handle of an entity that a full list removed] → its reports are ignored
  when the entity comes back, as for any removed entity. The driver takes the handles from each
  list; the book and the example show a map that is rebuilt with the list.
- [A report through the handle of a list that is not given yet] → ignored for an entity that
  exists already. Documented at `put`; the driver reports after `apply` or `replace_all`.
- [`DeviceConnection::Unauthorized` reaches code that matches the enum] → the enum is
  `non_exhaustive`, and a driver only sets it. The entities are unavailable as before.
- [A client depends on `SERVICE_UNAVAILABLE` as text] → none known; the Remote reads the status
  code. The changelog names the finer codes.
- [A hub is wanted by a Remote that uses none of its entities] → the driver stays connected to the
  hub while any Remote is awake. Accepted: the entities are needed for the setup and the list of
  available entities, and the library cannot know which hub an unknown id belongs to.

## What changed while implementing

- **The handle of a listed entity** follows the one rule for stale handles (decision 7), as the
  maintainers asked. A handle shares its instance with its clones, and a list sets it.
- **Tests.** The command that waits in the lane while a list arrives, and the failures of `put`,
  are end-to-end tests in `tests/hubs.rs`, not unit tests of the engine loop: the loop has no
  harness without a server. `tests/contract.rs` is unchanged: an error response has the shape it
  had, with another text in `code`, which the schema takes as any string.
- **The example** uses `replace_all` only. The book shows `apply` for a hub that starts up.
- **Logging.** An answer at the limit is logged at info level, each time. The 503 for missing
  entities is logged at debug level: a Remote repeats that request every 30 seconds.
- **`CommandFinished` and `MediaFinished`** carry the entity id, as planned; `media::spawn` takes
  the asker as one value, to stay within the number of arguments the lints allow.

## Migration Plan

Nothing to do for a driver without a hub. It notices two things: `redefine` with an unchanged
definition sends no event, and an unavailable answer for an entity of an unreachable device has the
code `DEVICE_UNREACHABLE` with the same status 503.

Verification target: unit tests of the core (input to effects) and of the engine loop, and
end-to-end tests with the Remote simulator in a new `tests/hubs.rs`: the wake-up sequence with the
messages held back as in `tests/supervisor.rs`, a slow hub, a hub that never loads and an empty
hub, two hubs, a refresh, the error codes, and a list of 2000 entities with three Remotes. Built
with `--all-features` and `--no-default-features`. No test needs a Remote. A check on a Remote with
the ported driver follows with that port.

## Open Questions

None. The maintainers answered the questions of the plan on 2026-12-23: `HubHandle` as a type of
its own, the kept handler, `Attempt::end`, `put_voice_assistant`, the 503 for an unknown entity
while a hub never loaded and the refinement of `ServiceUnavailable` are confirmed; the handle of
a listed entity follows the one rule of decision 7.

## Follow-ups

- Whether the library should send no `entity_available` to a Remote that has not asked for the
  available entities in its session. It would spare the Remote 2000 events at each start of the
  driver; a configured entity whose definition changed while the driver was off would then be
  updated only with the next `get_available_entities`. To be measured on a Remote first. Not part
  of this change.
- The list of error codes in the Integration API (decision 9).
