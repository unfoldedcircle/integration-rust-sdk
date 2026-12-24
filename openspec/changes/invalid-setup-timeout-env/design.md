# Design

## Context

Current state, measured against 8185038:

- `Environment::read` parses `UC_SETUP_TIMEOUT` as whole seconds and returns
  `Error::InvalidEnvironment` for anything else (`crates/ucr-integration/src/env.rs:72`).
- `IntegrationBuilder::bind` fails with that error (`src/integration.rs`).
- An unset variable lets the limit of `IntegrationBuilder::setup_timeout` apply, or none.

## Goals / Non-Goals

**Goals:** a wrong setup timeout in the environment does not stop the driver, and whoever runs
it learns about it from the log.

**Non-Goals:** a change for the address and the port, which decide whether the driver can be
reached; a change for the artwork variables; other formats such as `5m`.

## Decisions

- **Log an error and treat the variable as not set.** The fallback is the one of an unset
  variable, so there is one rule for "no usable value". Alternative: a warning. Rejected: the
  value whoever runs the driver set is not used, which is an error of the configuration, even
  if the driver goes on.

## Risks / Trade-offs

- [The log is read by nobody, and a setup has another limit than intended] → the same as an
  unset variable; the Remote's UI has a limit of its own.

## Migration Plan

Nothing to do for drivers. Verified with unit tests of the environment.
