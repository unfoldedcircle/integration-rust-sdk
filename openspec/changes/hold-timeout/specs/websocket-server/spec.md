## MODIFIED Requirements

### Requirement: Unusable settings are rejected before the driver listens
Binding the driver SHALL fail with an error that names the setting when a setting would fail in
every connection: a heartbeat interval of zero or over a day, a heartbeat timeout shorter than
the interval or over a day, a largest message size of zero, a largest number of connections of
zero, a command timeout of zero, or a hold timeout of zero.

#### Scenario: A heartbeat interval of zero
- **WHEN** a driver sets a heartbeat interval of zero and binds
- **THEN** binding fails with an error that names the heartbeat interval

#### Scenario: A hold timeout of zero
- **WHEN** a driver sets a hold timeout of zero and binds
- **THEN** binding fails with an error that names the hold timeout
