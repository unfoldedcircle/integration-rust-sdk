# device-lifecycle Specification

## Purpose

Lets a driver describe the devices behind its entities, so that the library derives from a
device's connection what Remotes see of its entities and of the driver, and tells the driver when
a device is needed.

## Requirements

### Requirement: Entities can belong to a device
A driver SHALL be able to add a device with an id that is unique among its devices, add
entities to it at any time, and remove it. Removing a device SHALL remove all its entities.
Adding a device whose id is in use SHALL fail with an error that names the id. A handle of a
removed device SHALL add no entities, SHALL change no connection and SHALL remove nothing, also
when a device with the same id was added since or is added while the call is on its way.

#### Scenario: Removing a device
- **WHEN** the driver removes a device with two entities
- **THEN** neither entity is listed as available anymore

#### Scenario: A device id that is in use
- **WHEN** the driver adds a second device with the id `bridge-1`
- **THEN** adding fails with an error that names `bridge-1`

#### Scenario: The handle of a removed device
- **WHEN** the driver removes the device `bridge-1`, adds a device `bridge-1` again and adds an entity with the handle of the removed device
- **THEN** adding fails with an error that names `bridge-1` as an unknown device

#### Scenario: Removing through the handle of a removed device
- **WHEN** the driver removes the device `bridge-1`, adds it again and removes it with the old handle
- **THEN** the new device and its entities stay

### Requirement: Entities of a device that cannot be used are unavailable
While the connection of a device is unreachable, or connecting after it was unreachable, the
driver SHALL report the state `UNAVAILABLE` for each of its entities, in `entity_change` events
and in `entity_states`. It SHALL keep the attributes the driver reports meanwhile. Connecting
after the device was connected or disconnected SHALL keep the states of its entities.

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

### Requirement: Entities show their state again when the device is back
When the connection of a device changes from a connection that makes its entities unavailable
to connected or disconnected, the driver SHALL send `entity_change` for each of its entities with
the kept state, or `UNKNOWN` if the entity has none. A device that is disconnected SHALL NOT make
its entities unavailable.

#### Scenario: The device reconnects
- **WHEN** an entity was `ON`, its device became unreachable, the driver reported `OFF` meanwhile and then sets the device to connected
- **THEN** a subscribed Remote receives `entity_change` with state `OFF`

#### Scenario: A device disconnected on purpose
- **WHEN** the driver sets a connected device to disconnected
- **THEN** no `entity_change` is sent for its entities

### Requirement: A device knows whether it is wanted
For each device the driver SHALL provide a signal that is true exactly while at least one
Remote is authenticated, not in standby, has not sent `disconnect` since its last `connect`, and
is subscribed to at least one entity of the device. The driver code SHALL be able to read the
signal and to wait for it to change.

#### Scenario: A Remote subscribes
- **WHEN** a Remote subscribes to an entity of a device
- **THEN** the signal of that device becomes true and the signal of other devices stays false

#### Scenario: The Remote goes to standby
- **WHEN** the only Remote that uses a device sends `enter_standby`
- **THEN** the signal of the device becomes false, and true again on `exit_standby`

#### Scenario: The Remote disconnects
- **WHEN** the only Remote that uses a device closes its connection or sends `disconnect`
- **THEN** the signal of the device becomes false

### Requirement: Commands of a device run in order
The driver SHALL call the command handlers of the entities of one device for one command at
a time, in the order the commands arrived, and SHALL keep at most 32 commands waiting per
device. Commands of different devices, and of entities without a device, SHALL be handled
concurrently.

#### Scenario: Commands for two entities of one device
- **WHEN** a Remote sends a command for one entity of a device and then a command for another entity of the same device
- **THEN** the handler of the first command finishes before the handler of the second is called

#### Scenario: Two devices
- **WHEN** a handler of one device is still running and a command for an entity of another device arrives
- **THEN** the second command is handled without waiting for the first

### Requirement: A device knows when a Remote starts to use it
For each device the driver SHALL provide a signal that fires each time a Remote starts to
use the device: when a Remote that did not use the device becomes authenticated, awake,
connected and subscribed to one of its entities, and when a Remote that uses it sends
a `connect` other than the first of its session. The signal SHALL fire also while another Remote uses the device already, and SHALL
NOT be lost when the device stops being used and is used again before the driver code looked.

#### Scenario: A Remote wakes up
- **WHEN** the only Remote that uses a device sends `enter_standby` and then `exit_standby`
- **THEN** the signal fires once

