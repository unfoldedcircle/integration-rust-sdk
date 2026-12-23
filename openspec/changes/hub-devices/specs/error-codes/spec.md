# Spec Delta

## Purpose

Defines the text code an error response carries next to its status code, so that a client can
tell the user the reason of an error in the user's language, while a client that does not know a
code still acts on the status code alone.

## ADDED Requirements

### Requirement: An error response has a text code of a fixed list
Every `result` response with an error status that the driver sends SHALL carry an error object
with a text code of this list, and each code SHALL be sent only with its status code:
`BAD_REQUEST` 400, `UNAUTHORIZED` 401, `NOT_FOUND` 404, `TIMEOUT` 408, `CONFLICT` 409,
`INTERNAL_ERROR` 500, `NOT_IMPLEMENTED` 501, and `SERVICE_UNAVAILABLE`, `DEVICE_UNREACHABLE`,
`DEVICE_UNAUTHORIZED` and `ENTITIES_LOADING` with 503. The status codes the driver sent before
SHALL NOT change.

#### Scenario: A client that knows only status codes
- **WHEN** a Remote that reads only the status code receives an error with the code `DEVICE_UNREACHABLE`
- **THEN** it sees the status code 503, as for `SERVICE_UNAVAILABLE`

#### Scenario: The codes the driver sent before
- **WHEN** a Remote sends an unknown request, a malformed message and a command for an unknown entity to a driver without a hub
- **THEN** it receives the codes `NOT_IMPLEMENTED` with 501, `BAD_REQUEST` with 400 and `NOT_FOUND` with 404

### Requirement: The error for missing entities names the reason
When the driver answers `get_available_entities` or `get_entity_states` with code 503 because
a hub was never loaded, the error code SHALL name the reason, the first that applies:
`ENTITIES_LOADING` while such a hub is wanted and not reported as unreachable or as refusing the
credentials, `DEVICE_UNAUTHORIZED` if such a hub refused the credentials, `DEVICE_UNREACHABLE` if
such a hub is unreachable, else `SERVICE_UNAVAILABLE`.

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

### Requirement: A request for an entity that is not loaded yet is not answered as not found
When a Remote sends `entity_command`, `browse_media` or `search_media` for an entity id the
driver does not have, while the driver has a hub that was never loaded, the driver SHALL answer
with code 503 and the error code that names the reason, as for missing entities, in place of
code 404.

#### Scenario: A button pressed right after the start
- **WHEN** a Remote sends a command for `light.kitchen` while the hub connects for the first time
- **THEN** the response has code 503 and the error code `ENTITIES_LOADING`

#### Scenario: An unknown entity of a loaded hub
- **WHEN** a Remote sends a command for an id the driver does not have, and every hub was loaded once
- **THEN** the response has code 404 and the error code `NOT_FOUND`

### Requirement: An unavailable answer of a handler names the connection of its device
When a command handler or a media browser answers that the service is unavailable, and the
entity belongs to a device that the driver reported as unreachable or as refusing the
credentials, the error code SHALL be `DEVICE_UNREACHABLE` or `DEVICE_UNAUTHORIZED`. In every other
case it SHALL be `SERVICE_UNAVAILABLE`. The status code SHALL be 503 and the message the one of
the handler.

#### Scenario: A command for an unreachable device
- **WHEN** the device of an entity is reported as unreachable and its handler answers a command with the service-unavailable error "no connection"
- **THEN** the Remote receives `result` with code 503, the error code `DEVICE_UNREACHABLE` and the message of the handler

#### Scenario: A device that is connected
- **WHEN** the device is connected and the handler answers with the service-unavailable error
- **THEN** the error code is `SERVICE_UNAVAILABLE`

#### Scenario: An entity without a device
- **WHEN** the handler of an entity without a device answers with the service-unavailable error
- **THEN** the error code is `SERVICE_UNAVAILABLE`

### Requirement: A handler can name the reason itself
A command handler and a media browser SHALL be able to answer with an error that names
`DEVICE_UNREACHABLE` or `DEVICE_UNAUTHORIZED` itself. The driver SHALL send that code with status
503, whatever the connection of the device is. The driver code SHALL be able to read the status
code and the text code of every such error.

#### Scenario: A device behind a bridge
- **WHEN** the handler of an entity of a connected device answers that the device is unreachable
- **THEN** the Remote receives `result` with code 503 and the error code `DEVICE_UNREACHABLE`
