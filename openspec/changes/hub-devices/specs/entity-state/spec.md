## MODIFIED Requirements

### Requirement: Remotes retrieve the entity states
The driver SHALL answer `get_entity_states` with an `entity_states` response that contains,
for every existing entity the Remote subscribed to, its id, type and all kept attributes. A
driver with a hub SHALL answer as its hubs require: after a hub was loaded, or with an error
while it has no entities.

#### Scenario: States of subscribed entities
- **WHEN** a Remote that subscribed to one of two entities sends `get_entity_states`
- **THEN** the response contains that entity with all its attributes and not the other

## ADDED Requirements

### Requirement: No changes are sent while the entity states wait
While the answer to `get_entity_states` of a Remote waits for a hub, the driver SHALL send that
Remote no `entity_change` event, also not for a new subscription: the response SHALL contain every
change made until it is sent. A change made after the response SHALL be sent as an event. Other
Remotes SHALL receive their events without delay.

#### Scenario: A change during the wait
- **WHEN** the entity states of a Remote wait, and a subscribed entity changes to `ON`
- **THEN** the Remote receives no `entity_change`, and the response has `ON`

#### Scenario: A change after the limit
- **WHEN** the response was sent at the limit and a subscribed entity then changes
- **THEN** the Remote receives `entity_change`

#### Scenario: Another Remote
- **WHEN** the entity states of one Remote wait and an entity changes that a second Remote subscribed to
- **THEN** the second Remote receives `entity_change` at once

#### Scenario: Standby during the wait
- **WHEN** a Remote sends `enter_standby` while its entity states wait, and an entity changes before the response
- **THEN** the response has the change, and the Remote receives no event for it when it wakes up
