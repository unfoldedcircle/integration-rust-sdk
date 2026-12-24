# Proposal

## Why

#241: a `UC_SETUP_TIMEOUT` that is not a whole number, such as `5m`, ends the driver at its start
with `Error::InvalidEnvironment`. For a port or an interface that is right, since the driver
could not be reached as intended. A wrong limit of the setup does not affect the running driver,
yet the driver does not start and all its entities are gone because of it. The released Home
Assistant driver logs it and uses its default.

## What Changes

- An invalid `UC_SETUP_TIMEOUT` is logged as an error with the name of the variable and the
  value, and left out: the limit of `IntegrationBuilder::setup_timeout` applies, or none.
- The address and the port still fail the start.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `environment-settings`: an invalid setup timeout no longer fails the start.

## Impact

- API: no change of signatures; `bind` no longer returns `Error::InvalidEnvironment` for
  `UC_SETUP_TIMEOUT`. No new dependency.
- Code: `src/env.rs` with its unit tests; rustdoc of `IntegrationBuilder`; the book; CHANGELOG.
