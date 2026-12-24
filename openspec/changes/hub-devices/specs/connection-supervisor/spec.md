## MODIFIED Requirements

### Requirement: Refused credentials end the attempts
When the connect function reports that the device refused the credentials, the supervisor
SHALL report the device as refusing the credentials, which makes its entities unavailable as an
unreachable device does, and SHALL make no further attempt until a Remote starts to use the
device or the driver asks for an attempt.

#### Scenario: A wrong password
- **WHEN** the connect function reports refused credentials
- **THEN** it is not called again while nothing else happens

#### Scenario: The driver has new credentials
- **WHEN** the attempts ended for refused credentials and the driver asks for an attempt
- **THEN** the connect function is called

#### Scenario: What a Remote sees
- **WHEN** the connect function reports refused credentials
- **THEN** the entities of the device are unavailable, and a command that its handler answers with the service-unavailable error gets the error code `DEVICE_UNAUTHORIZED`

## ADDED Requirements

### Requirement: An ended function has stopped before the supervisor reports
When a supervisor ends a connect function, it SHALL wait until the function has stopped
before it reports the connection of the device and before it calls the function again. What the
ended function sent to the library SHALL take effect before that report.

#### Scenario: A list of a function that is ended
- **WHEN** the connect function of a hub is ended while it gives a full list
- **THEN** the list is taken before the supervisor reports the device as disconnected, or not at all, and the hub is not loaded

#### Scenario: A function that does not return after its release
- **WHEN** a function is told to close its connection, does not return within the grace time and is ended
- **THEN** the next call of the function begins after the ended one has stopped
