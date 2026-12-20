# connection-supervisor Specification

## Purpose

Keeps a device of a driver connected while a Remote uses it, so that a driver only writes how
to connect and what to do while connected.

## Requirements

### Requirement: The device is connected while it is wanted
A supervisor SHALL call the connect function of the driver when the device becomes wanted.
When the device is not wanted anymore, it SHALL tell a function whose connection is up to close
it, and SHALL end the function if it has not returned within the grace time. A function whose
connection is not up yet SHALL be ended at once. It SHALL do the same and stop when the device
is removed or the driver stops.

#### Scenario: A Remote subscribes
- **WHEN** a Remote subscribes to an entity of a supervised device
- **THEN** the connect function is called

#### Scenario: The Remote goes to standby
- **WHEN** the only Remote that uses the connected device sends `enter_standby`
- **THEN** the connect function is told to close the connection, and after it returned the device is disconnected and its entities keep their state

#### Scenario: A function that does not return
- **WHEN** the function is told to close the connection and does not return within the grace time
- **THEN** it is ended

#### Scenario: A connect that hangs
- **WHEN** the connect function has not reported the connection up and the only Remote goes to standby
- **THEN** it is ended at once, and a wake right after starts a new attempt

### Requirement: The connection of the device is reported
The supervisor SHALL report every phase of the connection of the device: connecting when it
starts an attempt, connected when the connect function reports that the connection is up,
unreachable when an attempt fails and while it waits before the next attempt, and
disconnected after the function closed a connection that was up because the device is not
wanted anymore.

#### Scenario: A reconnect at a wake
- **WHEN** a Remote wakes up and the supervisor starts an attempt
- **THEN** the entities of the device are unavailable until the connect function reports the connection as up

#### Scenario: The device does not answer
- **WHEN** the connect function fails
- **THEN** the entities of the device are unavailable until an attempt succeeds

#### Scenario: The state of the driver
- **WHEN** the supervisor connects, fails and connects again
- **THEN** no `device_state` event is sent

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

### Requirement: A wake or a request of the driver tries again at once
When a Remote starts to use the device, or the driver asks for it, while the supervisor waits
for the next attempt or for a Remote, it SHALL make the attempt at once, at least 50 ms after
the last attempt ended, and start the delays over.

#### Scenario: A Remote wakes up while the supervisor waits
- **WHEN** the supervisor waits 30 seconds for the next attempt and a Remote wakes up
- **THEN** the attempt is made at once

#### Scenario: A Remote wakes up after the delay
- **WHEN** the supervisor waited the longest delay, the Remote slept through its end, and wakes up
- **THEN** the attempt is made at once, and the attempt after it waits the first delay

### Requirement: Refused credentials end the attempts
When the connect function reports that the device refused the credentials, the supervisor
SHALL set the device to unreachable and SHALL make no further attempt until a Remote starts
to use the device or the driver asks for an attempt.

#### Scenario: A wrong password
- **WHEN** the connect function reports refused credentials
- **THEN** it is not called again while nothing else happens

#### Scenario: The driver has new credentials
- **WHEN** the attempts ended for refused credentials and the driver asks for an attempt
- **THEN** the connect function is called

### Requirement: The connect function learns about wakes
While the connect function runs, it SHALL be able to wait for the moment a Remote starts to
use the device, so that it can read the state of the device again.

#### Scenario: A second Remote wakes up
- **WHEN** the device is connected and a second Remote starts to use it
- **THEN** the connect function is told

### Requirement: Attempts are never made in a tight loop
The supervisor SHALL start an attempt no sooner than 50 ms after the previous attempt ended,
and SHALL take an initial delay below 50 ms as 50 ms.

#### Scenario: No delay asked for
- **WHEN** the driver sets an initial delay of zero and the connect function fails at once, again and again
- **THEN** at least 50 ms pass between the end of each attempt and the start of the next

### Requirement: A delay counts from the start of an attempt
The delay before the next attempt SHALL count from the start of an attempt that did not
connect, and from the end of a connection that was up.

#### Scenario: A slow attempt
- **WHEN** the initial delay is 200 ms and the connect function fails after 300 ms
- **THEN** the next attempt starts 50 ms after it ended

### Requirement: A retry while an attempt runs is not lost
When the driver asks for a retry while an attempt runs, the supervisor SHALL make the attempt
after it at once, if one is needed.

#### Scenario: New credentials
- **WHEN** the driver asks for a retry while an attempt with old credentials runs, and the attempt fails with refused credentials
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
