## MODIFIED Requirements

### Requirement: The device is connected while it is wanted
A supervisor SHALL call the connect function of the driver when the device becomes wanted.
When the device stops being wanted, also when it is wanted again before the supervisor looked,
it SHALL tell a function whose connection is up to close it, and SHALL end the function if it
has not returned within the grace time. A function whose connection is not up yet SHALL be
ended at once. It SHALL do the same and stop when the device is removed or the driver stops.

#### Scenario: A Remote subscribes
- **WHEN** a Remote subscribes to an entity of a supervised device
- **THEN** the connect function is called

#### Scenario: The Remote goes to standby
- **WHEN** the only Remote that uses the connected device sends `enter_standby`
- **THEN** the connect function is told to close the connection, and after it returned the device is disconnected and its entities keep their state

#### Scenario: A standby the supervisor did not see
- **WHEN** the only Remote that uses the connected device sends `enter_standby` and `exit_standby`, and both arrive before the supervisor runs
- **THEN** the connect function is told to close the connection, and the next connection is made

#### Scenario: A function that does not return
- **WHEN** the function is told to close the connection and does not return within the grace time
- **THEN** it is ended

#### Scenario: A connect that hangs
- **WHEN** the connect function has not reported the connection up and the only Remote goes to standby
- **THEN** it is ended at once, and a wake right after starts a new attempt

## ADDED Requirements

### Requirement: A wake shortens the grace of a released function
Once the device is wanted again, a connect function that was told to close its connection SHALL
have at most 250 milliseconds of its grace time left.

#### Scenario: A close that hangs at a wake
- **WHEN** the function is told to close the connection, does not return, and the Remote wakes up
- **THEN** it is ended 250 milliseconds after the wake at the latest, and the next connection is made
