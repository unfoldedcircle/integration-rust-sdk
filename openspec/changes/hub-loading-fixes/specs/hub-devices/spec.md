## MODIFIED Requirements

### Requirement: A hub is loaded from a full list until its connection ends
A hub SHALL count as loaded from the moment the driver gives its full list of entities. It SHALL
stop to count as loaded when the driver reports a connection other than connected, and when a hub
with a supervisor stops being wanted, also while it connects. A full list given for a connection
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

#### Scenario: A list given before the connection was up
- **WHEN** the connect function of a hub with a supervisor gives the full list before it reports the connection up, and the only Remote sends `enter_standby` and `exit_standby` meanwhile
- **THEN** the hub is not loaded, and `get_entity_states` waits for the next load

### Requirement: An answer about entities waits for a hub that is loading
When a Remote sends `get_available_entities` or `get_entity_states` while it uses a hub that is
not loaded, the driver SHALL send the response when every such hub is loaded, with the entities
and states it has then. A hub that the driver reported as unreachable or as refusing the
credentials SHALL NOT be waited for, also not while the driver tries to connect again, until it
reports the hub connected or disconnected.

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

#### Scenario: A hub that is off
- **WHEN** the driver reported the hub as unreachable, a Remote wakes up, the supervisor tries again, and the Remote sends `get_entity_states` during that attempt
- **THEN** the response is sent at once, with the entities of the hub unavailable
