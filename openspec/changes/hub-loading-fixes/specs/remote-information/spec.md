## MODIFIED Requirements

### Requirement: A driver can read the connected Remotes
The driver code SHALL be able to read the list of the Remotes that are authenticated, and to
wait for it to change. For each Remote the list SHALL give an id that stays the same and belongs
to no other Remote for as long as its connection lasts, the host name and the language the Remote
reported, if it did, and whether it is awake. A Remote SHALL count as awake while it is not in
standby and has not sent `disconnect` without a `connect` since.

#### Scenario: A Remote connects
- **WHEN** a Remote authenticates and answers `get_version` with the host name `remote-1` and `get_localization_cfg` with the language `de_CH`
- **THEN** the list has one Remote with that host name and language, which is awake

#### Scenario: Standby
- **WHEN** that Remote sends `enter_standby`
- **THEN** the list changes, and the Remote is not awake

#### Scenario: The Remote disconnects
- **WHEN** that Remote closes its connection
- **THEN** the list changes and is empty

#### Scenario: A Remote that does not answer
- **WHEN** a Remote authenticates and never answers `get_version`
- **THEN** the list has the Remote without a host name

#### Scenario: The Remote asks to disconnect
- **WHEN** an awake Remote sends `disconnect`
- **THEN** the list changes, and the Remote is not awake until it sends `connect`
