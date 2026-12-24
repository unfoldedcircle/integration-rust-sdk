## MODIFIED Requirements

### Requirement: Remotes retrieve the available entities
The driver SHALL answer `get_available_entities` with an `available_entities` response that
lists the definition of every entity. If the request has an entity type filter, the response
SHALL repeat the filter and list only entities of that type. A driver with a hub SHALL answer
as its hubs require: after a hub was loaded, or with an error while it has no entities.

#### Scenario: Without a filter
- **WHEN** a Remote sends `get_available_entities` to a driver with a switch and a button
- **THEN** the response lists both with their id, type, name and features

#### Scenario: With a type filter
- **WHEN** a Remote sends `get_available_entities` with the filter `entity_type: button`
- **THEN** the response lists only the button and contains the filter

### Requirement: Remotes are told about added and changed entities
When an entity is added, or its definition is replaced with a different one, while Remotes are
connected, the driver SHALL send an `entity_available` event with the complete definition to
every authenticated Remote that lists the `webview` entity type and supports the type of the
entity. Replacing a definition SHALL keep the entity's attributes and subscriptions. Replacing a
definition with the one the entity has SHALL send nothing.

#### Scenario: An entity appears at runtime
- **WHEN** the driver adds an entity while a Remote that lists `webview` is connected
- **THEN** that Remote receives `entity_available` with the entity's definition

#### Scenario: An older Remote
- **WHEN** the driver adds an entity while a Remote that does not list `webview` is connected
- **THEN** that Remote receives no event and gets the entity with its next `get_available_entities`

#### Scenario: The same definition again
- **WHEN** the driver replaces the definition of an entity with the definition it has
- **THEN** no event is sent

## ADDED Requirements

### Requirement: A driver gives the entities of a hub as a list
A driver SHALL be able to give a hub a list of entities in one call. For each entity of the
list, the driver SHALL add it if the hub has no entity with its id, and else compare it with the
one the hub has: a different definition replaces the definition, and attributes of the list that
differ from the kept ones are taken as an update. An entity that is the same SHALL send nothing.
Entities of the hub that are not in the list SHALL stay.

#### Scenario: A new entity
- **WHEN** the driver gives a list with an entity the hub does not have, while a Remote that lists `webview` is subscribed to its id
- **THEN** the Remote receives `entity_available` and `entity_change` with its attributes

#### Scenario: The same list again
- **WHEN** the driver gives a list of 2000 entities a second time, unchanged
- **THEN** no event is sent

#### Scenario: One state changed
- **WHEN** the driver gives the list again with another state for one entity
- **THEN** a subscribed Remote receives one `entity_change` with that state, and nothing else

#### Scenario: A changed name
- **WHEN** the driver gives the list again with another name for one entity
- **THEN** a Remote that lists `webview` receives one `entity_available`, and the attributes of the entity stay

### Requirement: A full list replaces the entities of its hub
A driver SHALL be able to give a list as the full list of a hub. The driver SHALL then also
remove the entities of the hub that are not in the list, as if each was removed by itself.
Entities of other devices and entities without a device SHALL stay.

#### Scenario: An entity is gone
- **WHEN** the driver gives a full list without an entity the hub has
- **THEN** a Remote that lists `webview` receives `entity_removed` for it, and a later command for it is answered with code 404

#### Scenario: Entities of another device
- **WHEN** the driver gives a hub an empty full list
- **THEN** the entities of another device and the entities without a device are still listed

### Requirement: A list counts once toward what waits for a Remote
The driver SHALL take a list in one step: a Remote SHALL see either none or all of its
changes, in the order of the list, removed entities first. All messages the list sends to one
Remote SHALL count once toward the bound of what waits to be sent to that Remote.

#### Scenario: Two thousand new entities
- **WHEN** the driver gives a list of 2000 new entities while three Remotes that read their messages are connected, one of them subscribed to all entities
- **THEN** each Remote receives 2000 `entity_available` events, the subscribed one also 2000 `entity_change` events, and all three stay connected

#### Scenario: A Remote in standby
- **WHEN** the driver gives a list with new entities while a Remote is in standby
- **THEN** that Remote receives the events when it ends the standby

### Requirement: A list that cannot be taken changes nothing
Putting an entity into a list SHALL fail, and leave the list as it was, when the entity has an
empty id, a definition its kind cannot use, or an id that is in the list already. Giving the list
SHALL fail with an error that names the id, and SHALL change nothing, when an id of the list
belongs to an entity of another device or to an entity without a device. Giving a list for a hub
that was removed SHALL fail with an error that names the hub.

#### Scenario: An id of another device
- **WHEN** the driver gives a hub a list of two entities of which the second has the id of an entity of another device
- **THEN** giving the list fails with an error that names that id, and the first entity is not added

#### Scenario: The same id twice
- **WHEN** the driver puts two entities with the id `light.kitchen` into one list
- **THEN** the second put fails with an error that names `light.kitchen`, and the list has the first

### Requirement: An entity of a list keeps its handler
When a list has an entity that the hub has already, with the same entity type, the entity
SHALL keep the handler that executes its commands, its media browser and its voice handler. The
ones the list has for it SHALL NOT be used. A command that waits for the entity SHALL be
executed.

#### Scenario: A command during a list
- **WHEN** a command for an entity waits for its device to connect, and the driver gives a list that has the entity unchanged
- **THEN** the command is executed by the handler the entity had

### Requirement: A list returns a handle of the entity the hub has
Putting an entity into a list SHALL return a handle. Once the list is given, the handle SHALL
act on the entity of the hub with that id: for an entity the hub had already with the same entity
type, it is a handle of that entity, next to the handles returned before, which stay valid. An
entity of the hub with the same id and another entity type SHALL be replaced, as if it was removed
and added. A handle of a list that was not given yet SHALL change nothing.

#### Scenario: A handle of the first list
- **WHEN** the driver gives a list with the entity `light.kitchen`, gives the list again, and reports `ON` through the handle of the first list
- **THEN** a subscribed Remote receives `entity_change` with `ON`

#### Scenario: The handle of the second list
- **WHEN** the driver gives the list again and reports `OFF` through the handle the second list returned
- **THEN** a subscribed Remote receives `entity_change` with `OFF`

#### Scenario: An entity that was added by itself
- **WHEN** the driver added `light.kitchen` to the hub by itself, then gives a list with it, and reports through the first handle
- **THEN** the report is taken, and the entity kept its handler

#### Scenario: An entity that comes back
- **WHEN** a full list without `light.kitchen` removes it, a later list puts it again, and the driver reports `ON` through the handle of the first list
- **THEN** nothing is sent for that report, as for any removed entity, and the handle of the later list works

#### Scenario: Another entity type
- **WHEN** a list puts the id `kitchen` as a switch and a later list puts it as a light
- **THEN** a Remote that lists `webview` receives `entity_removed` and `entity_available` for `kitchen`, and the handle of the switch changes nothing
