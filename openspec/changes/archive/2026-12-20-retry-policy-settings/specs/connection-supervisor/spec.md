## MODIFIED Requirements

### Requirement: A lost connection is tried again with a growing delay
While the device is wanted, the supervisor SHALL call the connect function again after it
returned. The first attempt, and the attempt after a connection that was up for the stable
time, SHALL be made at once. Each further attempt SHALL wait: the initial delay, then the delay
before times the growth factor, up to the maximum delay, each shortened by a random part of up
to the jitter. A connect function that panics SHALL count as a failed attempt.

#### Scenario: The device is off
- **WHEN** the connect function fails three times with the default policy
- **THEN** the second attempt came after about the initial delay and the third after about twice that

#### Scenario: The device closes a connection that was up for long
- **WHEN** a connection was up for the stable time and the connect function returns
- **THEN** the next attempt is made at once

### Requirement: The retry policy can be read
A driver SHALL be able to read a retry policy without a supervisor: its delays, the growth
factor, the least gap between attempts, the uptime of a stable connection and the jitter, the
delay after a number of failed attempts for a given random sample, and whether an uptime is
stable. The library's default policy SHALL be the policy of a supervisor the driver did not
configure, and a policy the driver sets SHALL NOT change it.

#### Scenario: A state machine of the driver
- **WHEN** a driver without a supervisor asks for the delay after three failed attempts with the sample 0
- **THEN** it gets 2 seconds, the delay the supervisor waits with the default policy

#### Scenario: The default policy
- **WHEN** a driver reads the default policy
- **THEN** it has an initial delay of half a second, a maximum of 30 seconds, a growth factor of two, a jitter of a fifth, a stable uptime of 30 seconds and a least gap of 50 ms

#### Scenario: The default after a policy of the driver
- **WHEN** a driver set its own delays on a policy and then reads the default policy
- **THEN** the default has the library's numbers

## ADDED Requirements

### Requirement: A driver can set its own retry policy
A driver SHALL be able to start from the library's default policy and set any of the initial
and maximum delay, the growth factor, the jitter and the stable uptime. A parameter it does not
set SHALL keep the library's default. The driver SHALL be able to use the policy in its own
state machine or give it to a supervisor.

#### Scenario: Shorter delays for a state machine of the driver
- **WHEN** a driver sets an initial delay of 500 ms, a maximum of 5 seconds and a growth factor of two, and asks for the delays after one to five failed attempts with the sample 0
- **THEN** it gets 0.5, 1, 2, 4 and 5 seconds, and the jitter and the stable uptime are the library's

#### Scenario: A supervisor with the driver's policy
- **WHEN** a driver gives a supervisor a policy with a growth factor of three and the connect function fails three times
- **THEN** the second attempt came after about the initial delay and the third after about three times that

#### Scenario: A setting of the supervisor after the policy
- **WHEN** a driver gives a supervisor a policy and then sets only the initial and maximum delay of the supervisor
- **THEN** the supervisor waits with those delays and with the growth factor, jitter and stable uptime of the policy

### Requirement: The least gap between attempts cannot be set
A retry policy SHALL never give a delay shorter than the least gap of 50 ms, whatever the
driver set, and the driver SHALL NOT be able to change the least gap.

#### Scenario: The whole delay as jitter
- **WHEN** a driver sets a jitter of one and asks for the delay after one failed attempt with a sample close to 1
- **THEN** it gets 50 ms

### Requirement: Settings out of range are taken to the nearest allowed value
A retry policy SHALL take an initial delay below 50 ms as 50 ms, a maximum below the initial
delay as the initial delay, a growth factor below one as one, and a jitter outside zero to one
as the nearest end. A growth factor or jitter that is not a number SHALL leave the parameter as
it was. No setting SHALL be an error or stop the driver or a supervisor.

#### Scenario: A factor below one
- **WHEN** a driver sets a growth factor of 0.5 and asks for the delays after one to three failed attempts with the sample 0
- **THEN** each is the initial delay

#### Scenario: A jitter above one
- **WHEN** a driver sets a jitter of 1.5
- **THEN** the policy has a jitter of 1

#### Scenario: Not a number
- **WHEN** a driver sets a growth factor that is not a number
- **THEN** the policy keeps the growth factor it had

#### Scenario: A maximum below the initial delay
- **WHEN** a driver sets an initial delay of 2 seconds and a maximum of 1 second
- **THEN** every delay before the jitter is 2 seconds

#### Scenario: A delay too long to wait for
- **WHEN** a driver gives a supervisor the longest delays a duration can hold and the connect function fails
- **THEN** the supervisor waits until a Remote starts to use the device or the driver asks for a retry, and then makes the attempt
