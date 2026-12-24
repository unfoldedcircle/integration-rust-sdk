## ADDED Requirements

### Requirement: A command waits for a supervised device that is about to connect
When a command arrives for an entity of a device that has a supervisor, is wanted and reported
disconnected last, the library SHALL hold the command as for a device that connects. A device
whose last report was unreachable or refused credentials, and a device without a supervisor,
SHALL not hold it for this reason.

#### Scenario: The command that comes with the wake
- **WHEN** the supervisor reported the device disconnected for a standby, and the driver reads `exit_standby` and a command together
- **THEN** the handler is called after the device reported that it is connected

#### Scenario: A failed attempt
- **WHEN** a command arrives for a wanted device with a supervisor whose last attempt failed
- **THEN** the handler is called at once
