## ADDED Requirements

### Requirement: A part replaces the entities of its ids
A driver SHALL be able to give a list of a hub with a set of entity ids. The driver SHALL then
also remove the entities of the hub with one of the ids that are not in the list, as if each was
removed by itself. The other entities of the hub, entities of other devices and entities without
a device SHALL stay. An entity of the list whose id is not in the set SHALL be taken as from a
list that replaces nothing, and SHALL be logged as a warning.

#### Scenario: An entity of the part is gone
- **WHEN** the driver gives a part with the ids `a` and `b` and only the entity `a`, while the hub has `a`, `b` and `c`
- **THEN** a Remote that lists `webview` receives `entity_removed` for `b`, and `c` is still listed

#### Scenario: An entity outside the ids
- **WHEN** the driver gives a part with the id `a` and the entities `a` and `d`
- **THEN** `d` is added, nothing is removed, and a warning names `d`
