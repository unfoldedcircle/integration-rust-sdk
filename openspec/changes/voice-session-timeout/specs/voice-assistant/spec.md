## MODIFIED Requirements

### Requirement: A voice command starts a session
The driver SHALL answer `entity_command` with `cmd_id` `voice_start` for a voice assistant
entity with a `result` response with code 200 at once, and call the entity's voice handler with
a session that has the session id, the audio format, the profile, whether a speech response
is wanted, and the session timeout. Parameters that are missing SHALL have the defaults:
16000 Hz, one channel, 16-bit signed samples, and a session timeout of 30 seconds.

#### Scenario: Starting a voice command
- **WHEN** a Remote sends `voice_start` with session id 8 and a sample rate of 8000
- **THEN** it receives `result` with code 200 and the handler is called with session id 8 and 8000 Hz

#### Scenario: The handler knows the time limit
- **WHEN** a Remote sends `voice_start` with a `timeout` of 12
- **THEN** the session of the handler has a timeout of 12 seconds
