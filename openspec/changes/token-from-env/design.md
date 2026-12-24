# Design

## Context

Current state, measured against 1fc2820:

- `Environment::read` reads the variables of the driver; an empty one counts as not set
  (`crates/ucr-integration/src/env.rs:55`).
- `IntegrationBuilder::auth_token` stores the token in the configuration of the server
  (`src/integration.rs:361`); `bind_in` hands it to the engine for the `auth` message and the
  transport checks the `auth-token` header with it.
- The mDNS advertisement sets `pwd` from the same configuration (`src/integration.rs:203`).
- The `Debug` output of `IntegrationBuilder` leaves out the configuration because of the token.

## Goals / Non-Goals

**Goals:** whoever runs the driver can require a token without code in the driver; the token
is not shown.

**Non-Goals:** a token file or other secret stores; a change of how the token is checked.

## Decisions

- **The code wins.** As for `listen` and `message_tracing`, a value in code is the driver's
  decision. Alternative: the environment wins, as for `UC_SETUP_TIMEOUT`. Rejected: a driver
  that sets a token in code has its own source for it, such as its configuration.
- **The token is resolved in `bind`, before the engine and the transport are made**, so that the
  `auth` message, the header check and `pwd` of the mDNS advertisement use the same token.
- **A `Secret` type in `env.rs` whose `Debug` output is `***`.** `Environment` derives `Debug`;
  without it, a `Debug` of the environment would show the token.
- **Any non-empty value is used as it is.** There is no invalid value, so the variable never
  fails `bind` and its value never is in an error.

## Risks / Trade-offs

- [The variable is set for a driver installed on the Remote, which then refuses the Remote] →
  the Remote does not set it; whoever sets it means to require a token.
