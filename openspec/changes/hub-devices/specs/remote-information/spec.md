# Spec Delta

## Purpose

Tells a driver which Remotes are connected and what they use, for a device that has to be told
which entities to report, and for texts in the language of the user.

## ADDED Requirements

### Requirement: A driver can read the connected Remotes
The driver code SHALL be able to read the list of the Remotes that are authenticated, and to
wait for it to change. For each Remote the list SHALL give an id that stays the same and belongs
to no other Remote for as long as its connection lasts, the host name and the language the Remote
reported, if it did, and whether it is awake.

#### Scenario: A Remote connects
- **WHEN** a Remote authenticates and answers `get_version` with the host name `remote-1` and `get_localization_cfg` with the language `de_CH`
- **THEN** the list has one Remote with that host name and language, which is awake

#### Scenario: Standby
- **WHEN** that Remote sends `enter_standby`
- **THEN** the list changes, and the Remote is not awake

#### Scenario: The Remote disconnects
- **WHEN** that Remote closes its connection
- **THEN** the list changes and is empty

#### Scenario: A Remote that does not answer
- **WHEN** a Remote authenticates and never answers `get_version`
- **THEN** the list has the Remote without a host name

### Requirement: The list tells what each Remote subscribed to
For each Remote the list SHALL give its subscriptions as the Remote made them: the subscribed
entity ids, also of entities that do not exist, or all entities except the ids it unsubscribed
from. The list SHALL change when a subscription changes.

#### Scenario: Ids of entities that do not exist yet
- **WHEN** a Remote subscribes to the id `light.kitchen` before the driver has such an entity
- **THEN** the subscriptions of the Remote contain `light.kitchen`

#### Scenario: All entities
- **WHEN** a Remote subscribes without entity ids and then unsubscribes from `light.hall`
- **THEN** its subscriptions contain every id but `light.hall`
