# Hubs

The entities of a TV or a receiver are known when the driver is set up. Those of a home automation hub are the devices
of the user: tens to thousands, known only after the driver has connected to the hub, and changed by the user at any
time. This chapter shows how to write a driver for such a hub: when it connects, how it gives its entities to the
library, and what a Remote sees meanwhile.

The example [hub](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/hub.rs)
is a whole hub driver with a simulated hub. The types are in the module `ucr_integration::hub`.

## When a driver is a hub

A driver is a hub driver when both are true:

- it learns its entities from the device, after it has connected;
- the list can change while the driver runs.

A bridge with a fixed set of entities that is stored at the setup is a [device](devices.md), not a hub.

A hub is a device with three additions:

| | A device | A hub |
| --- | --- | --- |
| Wanted | while an awake Remote is subscribed to one of its entities | while an awake Remote is connected, also without entities |
| Entities | added one by one with `add_entity` | given as a list, in one step |
| Requests of a Remote for the entities | answered at once | wait until the hub is loaded, within a limit |

The driver writes no code for the requests of a Remote. There is no handler for `get_available_entities`,
`get_entity_states`, `subscribe_events` or standby. The driver connects, gives the list, and reports changes.

## Adding a hub

`IntegrationHandle::add_hub` adds a hub and returns a `HubHandle`. A hub has no entities at first. From the example
`hub`:

```rust
// No entities yet: they are known once the driver is connected to the hub.
let hub = handle.add_hub("acme-home").await?;

// Connected while a Remote is awake, tried again while the hub cannot be reached.
let supervised = hub.clone();
Supervisor::new(hub.device())
    .run(move |link| connection(link, supervised.clone(), home.clone(), handles.clone()));
```

