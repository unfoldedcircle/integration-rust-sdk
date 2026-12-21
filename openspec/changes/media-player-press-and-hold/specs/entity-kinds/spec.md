## MODIFIED Requirements

### Requirement: A remote entity can have press-and-hold
A remote entity with press-and-hold SHALL have the feature `press_and_hold`. A held button SHALL
reach its handler as one `Hold` at the first `send_cmd` with `press: true`, with the following
requests answered without reaching it, and one `Release` with the reason `Released` at
`stop_send` with the held command, or without a command. A `stop_send` while nothing is held
SHALL reach it as a `Stop`.

#### Scenario: A held volume key
- **WHEN** a Remote sends `send_cmd` `VOLUME_UP` four times with `press: true`, then `stop_send` with the command `VOLUME_UP`
- **THEN** the handler gets one `Hold` and one `Release` of `VOLUME_UP`, and every request is answered `OK`

#### Scenario: A stop without a command
- **WHEN** a Remote holds `VOLUME_UP` and sends `stop_send` without a command
- **THEN** the handler gets the `Release` of `VOLUME_UP`

#### Scenario: A stop with nothing held
- **WHEN** a Remote sends `stop_send` and no button is held
- **THEN** the handler gets a `Stop` with the command of the request

## ADDED Requirements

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
- **WHEN** a Remote sends `volume_up` with `press: true` and nothing for 300 ms
- **THEN** the handler gets a `Release` with the reason `KeepAliveTimeout`

### Requirement: Only commands without parameters are held on a media player
A media-player command with `press: true` as its only parameter SHALL start a hold when it is a
simple command or a command without parameters other than `on`, `off` and `toggle`. Any other
command, also with `press: true`, SHALL reach the handler as a normal command. A `stop_send` that
matches no hold SHALL be answered `OK` without reaching the handler.

#### Scenario: A command that cannot be held
- **WHEN** a Remote sends `on` or `volume` with `press: true`
- **THEN** the handler gets the command as without `press`

#### Scenario: A stop with nothing held
- **WHEN** a Remote sends `stop_send` for a media player and no button is held
- **THEN** it is answered `OK` and the handler gets nothing
