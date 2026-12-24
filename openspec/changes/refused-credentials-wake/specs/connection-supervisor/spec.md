## ADDED Requirements

### Requirement: A wake during a refused attempt is answered by it
When the connect function reports refused credentials, the supervisor SHALL take the wakes
that came while that attempt ran as answered by it, and SHALL make the next attempt only for a
wake after the rejection or a request of the driver. A request of the driver during the attempt
SHALL still make the next attempt at once.

#### Scenario: A Remote asks to connect during the attempt
- **WHEN** a Remote asks to connect while an attempt runs, and the attempt fails with refused credentials
- **THEN** the connect function is not called again while nothing else happens

#### Scenario: A Remote wakes up
- **WHEN** a Remote wakes up, its attempt runs, the Remote asks to connect, and the attempt fails with refused credentials
- **THEN** the connect function was called once

#### Scenario: A wake after the rejection
- **WHEN** the attempts ended for refused credentials and a Remote asks to connect
- **THEN** the connect function is called
