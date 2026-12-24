## ADDED Requirements

### Requirement: The driver can replace the retry policy of a running supervisor
The driver SHALL be able to replace the retry policy of a running supervisor. The new policy
SHALL apply from the next time an attempt or a connection ends, for whether the connection was
stable and for the next delay. A delay that runs SHALL be kept, and the count of failed
attempts and a connection that is up SHALL not change.

#### Scenario: Shorter delays from the setup flow
- **WHEN** a delay of the old policy runs and the driver sets a policy with shorter delays
- **THEN** the next attempt starts after the delay that ran, and the attempt after it after a delay of the new policy

#### Scenario: A retry with the new policy
- **WHEN** the driver sets a policy and asks for a retry while a delay runs
- **THEN** the next attempt is made at once, and the delays after it are those of the new policy
