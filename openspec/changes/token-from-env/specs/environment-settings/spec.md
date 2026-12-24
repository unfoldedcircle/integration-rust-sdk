## ADDED Requirements

### Requirement: The token follows the environment
Unless the driver sets a token in code, it SHALL require Remotes to authenticate with the token
in `UC_INTEGRATION_WEBSOCKET_TOKEN`. An empty variable SHALL count as not set. The value SHALL
NOT appear in a log or an error.

#### Scenario: A token set from outside
- **WHEN** a driver that sets no token in code is started with
  `UC_INTEGRATION_WEBSOCKET_TOKEN=s3cret`
- **THEN** a Remote has to authenticate with `s3cret`

#### Scenario: A token set in code
- **WHEN** a driver sets a token in code and `UC_INTEGRATION_WEBSOCKET_TOKEN` is set
- **THEN** a Remote has to authenticate with the token set in code

#### Scenario: An empty variable
- **WHEN** a driver that sets no token in code is started with `UC_INTEGRATION_WEBSOCKET_TOKEN`
  empty
- **THEN** every Remote that can reach it may use it
