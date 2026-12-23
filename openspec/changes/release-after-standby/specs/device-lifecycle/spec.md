## ADDED Requirements

### Requirement: A device knows each time it stopped being wanted
For each device the driver SHALL provide a signal that fires each time the device stops being
wanted. The signal SHALL NOT be lost when the device is wanted again before the driver code
looked.

#### Scenario: A standby and back before the driver looked
- **WHEN** the only Remote that uses a device sends `enter_standby` and `exit_standby` before the driver code looked
- **THEN** the signal fires, and the device is wanted

#### Scenario: A second Remote
- **WHEN** two Remotes use a device and one of them sends `enter_standby`
- **THEN** the signal does not fire

### Requirement: A command does not use a released connection
A device with a supervisor that stops being wanted while it is connected SHALL count as not
connected for commands, and while a Remote uses it as connecting, until the driver reports its
connection again. A command that waits for such a device SHALL be called once the device
reports a state other than connecting or disconnected, or when the wait limit has run out.

#### Scenario: The command that wakes a suspended driver
- **WHEN** a supervised device is connected, and `enter_standby` of its only Remote and the command of the button that woke the Remote arrive together
- **THEN** the handler is called after the supervisor connected the device again, not on the released connection

#### Scenario: A device without a supervisor keeps its connection
- **WHEN** a device without a supervisor is connected, and `enter_standby` of its only Remote and a command arrive together
- **THEN** the handler is called at once
