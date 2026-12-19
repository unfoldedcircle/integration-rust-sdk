## ADDED Requirements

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
