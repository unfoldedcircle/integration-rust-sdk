## ADDED Requirements

### Requirement: A voice command waits for the end of a released connection
When the device of a voice assistant entity has a supervisor and its connection was released
because no Remote used the device, and the driver has not reported the device since, the driver
SHALL call the voice handler of a `voice_start` only after the next report of that device. The
answer to `voice_start` SHALL NOT wait, and the audio of the session SHALL be kept for the
handler meanwhile.

#### Scenario: The voice button wakes the Remote
- **WHEN** a Remote sends `enter_standby`, `exit_standby` and `voice_start` together, while the
  connect function of the released connection still closes it
- **THEN** the Remote receives `result` with code 200 at once, and the handler is called after
  the connect function has ended

#### Scenario: A device that is connected
- **WHEN** a Remote sends `voice_start` for an entity whose device is connected and not released
- **THEN** the handler is called at once
