## ADDED Requirements

### Requirement: A setup ends after the driver applied the stored change
After the standard setup flow stored a change of the devices, it SHALL end the setup only when
every follower of the list has asked for its next change and there was none, or when 5 seconds
have passed. The store SHALL offer this wait to drivers with their own setup.

#### Scenario: The driver adds the entities of a new device
- **WHEN** a setup adds a device and the driver's follower adds its entities when it is told
- **THEN** a Remote that requests the available entities when the setup ends gets all of them

#### Scenario: A follower that does not read
- **WHEN** a driver holds a follower of the list that it does not read
- **THEN** the setup ends after 5 seconds
