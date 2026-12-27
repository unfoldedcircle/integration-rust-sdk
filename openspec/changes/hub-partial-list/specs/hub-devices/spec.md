## ADDED Requirements

### Requirement: A part of the list loads a hub for its entities
A driver SHALL be able to give a list of a hub as the current state of a set of entity ids. The
hub SHALL then count as loaded, as after its full list, until its connection ends. A part given
for a connection that was released SHALL NOT make the hub loaded. After a part, the driver SHALL
answer the waiting `get_entity_states` with the states it has.

#### Scenario: The entities a Remote uses
- **WHEN** a Remote that subscribed to `light.kitchen` sends `get_entity_states` after a wake, and the driver gives a part with the id `light.kitchen` and its state
- **THEN** the response is sent after the part, with that state

#### Scenario: No entity is used
- **WHEN** the driver gives a part without ids
- **THEN** the hub is loaded, and `get_entity_states` is answered at once

#### Scenario: The connection ends
- **WHEN** a hub was loaded with a part and the driver reports the hub as connecting
- **THEN** the hub is not loaded

### Requirement: The available entities that waited for a part wait for a refresh
When a part loads a hub with a refresh function, and `get_available_entities` waits for that
hub, the driver SHALL call the refresh function for the available entities and send the response
when it returns, within the refresh wait counted from the request. After a full list, the waiting
requests SHALL be answered without a refresh.

#### Scenario: The full list comes from the refresh
- **WHEN** a Remote sends `get_available_entities` while the hub connects, the driver gives a part, and the refresh function gives the full list
- **THEN** the response is sent after the refresh, with every entity of the full list

#### Scenario: A full list
- **WHEN** a Remote sends `get_available_entities` while the hub connects, and the driver gives the full list
- **THEN** the response is sent without a call of the refresh function

### Requirement: A part is not the available entities until the full list was given once
As long as the driver gave parts of a hub and never its full list since it started, it SHALL
answer `get_available_entities` with code 503, also when it has entities. The error code SHALL be
`ENTITIES_LOADING` while the hub is wanted and not reported as unreachable or as refusing the
credentials, and otherwise as for a hub that was never loaded. After the first full list, a part
SHALL not change the answer.

#### Scenario: The refresh fails
- **WHEN** the driver gave only a part of the hub since its start, and the refresh for `get_available_entities` returns an error
- **THEN** the response has code 503 and the error code `ENTITIES_LOADING`

#### Scenario: A later connection
- **WHEN** the driver gave the full list once, and a later connection gives a part only
- **THEN** `get_available_entities` lists every entity the driver has

### Requirement: A request for an entity outside a part is not answered as not found
As long as the driver gave parts of a hub and never its full list since it started, it SHALL
answer `entity_command`, `browse_media` and `search_media` for an entity id it does not have with
code 503 and the error code of `get_available_entities`, instead of 404.

#### Scenario: A button of an entity that was not read
- **WHEN** the driver gave only a part of the hub since its start, and a Remote sends a command for an id that is not in it
- **THEN** the response has code 503 and the error code `ENTITIES_LOADING`

#### Scenario: After the full list
- **WHEN** the driver gave the full list once, a later connection gives a part only, and a Remote sends a command for an id the driver does not have
- **THEN** the response has code 404

### Requirement: The entity states after a part are those the driver has
After a part of a hub, the driver SHALL answer `get_entity_states` with the states it has, also
when the full list of the hub was never given and also when it has no entity.

#### Scenario: An empty part after the start
- **WHEN** the driver gave an empty part as the only list of the hub since its start, and a Remote sends `get_entity_states`
- **THEN** the response is `entity_states` with an empty list
