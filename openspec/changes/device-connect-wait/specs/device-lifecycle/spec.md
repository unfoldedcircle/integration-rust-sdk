## ADDED Requirements

### Requirement: The wait for a connection can be set per device
The driver SHALL be able to set the wait limit of one device, overriding the limit of the driver
for the commands of that device's entities; zero SHALL turn the wait off for the device, and
clearing it SHALL return the device to the driver's limit. A change SHALL apply to commands that
arrive after it; a command that waits SHALL keep its limit. Setting it for a removed device SHALL
change nothing.

#### Scenario: A device with a longer wait
- **WHEN** a device has a longer wait than the driver's, a Remote in standby sends a command for it, and the device connects after the driver's limit but within its own
- **THEN** the handler is called after the device reported that it is connected, and a command for another device still waits only for the driver's limit

#### Scenario: A device without a wait
- **WHEN** a device has a wait of zero and the driver's limit is not zero
- **THEN** a command in standby for the device is handled at once

#### Scenario: Back to the driver's limit
- **WHEN** the wait of a device is cleared after it was set
- **THEN** its commands wait for the driver's limit again

#### Scenario: A change while a command waits
- **WHEN** the wait of a device is changed while a command of the device waits
- **THEN** that command keeps the limit it had when it arrived
