## ADDED Requirements

### Requirement: The localization of a Remote is asked for again
The driver SHALL send a Remote the request `get_localization_cfg` again at each `connect`
event and at each end of a standby, unless such a request of the driver is not answered yet. The
Integration API has no event for a changed language.

#### Scenario: The user changed the language
- **WHEN** a Remote answered with the language `en_US`, sends `enter_standby` and `exit_standby`, and answers the new request with `de_CH`
- **THEN** the driver knows the language `de_CH`

#### Scenario: The start of a session
- **WHEN** a Remote sends its first `connect` before it answered the request that followed its authentication
- **THEN** no second request is sent