#### Scenario: A second Remote
- **WHEN** a Remote uses a device and a second Remote subscribes to one of its entities
- **THEN** the signal fires, and whether the device is wanted does not change

#### Scenario: A further entity
- **WHEN** a Remote that uses a device subscribes to another entity of it
- **THEN** the signal does not fire

#### Scenario: A Remote asks to connect
- **WHEN** a Remote that uses a device sends `connect` again
- **THEN** the signal fires, and whether the device is wanted does not change

#### Scenario: The start of a session
- **WHEN** a Remote subscribes to an entity of a device and then sends its first `connect`
- **THEN** the signal fires once

### Requirement: A device connection does not change the device state of the driver
Setting the connection of a device, and removing a device, SHALL NOT change the device state
of the driver and SHALL NOT send a `device_state` event.

#### Scenario: The only device is unreachable
- **WHEN** the driver sets its only device to unreachable
- **THEN** the entities of the device become unavailable, no `device_state` event is sent, and the device state stays `CONNECTED`

#### Scenario: A state the driver set
- **WHEN** the driver set its device state to `ERROR` and then sets a device to connected
- **THEN** the device state stays `ERROR`

### Requirement: A command handler can add entities to its own device
A command handler of an entity of a device SHALL be able to add any number of entities to
that device while it runs, without waiting for its own command to finish.

#### Scenario: A rescan command
- **WHEN** the handler of a command adds 20 entities to its own device
- **THEN** all 20 are added and the command is answered before its deadline

### Requirement: Whether a device is wanted and its wakes change together
The driver SHALL change whether a device is wanted and the signal that a Remote started to
use it in one step, so that code that sees the device wanted also sees the wake that came with
it.

#### Scenario: The first Remote
- **WHEN** the first Remote subscribes to an entity of a device
- **THEN** one change makes the device wanted and fires the signal

### Requirement: A command waits while its device connects
When a command arrives for an entity of a device that has reported a connection state before, is
not connected, and is connecting while a Remote uses it or was woken by this command, the library
SHALL call the handler once the device reports a state other than connecting, or when the wait
limit has run out, at most until the command's deadline. Later commands of the device SHALL keep
their order behind the waiting one.

#### Scenario: A command in standby for a device that connects
- **WHEN** a Remote in standby sends a command for a device, and the driver connects it within the limit
- **THEN** the handler is called after the device reported that it is connected

#### Scenario: The device does not connect
- **WHEN** a Remote in standby sends a command for a device that stays connecting
- **THEN** the handler is called when the limit has run out

#### Scenario: An unreachable device
- **WHEN** a command arrives for a used device that reported that it is unreachable
- **THEN** the handler is called at once

#### Scenario: Two commands in standby
- **WHEN** a Remote in standby sends two commands for a device that connects within the limit
- **THEN** the handler gets them in the order they were sent

### Requirement: The wait for a connection can be set
The wait limit SHALL be 1.5 seconds by default and configurable by the driver; a limit of zero SHALL
turn the wait off. When a request ends the standby of a Remote, the driver SHALL learn of the wake
before the handler of the request is called.

#### Scenario: No wait
- **WHEN** the limit is zero and a Remote in standby sends a command for a device
- **THEN** the handler is called at once

### Requirement: The wait for a connection can be set per device
The driver SHALL be able to set the wait limit of one device, overriding the limit of the driver
for the commands of that device's entities; zero SHALL turn the wait off for the device, and
clearing it SHALL return the device to the driver's limit. A change SHALL apply to commands that
arrive after it; a command that waits SHALL keep its limit. Setting it for a removed device SHALL
change nothing.

#### Scenario: A device with a longer wait
- **WHEN** a device has a longer wait than the driver's, a Remote in standby sends a command for it, and the device connects after the driver's limit but within its own
- **THEN** the handler is called after the device reported that it is connected, and a command for another device still waits only for the driver's limit

#### Scenario: A device without a wait
- **WHEN** a device has a wait of zero and the driver's limit is not zero
- **THEN** a command in standby for the device is handled at once

#### Scenario: Back to the driver's limit
- **WHEN** the wait of a device is cleared after it was set
- **THEN** its commands wait for the driver's limit again

#### Scenario: A change while a command waits
- **WHEN** the wait of a device is changed while a command of the device waits
- **THEN** that command keeps the limit it had when it arrived
