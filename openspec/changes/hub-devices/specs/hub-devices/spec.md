# Spec Delta

## Purpose

Lets a driver offer the entities of a hub, which are known only after the driver has connected to
it, so that a Remote gets current answers about them without the driver handling its requests.

## ADDED Requirements

### Requirement: A hub is wanted while an awake Remote is connected
A driver SHALL be able to add a device that is a hub. A Remote SHALL use a hub while it is
authenticated, not in standby and has not sent `disconnect` since its last `connect`, whether or
not the hub has entities and whether or not the Remote subscribed to one. A hub SHALL be wanted
while at least one Remote uses it. In everything else a hub SHALL behave as a device.

#### Scenario: A hub without entities
- **WHEN** a Remote authenticates at a driver whose hub has no entities
- **THEN** the hub is wanted

#### Scenario: A hub added while a Remote is connected
- **WHEN** the driver adds a hub while an awake Remote is connected
- **THEN** the hub is wanted at once

#### Scenario: The Remote goes to standby
- **WHEN** the only connected Remote sends `enter_standby`
- **THEN** the hub is not wanted, and wanted again on `exit_standby`

#### Scenario: The Remote asks to disconnect
- **WHEN** the only connected Remote sends `disconnect`
- **THEN** the hub is not wanted, and wanted again on `connect`

### Requirement: A hub is woken by each Remote that starts to use it
The signal that a Remote started to use a device SHALL fire for a hub when a Remote
authenticates, when it ends a standby, and when it sends a `connect` other than the first of its
session.

#### Scenario: A Remote connects
- **WHEN** a Remote authenticates and then sends its first `connect`
- **THEN** the signal of the hub fires once

#### Scenario: A second Remote
- **WHEN** a Remote uses the hub and a second Remote authenticates
- **THEN** the signal fires, and whether the hub is wanted does not change

### Requirement: A hub is loaded from a full list until its connection ends
A hub SHALL count as loaded from the moment the driver gives its full list of entities. It SHALL
stop to count as loaded when the driver reports a connection other than connected, and when a hub
with a supervisor stops being wanted while it is connected. A full list given for a connection
that was released SHALL NOT make the hub loaded.

#### Scenario: A standby of a hub with a supervisor
- **WHEN** a loaded hub with a supervisor stops being wanted because its only Remote sends `enter_standby`
- **THEN** the hub is not loaded, also when the Remote sends `exit_standby` before the supervisor looked

#### Scenario: A hub that keeps its connection
- **WHEN** a loaded hub without a supervisor reports no other connection while its only Remote is in standby
- **THEN** the hub is loaded when the Remote wakes up

#### Scenario: A list of the released connection
- **WHEN** a hub with a supervisor stopped being wanted while connected, and a full list arrives before the driver reported its connection again
- **THEN** the entities of the list are taken, and the hub is not loaded

### Requirement: An answer about entities waits for a hub that is loading
When a Remote sends `get_available_entities` or `get_entity_states` while it uses a hub that is
not loaded, the driver SHALL send the response when every such hub is loaded, with the entities
and states it has then. A hub that the driver reported as unreachable or as refusing the
credentials is not waited for.

#### Scenario: The entity states after a wake
- **WHEN** a Remote ends a standby and sends `get_entity_states`, and the driver then connects to the hub, reads it and gives the full list with a changed state
- **THEN** the Remote receives one `entity_states` response, after the list, with the changed state

#### Scenario: The available entities before the first load
- **WHEN** a Remote sends `get_available_entities` before the hub was loaded, and the driver gives the full list one second later
- **THEN** the response lists the entities of the hub

#### Scenario: A hub that is loaded
- **WHEN** a Remote sends `get_entity_states` while every hub is loaded
- **THEN** the response is sent at once

#### Scenario: Two hubs
- **WHEN** a Remote sends `get_entity_states` while one of two hubs is loaded and the other is loading
- **THEN** the response is sent when the second hub is loaded

### Requirement: The wait for a hub has a limit
The wait SHALL end after the refresh wait, 5 seconds by default and configurable by the driver;
zero SHALL turn the wait off. The driver SHALL then answer with the entities and states it has.
What the hub brings later SHALL reach the Remote as events.

