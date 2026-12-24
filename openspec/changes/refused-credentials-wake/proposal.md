# Proposal

## Why

#235: after `ConnectError::Unauthorized` the supervisor waits for a wake of a Remote or a retry of
the driver. A wake that came while the refused attempt ran counts as such a wake, so the refused
credentials are tried a second time right after the rejection. A Remote causes this without a
user: `exit_standby` starts the attempt and the `connect` event that follows it is the second
wake. Each attempt is a failed login on the device, and a device can block the address of the
driver after a number of them, for example Home Assistant: the supervisor doubles that number.

## What Changes

- After `Unauthorized`, the wakes that came while the attempt ran are answered by it. Only a wake
  after the rejection starts a new attempt.
- A retry of the driver during the attempt still makes the next one at once: the driver uses it
  when it got new credentials.
- Nothing changes after an attempt that failed for another reason.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `connection-supervisor`: which wakes try refused credentials again.

## Impact

- API: no change. No new dependency.
- Behaviour: refused credentials are tried once per wake after the rejection, not once more for a
  wake during the attempt.
- Code: `src/supervisor.rs`, `tests/supervisor.rs`; the book; CHANGELOG.
