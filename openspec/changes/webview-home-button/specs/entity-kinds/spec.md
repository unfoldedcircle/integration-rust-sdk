## MODIFIED Requirements

### Requirement: The other options of a web view are checked
When a web view is added or redefined, the driver SHALL be told of these options a Remote
would refuse, with the option named: a certificate fingerprint that is not 64 hexadecimal
digits; more than 20 cookies or a cookie with an invalid name, value or path; a zoom outside
25 to 400; a background colour that is not `#RRGGBB`; a reload interval that is neither 0 nor
10 to 86400; a custom user agent that is empty, too long or not visible ASCII; an action
for a button with a fixed function.

#### Scenario: A zoom that is too small
- **WHEN** a driver sets a zoom of 10
- **THEN** adding fails with an error that names the option `zoom`

#### Scenario: A button with a fixed function
- **WHEN** a driver sets an action for the POWER button
- **THEN** adding fails with an error that names the button

## ADDED Requirements

### Requirement: The HOME button of a web view can have an action
A web view SHALL accept any action for the HOME button except `pass`, which SHALL be refused with
the button named.

#### Scenario: HOME for the page
- **WHEN** a driver sets the key `BrowserHome` for the HOME button
- **THEN** the web view is added with that action

#### Scenario: HOME passed on
- **WHEN** a driver sets `pass` for the HOME button
- **THEN** adding fails with an error that names the button