#### Scenario: A slow hub
- **WHEN** a Remote sends `get_entity_states` after a wake and the hub is not loaded within the refresh wait
- **THEN** the response is sent when the wait is over, with the states of before the standby, and a state the later list changes is sent as `entity_change`

#### Scenario: No wait
- **WHEN** the refresh wait is zero and a Remote sends `get_available_entities` while a hub is loading
- **THEN** the response is sent at once

### Requirement: A wait ends when its hub cannot load
The wait for a hub SHALL end when the driver reports the hub as unreachable or as refusing the
credentials, when the hub stops being wanted, and when it is removed. A hub that is reported so
when the request arrives SHALL NOT be waited for.

#### Scenario: The hub cannot be reached
- **WHEN** a Remote sends `get_entity_states` while a hub connects, and the driver then reports the hub as unreachable
- **THEN** the response is sent at once, with the entities of the hub as `UNAVAILABLE`

#### Scenario: The Remote leaves
- **WHEN** a Remote closes its connection while its answer waits
- **THEN** nothing is sent, and the driver goes on

### Requirement: A driver without entities whose hub never loaded answers with an error
When the driver has a hub that was never loaded and has no entity at all, it SHALL answer
`get_available_entities` and `get_entity_states` with a `result` response with code 503 and an
error code that names the reason, after the wait if there was one. A hub that was loaded with an
empty list SHALL count as loaded. With at least one entity the driver SHALL answer with code 200.

#### Scenario: The hub never loads
- **WHEN** a Remote sends `get_available_entities` to a driver whose only hub is not loaded within the refresh wait, and the driver has no entities
- **THEN** the response is a `result` with code 503

#### Scenario: An unreachable hub that never loaded
- **WHEN** a Remote sends `get_entity_states` to a driver without entities whose only hub is reported as unreachable
- **THEN** the response is a `result` with code 503, at once

#### Scenario: A hub without devices
- **WHEN** the driver gave an empty full list and a Remote sends `get_available_entities`
- **THEN** the response is `available_entities` with an empty list

#### Scenario: Two hubs of which one never loaded
- **WHEN** one hub is loaded with entities, the other never loads, and a Remote sends `get_available_entities`
- **THEN** the response is sent after the refresh wait with code 200 and the entities of the loaded hub

### Requirement: Only the answer waits
While an answer waits for a hub, the driver SHALL handle every other message of that Remote
and of other Remotes without delay. At most 8 answers of one Remote SHALL wait; a further
request of that Remote SHALL be answered at once.

#### Scenario: A command while the entity states wait
- **WHEN** the entity states of a Remote wait for a hub and the Remote sends a command for an entity
- **THEN** the command is handled, and its response can arrive before the entity states

#### Scenario: Two requests of one Remote
- **WHEN** a Remote sends `get_entity_states` twice while a hub is loading
- **THEN** both are answered when the hub is loaded

### Requirement: A driver can refresh a loaded hub before an answer
A driver SHALL be able to set a refresh function for a hub. Before the driver answers
`get_available_entities` or `get_entity_states` of a Remote that uses a loaded hub with such a
function, it SHALL call the function with the kind of the request and wait for its result within
the refresh wait. An error and the limit SHALL NOT be errors for the Remote. The function SHALL
NOT be called for a hub that is not loaded.

#### Scenario: A hub that does not push new devices
- **WHEN** a Remote sends `get_available_entities`, and the refresh function reads the hub and gives a full list with a new entity
- **THEN** the response lists the new entity

#### Scenario: A refresh that fails
- **WHEN** the refresh function returns an error
- **THEN** the response is sent with the entities the driver has, with code 200

#### Scenario: A refresh that takes long
- **WHEN** the refresh function has not returned within the refresh wait
- **THEN** the response is sent, the function goes on, and what it changes is sent as events

### Requirement: One refresh of a hub runs at a time
The driver SHALL call the refresh function of a hub for one request at a time. A request of
the same kind that arrives while a refresh runs SHALL wait for that refresh, with its own limit.
A refresh that runs SHALL be ended when its hub stops to count as loaded or is removed.

#### Scenario: Two Remotes ask at once
- **WHEN** two Remotes send `get_available_entities` while no refresh runs
- **THEN** the refresh function is called once, and both are answered when it returns

#### Scenario: The connection ends during a refresh
- **WHEN** the driver reports the hub as unreachable while a refresh runs
- **THEN** the refresh is ended and the waiting answers are sent
