## MODIFIED Requirements

### Requirement: A device knows whether it is wanted
For each device the driver SHALL provide a signal that is true exactly while at least one
Remote is authenticated, not in standby, has not sent `disconnect` since its last `connect`, and
is subscribed to at least one entity of the device. A hub needs no subscription. The driver code
SHALL be able to read the signal and to wait for it to change.

#### Scenario: A Remote subscribes
- **WHEN** a Remote subscribes to an entity of a device
- **THEN** the signal of that device becomes true and the signal of other devices stays false

#### Scenario: The Remote goes to standby
- **WHEN** the only Remote that uses a device sends `enter_standby`
- **THEN** the signal of the device becomes false, and true again on `exit_standby`

#### Scenario: The Remote disconnects
- **WHEN** the only Remote that uses a device closes its connection or sends `disconnect`
- **THEN** the signal of the device becomes false

#### Scenario: A hub without a subscription
- **WHEN** a Remote authenticates at a driver with a hub and subscribes to nothing
- **THEN** the signal of the hub is true

### Requirement: Entities of a device that cannot be used are unavailable
While the connection of a device is unreachable or refused for its credentials, or connecting
after one of the two, the driver SHALL report the state `UNAVAILABLE` for each of its entities,
in `entity_change` events and in `entity_states`. It SHALL keep the attributes the driver reports
meanwhile. Connecting after the device was connected or disconnected SHALL keep the states of
its entities.

#### Scenario: A device becomes unreachable
- **WHEN** the driver sets a device to unreachable and a Remote subscribed to one of its entities
- **THEN** the Remote receives `entity_change` with state `UNAVAILABLE` for that entity

#### Scenario: Entity states of an unreachable device
- **WHEN** a Remote requests the entity states while a device is unreachable
- **THEN** its subscribed entities are reported with state `UNAVAILABLE`

#### Scenario: A device that connects at once
- **WHEN** a Remote subscribes to an entity with the state `OFF` of a disconnected device, and the driver sets the device to connecting and then to connected
- **THEN** the Remote receives `entity_change` with `OFF` once, and no `UNAVAILABLE`

#### Scenario: Connecting after a failed attempt
- **WHEN** a device was unreachable and the driver sets it to connecting
- **THEN** its entities stay `UNAVAILABLE` and no `entity_change` is sent

#### Scenario: A device that refused the credentials
- **WHEN** the driver reports that a device refused the credentials, and a Remote subscribed to one of its entities
- **THEN** the Remote receives `entity_change` with state `UNAVAILABLE` for that entity
