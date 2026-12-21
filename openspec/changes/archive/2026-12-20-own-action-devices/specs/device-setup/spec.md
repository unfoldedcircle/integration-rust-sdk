## MODIFIED Requirements

### Requirement: An action for a device asks for the device on its own page
After the user chose an action for a device in the menu, `configure`, `remove` or an own action
for a device, the standard flow SHALL show a page with the configured devices in a field
`uc.device`, for `configure` only those with settings pages, for an own action only those the
driver says it applies to, and apply the action to the chosen one. With one device to choose
from, the page SHALL be skipped, except for `remove`. Other actions SHALL show no device page.

#### Scenario: Two devices to configure
- **WHEN** two configured devices have settings pages and the user chooses `configure`
- **THEN** a page asks for one of the two, and the settings pages of the chosen one follow

#### Scenario: One device
- **WHEN** one device is configured and the user chooses `remove`
- **THEN** the device page lists that device, and it is removed only after the user confirms the page

#### Scenario: An action for all devices
- **WHEN** the user chooses `backup`, `restore`, `add`, `reset` or an own action without a device
- **THEN** no device page is shown

#### Scenario: An own action for some devices
- **WHEN** three devices are configured, the driver's action `repair` applies to two of them, and the user chooses `repair`
- **THEN** the device page lists the two

### Requirement: The menu offers the driver's own actions
A driver SHALL be able to add its own actions to the field `uc.action` of the menu, each for a
device or for none. The menu SHALL leave out an action for a device that applies to none of the
configured devices. The standard flow SHALL run the chosen action, SHALL store the
device the action returns in place of the chosen one, and SHALL store nothing when it returns
none.

#### Scenario: Pair again
- **WHEN** a driver offers the action `repair` for a device and the user chooses `repair` and a device
- **THEN** the driver pairs the chosen device again, and the device it returns is stored in its place

#### Scenario: An action without a change
- **WHEN** the user chooses an action that returns no device
- **THEN** the setup is complete and the list is unchanged

#### Scenario: An action that applies to no device
- **WHEN** the driver's action `repair` applies to none of the configured devices
- **THEN** the menu does not offer `repair`