| Method of `HubHandle` | What it does |
| --- | --- |
| `id()` | the id of the hub |
| `device()` | the hub as a `DeviceHandle`: `wanted`, `set_connection`, the supervisor, single entities, `remove` |
| `entity_list()` | starts a list of entities |
| `set_refresh(refresh)` | sets a function that reads the hub again before an answer, see [A refresh on request](#a-refresh-on-request) |

Everything in [Devices and their connections](devices.md) holds for a hub: the connection states, the supervisor, the
wait of a command for its device, the order of commands. A driver can have several hubs, and devices next to them.

## The lifecycle

A hub is *wanted* while at least one Remote is connected, authenticated, not in standby, and has not asked the driver to
disconnect. It needs no entities and no subscription. So after a setup and after a restart the driver connects and
finds out what the entities are.

1. A Remote connects or wakes up. The hub is wanted, and `woken` fires.
2. The supervisor calls the connect function. The driver connects to the hub and calls `Link::connected`.
3. The driver reads all entities of the hub and gives them to `EntityList::replace_all`. The hub is *loaded* now.
4. The driver reports changes with `EntityHandle::update`, and new or removed entities with a list.
5. The last Remote goes to standby or leaves. The hub is not wanted anymore, and the supervisor releases the
   connection. The hub is not loaded anymore.

Call `Link::connected` before the driver reads the entities, not after. A command that woke the Remote
[waits for the connection](devices.md#connection-states), and the list can take a moment.

From the example `hub`, the connect function:

```rust
async fn connection(link: Link, hub: HubHandle, home: AcmeHome, handles: Handles) -> Result<(), ConnectError> {
    home.connect().await?;
    let mut switched = home.switched.subscribe();
    // Commands reach the hub from here on.
    link.connected().await;

    // The full list, at each connection. A request of a Remote for the entities or their
    // states that arrived meanwhile is answered now.
    if let Err(error) = load(&hub, &home, &handles).await {
        warn!(%error, "the outlets are not loaded");
    }

    loop {
        tokio::select! {
            // No Remote is awake anymore.
            () = link.released() => {
                home.disconnect();
                return Ok(());
            }
            change = switched.recv() => { /* update the entity that changed */ }
        }
    }
}
```

A hub is wanted by every awake Remote, also by one that uses none of its entities, and during a setup. The list of
available entities is needed then.

## The list of entities

`HubHandle::entity_list()` starts an `EntityList`. Put each entity with its handler, then give the list. From the
example `hub`, shortened:

```rust
async fn load(hub: &HubHandle, home: &AcmeHome, handles: &Handles) -> Result<(), Error> {
    let mut list = hub.entity_list();
    let mut listed = HashMap::new();
    for (id, name, on) in home.read_outlets().await {
        let state = if on { SwitchState::On } else { SwitchState::Off };
        let outlet = Switch::entity(id.clone(), name).with_attributes(state);
        match list.put(outlet, handler(home)) {
            Ok(handle) => drop(listed.insert(id, handle)),
            Err(error) => warn!(%error, "an outlet is left out"),
        }
    }
    list.replace_all().await?;
    // The handles of this list: those of outlets that are gone are of no use anymore.
    *handles.lock().unwrap() = listed;
    Ok(())
}
```

| Method of `EntityList` | What it does |
| --- | --- |
| `put(entity, handler)` | puts an entity with its `CommandHandler`, and returns its `EntityHandle` |
| `put_media_player(entity, handler)` | puts a media player whose handler is also its `MediaBrowser` |
| `put_voice_assistant(entity, handler)` | puts a voice assistant with its `VoiceHandler` |
| `len()`, `is_empty()` | how many entities the list has |
| `apply()` | gives the list: adds and changes. The other entities of the hub stay |
| `replace(ids)` | gives the list as the current state of the entities `ids`: adds, changes, and removes those of `ids` that are not in it. The hub is loaded for them, see [Only what the Remotes use](#only-what-the-remotes-use) |
| `replace_all()` | gives the list as the full list: adds, changes, and removes the entities of the hub that are not in it. The hub is loaded |

`put` checks the entity as `add_entity` does. It fails with `Error::InvalidEntity` for an empty id or a definition the
kind cannot use, and with `Error::DuplicateEntity` for an id the list has already. The list is as it was then: log the
entity, leave it out, and go on. One odd device of 2000 should not cost the other 1999.

**What a list sends.** For each entity, the library compares with what the hub has:

| The entity | What is sent |
| --- | --- |
| is new | `entity_available`, and its attributes to the Remotes that subscribed to its id |
| has another definition: name, features, options | `entity_available` |
| has attributes that differ | `entity_change` with those attributes, as an `update` |
| is the same | nothing |
| is not in a full list, or is not in a part and one of its ids | `entity_removed` |

So the same list after each reconnect costs no message. The library takes a list in one step: a Remote sees all of
its changes or none, and the list counts once toward what waits to be sent to a Remote, however long it is.

A list fails as a whole, and changes nothing, when one of its ids belongs to an entity of another device or to an
entity without a device (`Error::DuplicateEntity`), and when the hub was removed (`Error::UnknownDevice`).

**An entity keeps its handler.** For an entity that the hub has already, the handler in the list is dropped, and the
entity keeps the one it was added with. A command that waits for the hub would otherwise lose its handler in the
middle. So a handler must not own the connection it was created with. It reaches the hub through state it shares with
the connect function, as in [The connection and the commands](devices.md#the-connection-and-the-commands). In the
example, the handler holds the `AcmeHome`, which outlives each connection, and answers
`CommandError::ServiceUnavailable` while there is no connection.

**Handles.** `put` returns the handle of the entity, and it works once the list is given. For an entity the hub has
already, it is one more handle of that entity: the handles of earlier lists stay valid. Until the list is given, an
`update` through the new handle of such an entity is ignored, so report after the list is given. As for every
entity, a handle is of no use after its entity was removed, also when a later list puts an entity with the same id
again. So take the handles from each list, as the example does with its map.

An entity with the same id and another entity type is another entity: the old one is removed and the new one added.
Give an id to one entity only, either with `add_entity` or with lists.

### While a hub starts up

A hub that is starting up can give an incomplete list for a while. `replace_all` would remove the entities that are
missing, a Remote would show them as unavailable, and a minute later they would come back as new entities. Whether
the hub is ready is the driver's to know:

```rust
let list = read(&client).await?;
if client.is_ready() {
    list.replace_all().await?;
} else {
    // Add and change what is there, remove nothing. The hub is not loaded yet.
    list.apply().await?;
}
```

Use `apply` also for a device that appears while the driver is connected, and remove a single entity with
`EntityHandle::remove`. `apply` never tells the library that the hub is loaded. `replace_all` does: call it once the
driver has the whole list, at each connection, also when the hub has no devices.

### Only what the Remotes use

Reading the whole hub at each wake can cost a lot: hundreds of entities, while a Remote uses a few. A hub that can be
asked for single entities can be read for those only. After a connect, the driver reads the entities the Remotes
subscribed to, see [The connected Remotes](#the-connected-remotes), and gives them to `replace(ids)` with their ids:

```rust
let ids: Vec<String> = subscribed_ids(&handle.remotes().get());
let mut list = hub.entity_list();
for device in client.read(&ids).await? {
    list.put(entity_of(&device), handler(&client))?;
}
// The hub is loaded for these entities. The other entities of the hub stay.
list.replace(ids).await?;
```

- An entity of the hub with one of the ids that is not in the list is removed: the hub does not have it anymore.
  The other entities of the hub stay as they are.
- An entity in the list that is not one of the ids is an error, `Error::InvalidEntity`, and nothing is changed.
- The ids can be empty, when no Remote uses an entity. The hub is loaded.
- The hub is loaded until its connection ends, as after `replace_all`.

The requests of a Remote that waited for the load:

| Request | After `replace(ids)` | After `replace_all()` |
| --- | --- | --- |
| `get_entity_states` | answered | answered |
| `get_available_entities` | a [refresh](#a-refresh-on-request) for `AvailableEntities` first, then answered | answered |

So a driver that gives parts sets a refresh function that reads the whole list for `AvailableEntities` and gives it
to `replace_all`. The refresh wait counts from the request, not from the refresh. A Remote that subscribes to more
entities while the hub is loaded needs nothing more: the refresh for `EntityStates` runs before the answer, and
`remotes()` has the new subscription by then.

**Until the whole list was given once,** the library has a part of the hub only. As long as `replace_all` was never
called for the hub since the driver started:

- `get_available_entities` is not answered with the part. If the refresh fails, is missing, or takes longer than the
  refresh wait, the answer is an error with status 503 and `ENTITIES_LOADING`, see [Error codes](#error-codes).
- `get_entity_states` is answered with what the library has, also when that is no entity.
- A command for an entity the driver does not have is answered with 503 and `ENTITIES_LOADING`, not 404: the entity
  may be one that was not read yet.

After the first `replace_all`, everything is as for a hub that gives the whole list, also over later connections that
give a part only.

## What a Remote sees

A Remote asks for the entities and for their states on its own: `get_entity_states` right after it connects and
right after it wakes up, `get_available_entities` when the user opens the list of entities or ends a setup. The
library answers both from what it keeps. For a hub it knows whether that is current.

A hub is *loaded* from `replace_all`, or from `replace` for a part, until the connection it was read over ends:

- the driver reports a connection other than `Connected`: the hub is not loaded anymore;
- a hub with a supervisor stops being wanted: the hub is not loaded anymore, also when a Remote wants it again before
  the supervisor looked, and also when the list came before `Link::connected`. The supervisor closes that connection,
  or ends the attempt, and makes a new one.

While a Remote uses a hub that is not loaded, the answers to the two requests wait for the load. Only the answers
wait: commands and every other message are handled meanwhile.

| The hub | The answer |
| --- | --- |
| is loaded | at once |
| connects, or is connected and not loaded yet | when the hub is loaded, at most after the refresh wait |
| is `Unreachable` or `Unauthorized`, also while the driver tries again | at once: its entities are unavailable, and nobody knows when it comes back |
| is not wanted, as after `disconnect` | at once |

`IntegrationBuilder::refresh_wait` sets the limit: 5 seconds by default, half of the 10 seconds a Remote waits for the
answer. Zero turns the wait off. When the time is over, the library answers with what it has, and what the hub brings
later is sent as events. At most 8 answers of one Remote wait; a further request is answered at once.

While the entity states of a Remote wait, the library sends that Remote no `entity_change`: the answer has every
state, as it is when the answer is sent. No change is lost, and none is sent twice.

**No entities is not an empty list.** While a hub was never loaded and the driver has no entity at all, the answer is
an error with status 503, not a list without entries: an empty list would tell the Remote that the hub has no devices.
The Remote asks for the entity states again after a 503, after 2, 5 and 10 seconds and then every 30 seconds. With at
least one entity, of another hub or added by `apply`, the answer is the list of what there is, and the rest follows as
events when the hub is loaded. A hub that was loaded with an empty list has no devices: the answer is an empty list.

The error names its reason with a text code, see [Error codes](#error-codes).

### The wake-up, step by step

A driver that runs on the Remote is suspended with it. When it goes on, it finds `enter_standby`, `exit_standby` and
`get_entity_states` in its socket at once, and its connection to the hub is dead.

| | What arrives | What the library does | What the driver does |
| --- | --- | --- | --- |
| 1 | `enter_standby` | the hub is not wanted and not loaded anymore | |
| 2 | `exit_standby` | the hub is wanted again; sends `device_state`; asks the Remote for its language | |
| 3 | `get_entity_states` | keeps the request: the hub is not loaded | |
| 4 | | | the supervisor releases the old connection and calls the connect function |
| 5 | | commands for the hub reach their handlers | connects, calls `Link::connected` |
| 6 | | takes the list: sends `entity_available` and `entity_removed` for what changed; the hub is loaded | reads the entities, `replace_all` |
| 7 | | answers `get_entity_states` with the states of now | |

If the hub is slow, step 7 comes first: after the refresh wait the Remote gets the states of before the standby, and
step 6 sends each change as an `entity_change`.

## Error codes

An error response has a status code, as in HTTP, and a text code that names the reason. Each text code belongs to one
status code, so a client that does not know a text code acts on the status code. `ErrorCode` lists them. Three name why
something is not available, all with status 503:

| `ErrorCode` | Text code | Meaning |
| --- | --- | --- |
| `DeviceUnreachable` | `DEVICE_UNREACHABLE` | the driver cannot reach the device or hub |
| `DeviceUnauthorized` | `DEVICE_UNAUTHORIZED` | the device or hub refused the credentials of the driver |
| `EntitiesLoading` | `ENTITIES_LOADING` | the driver is connecting to a hub or reading its entities |
| `ServiceUnavailable` | `SERVICE_UNAVAILABLE` | not available, without a finer reason |

The library names the reason it knows:

- **No entities, and a hub that was never loaded** (`get_available_entities`, `get_entity_states`):
  `ENTITIES_LOADING` while such a hub connects or is read; else `DEVICE_UNAUTHORIZED` or `DEVICE_UNREACHABLE` if the
  driver reported the hub so, also while it tries again; else `SERVICE_UNAVAILABLE`. A hub that was given a part only
  counts as never loaded here, except for `get_entity_states`.
- **`get_available_entities` while a hub was given a part only**, see
  [Only what the Remotes use](#only-what-the-remotes-use): the same codes, also when the driver has entities.
- **A command or a browse request for an entity the driver does not have, while a hub was never loaded:** the same
  code with 503, in place of 404. Right after the start of the driver, the entity of a pressed button is not "not
  found", it is not loaded yet.
- **A handler answers `CommandError::ServiceUnavailable`** for an entity of a device or hub that the driver reported
  as `Unreachable` or `Unauthorized`: `DEVICE_UNREACHABLE` or `DEVICE_UNAUTHORIZED`. In every other case
  `SERVICE_UNAVAILABLE`. The message is the one of the handler.

The driver says which it is through the connection of the hub. The supervisor reports `DeviceConnection::Unreachable`
after `ConnectError::Unreachable` and `DeviceConnection::Unauthorized` after `ConnectError::Unauthorized`; a driver
without a supervisor sets them with `set_connection`. A handler can also name the reason itself, whatever the
connection is, for a device behind a hub that is connected: `CommandError::DeviceUnreachable(text)` and
`CommandError::DeviceUnauthorized(text)`. `CommandError::code()` returns the `ErrorCode` of an error.

## A refresh on request

Some hubs do not tell the driver about every added or removed device. `HubHandle::set_refresh` sets a function that the
library calls before it answers one of the two requests, for a hub that a Remote uses and that is loaded. From the
example `hub`:

```rust
let (of, read, kept) = (hub.clone(), home.clone(), handles.clone());
hub.set_refresh(move |what: RefreshRequest| {
    let (hub, home, handles) = (of.clone(), read.clone(), kept.clone());
    async move {
        if what != RefreshRequest::AvailableEntities {
            return Ok(());
        }
        let loaded = load(&hub, &home, &handles).await;
        loaded.map_err(|error| RefreshError::new(error.to_string()))
    }
})
.await?;
```

`RefreshRequest` tells which request it is for: `AvailableEntities` or `EntityStates`. Return at once when there is
nothing to read. The enum is `non_exhaustive`, so compare or match with `_`.

- The answer waits for the function, within the refresh wait. After that the answer is sent, the function goes on, and
  what it changes is sent as events.
- One refresh of a hub runs at a time. A request of the same kind that arrives meanwhile waits for the running one.
- An error or a panic is logged, and the Remote gets the entities the library has. A `RefreshError` is a text for the
  log.
- The function is not called for a hub that is not loaded. The driver is connecting or reading the list anyway, and
  the library waits for that. After a part, `get_available_entities` that waited for the load gets a refresh.
- A refresh is ended when the hub stops being loaded or is removed.

Most hubs need no refresh function: a hub that pushes every change keeps its entities current.

## The connected Remotes

A hub that reports changes only for chosen entities has to be told which ones. `IntegrationHandle::remotes()` returns
the Remotes that are connected and authenticated, as a value that can be waited on:

```rust
let mut remotes = handle.remotes();
loop {
    let list = remotes.get();
    let awake = list.iter().filter(|remote| remote.awake);
    let wanted = |id: &str| awake.clone().any(|remote| remote.subscribed.contains(id));
    // Tell the hub which entities to report.
    remotes.changed().await?;
}
```

| Field of `RemoteInfo` | What it is |
| --- | --- |
| `id` | identifies the Remote for as long as its connection lasts; the `conn` of the log |
| `hostname` | the host name of the Remote, if it reported one |
| `language` | its language, such as `de_CH`, if it reported one |
| `awake` | whether it uses its entities: it is not in standby and has not asked the driver to `disconnect` |
| `subscribed` | what it subscribed to: `Subscribed::Only(ids)`, or `Subscribed::AllBut(ids)`; `contains(id)` tells for one id |

The subscribed ids are those the Remote asked for, also of entities the driver does not have.

The library still decides what each Remote is sent: report every change the hub tells, whoever is listening. The
Integration API has no event for a changed language, so the library asks a Remote again each time it wakes up or sends
`connect`.

## With and without a supervisor

Use a `Supervisor` for a hub. It closes the connection when the last Remote goes to standby and makes a new one at the
wake, and it tells the library, so that the answers after a wake wait for the new list, also in a driver that was
suspended.

A driver without a supervisor reports its connection itself. Its hub stays loaded until it reports a connection other
than `Connected`. A driver that keeps its connection while no Remote is awake keeps its entities current, and its
answers after a wake come at once. A driver that closes the connection reports `Disconnected` when
[`Wanted::released`](devices.md#when-to-connect) fires; if it was suspended with the Remote, the first answer after the
wake can still be an old one, and the changes follow as events.

End every task that a connect function started when the function ends. A task that outlives its connection and gives
a full list later would make the hub count as loaded with old entities.

## Limits and numbers

| Limit | Value |
| --- | --- |
| The wait of an answer for its hubs | 5 s, `IntegrationBuilder::refresh_wait` |
| Answers of one Remote that wait | 8 |
| Refreshes of one hub | one at a time, one more waiting per kind of request |
| Entities in a list | no limit: the list is one step, and the step grows with the list |

A list of 2000 switches with three connected Remotes, measured with the Remote simulator on an ARM laptop
of 2021 (the test `a_list_of_two_thousand_entities_is_one_step_for_every_remote` of `tests/hubs.rs` prints the
numbers; a Remote is slower):

| | Debug build | Release build |
| --- | --- | --- |
| `replace_all` of 2000 new entities | 28 ms | 6.5 ms |
| until two Remotes have read their 6000 events | 120 ms | 28 to 44 ms |
| `replace_all` of the same list again, which sends nothing | 8 to 11 ms | 2 to 12 ms |
| `get_entity_states` with 2000 states | 14 ms | 2.5 ms |

The first load of a hub sends one `entity_available` per entity to each Remote that knows the event. That happens
once per start of the driver. After it, a list sends only what changed.

While a Remote reads a large list, later changes for it queue behind the list. A Remote that has not read the list
after 256 further steps with messages for it is disconnected, as any Remote that does not read.

## Testing

A hub is tested with the test client of [Testing a driver](testing.md#the-test-client), without a Remote and without
the hub. A connected test client makes the hub wanted; `enter_standby` and `exit_standby` release and wake it. From
[`tests/hubs.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/hubs.rs):

```rust
let mut remote = TestRemote::connect(driver.addr).await.unwrap();
// The request arrives before the hub is read, and is answered after.
let response = remote.request("get_available_entities", None).await.unwrap();
assert_eq!(ids(&response), ["lamp.hall", "lamp.kitchen"]);
```

A short `refresh_wait` keeps a test of the limit fast. The test client answers the requests of the driver only while
the test waits for a message, so send one more request before a test relies on what the Remote told about itself.
