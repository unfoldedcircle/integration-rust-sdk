## ADDED Requirements

### Requirement: The driver sets the hold timeout
The hold timeout SHALL be a setting of the driver, 500 ms by default. A request of a held button
that comes within the hold timeout of the request before it SHALL keep the hold, whatever the
interval between the requests.

#### Scenario: The default
- **WHEN** a driver sets no hold timeout and a Remote sends `send_cmd` with `press: true` and nothing after it
- **THEN** the handler gets the `Release` with the reason `KeepAliveTimeout` 500 ms after the request at the earliest

#### Scenario: A configured hold timeout
- **WHEN** a driver sets a hold timeout of one second and a Remote sends `send_cmd` with `press: true` and nothing after it
- **THEN** the handler gets the `Release` with the reason `KeepAliveTimeout` one second after the request at the earliest

#### Scenario: Requests at different intervals
- **WHEN** a Remote repeats the request of a held button at different intervals, each shorter than the hold timeout, and then sends `stop_send`
- **THEN** the handler gets one `Hold` and one `Release` with the reason `Released`

## MODIFIED Requirements

### Requirement: A hold ends by its stop conditions
A hold SHALL end with a `Release` and its reason when no request of the button came for the hold
timeout, when the holding Remote disconnects or goes to standby, when another command arrives for
an entity of the same device, when the entity is removed, and when the driver stops.

#### Scenario: A lost release
- **WHEN** a Remote sends `send_cmd` with `press: true` and nothing for the hold timeout
- **THEN** the handler gets a `Release` with the reason `KeepAliveTimeout`

#### Scenario: The Remote disconnects
- **WHEN** the Remote that holds a button disconnects
- **THEN** the handler gets a `Release` with the reason `RemoteGone`

### Requirement: A media player can have press-and-hold
A media player with press-and-hold SHALL have the feature `press_and_hold`. A held button SHALL
reach its handler as one `Hold` of the typed command at its first request with `press: true`,
with the following requests of the same command answered without reaching it, and one `Release`
with the reason `Released` at `stop_send` with the held command. The stop conditions and the
order of the remote entity's holds SHALL apply.

#### Scenario: A held cursor key
- **WHEN** a Remote sends `cursor_down` three times with `press: true`, then `stop_send` with the command `cursor_down`
- **THEN** the handler gets one `Hold` and one `Release` of `CursorDown`, and every request is answered `OK`

#### Scenario: A held simple command
- **WHEN** a Remote sends the simple command `ZOOM` with `press: true`
- **THEN** the handler gets a `Hold` of `Simple("ZOOM")`

#### Scenario: A lost release
- **WHEN** a Remote sends `volume_up` with `press: true` and nothing for the hold timeout
- **THEN** the handler gets a `Release` with the reason `KeepAliveTimeout`
