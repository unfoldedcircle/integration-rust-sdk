## ADDED Requirements

### Requirement: A typed update can withdraw an attribute
A typed update SHALL be able to withdraw the brightness, the colour (hue and saturation) and the
colour temperature of a light, the position of a cover, the current and target temperature of a
climate entity, and the current option and the options of a select. A withdrawn attribute SHALL
be sent as `null`. A value set later in the same update SHALL replace the withdrawal.

#### Scenario: A light that is turned off
- **WHEN** a driver reports a light update with the state `OFF` and the brightness withdrawn
- **THEN** the `entity_change` has the state `OFF` and `brightness` `null`

#### Scenario: A light that changes to a colour temperature
- **WHEN** a driver reports a light update with a colour temperature and the colour withdrawn
- **THEN** the `entity_change` has the colour temperature, and `hue` and `saturation` are `null`

### Requirement: A cover reports its tilt position
A cover update SHALL be able to set the attribute `tilt_position`, from 0 to 100, and to
withdraw it. A larger value SHALL be sent as 100.

#### Scenario: A tilted blind
- **WHEN** a driver reports a cover update with a tilt position of 30
- **THEN** the `entity_change` has `tilt_position` 30
