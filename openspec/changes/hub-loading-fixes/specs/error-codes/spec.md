## MODIFIED Requirements

### Requirement: The error for missing entities names the reason
When the driver answers `get_available_entities` or `get_entity_states` with code 503 because
a hub was never loaded, the error code SHALL name the reason, the first that applies:
`ENTITIES_LOADING` while such a hub is wanted and not reported as unreachable or as refusing the
credentials, `DEVICE_UNAUTHORIZED` if such a hub refused the credentials, `DEVICE_UNREACHABLE` if
such a hub is unreachable, else `SERVICE_UNAVAILABLE`. A hub reported so SHALL count so while the
driver tries to connect again.

#### Scenario: The hub is still loading
- **WHEN** the hub connects and is not loaded within the refresh wait
- **THEN** the response has code 503 and the error code `ENTITIES_LOADING`

#### Scenario: The hub cannot be reached
- **WHEN** the driver reported the hub as unreachable and it was never loaded
- **THEN** the response has code 503 and the error code `DEVICE_UNREACHABLE`

#### Scenario: The hub refused the credentials
- **WHEN** the connect function of the hub reported refused credentials and the hub was never loaded
- **THEN** the response has code 503 and the error code `DEVICE_UNAUTHORIZED`

#### Scenario: Nobody uses the hub
- **WHEN** the Remote sent `disconnect` and then sends `get_available_entities`, and the hub was never loaded
- **THEN** the response has code 503 and the error code `SERVICE_UNAVAILABLE`

#### Scenario: The driver tries again
- **WHEN** the driver reported the hub as unreachable, it was never loaded, and the driver reports that it connects again
- **THEN** a response during the attempt has code 503 and the error code `DEVICE_UNREACHABLE`
