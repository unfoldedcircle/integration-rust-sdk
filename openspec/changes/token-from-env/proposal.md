# Proposal

## Why

#246: a driver that runs outside of a Remote can require a token, but only in code
(`IntegrationBuilder::auth_token`). Whoever runs the driver, for example in a container, has to
set the token, so every driver would need an environment variable of its own for it. The Home
Assistant driver already reads the token from `UC_INTEGRATION_WEBSOCKET_TOKEN`.

## What Changes

- `bind` takes the token from `UC_INTEGRATION_WEBSOCKET_TOKEN` when none is set in code.
- An empty variable counts as not set; `auth_token` in code wins, as `listen` does.
- The value appears in no log and no error.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `environment-settings`: the token follows the environment.

## Impact

- API: no change of signatures. A driver that sets no token in code requires one when the
  variable is set. No new dependency.
- Code: `src/env.rs` and `src/integration.rs` with their unit tests; rustdoc of
  `IntegrationBuilder`; the chapter "Packaging" of the book; CHANGELOG.
