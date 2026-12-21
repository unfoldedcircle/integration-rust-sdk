# Design

## Context

- `INTEGRATION_API_VERSION` (`crates/ucr-integration/src/lib.rs:49`) goes to Remotes in the
  driver version and in the mDNS TXT record `ver_api`. CI checks out the core-api tag
  `integration-api/v<version>` for the contract test (`.github/workflows/ci.yml:66`).
- `rules::warn_long_names` (`crates/ucr-integration/src/entity/rules.rs:104`) logs simple command
  names over 20 characters once per entity, called from adding and redefining an entity
  (`entity/handle.rs:106`, `entity/handle.rs:363`). The check refuses names over 60.

## Goals / Non-Goals

**Goals:** the library states the version it implements; no warning for what the API allows.

**Non-Goals:** Integration API 0.22.0 (press-and-hold, core-api#127): not merged in core-api yet.

## Decisions

- **0.21.1, not 0.21.0:** the library already follows the rules of 0.21.1 for the media position.
- **Remove the warning with its once-per-entity record:** nothing is left to warn about. The
  living requirement "Long simple command names are taken with a warning" is removed.

## Risks / Trade-offs

- A Remote before firmware 2.15.0 states an older version; names of 21 to 60 characters worked
  there before (#32), so nothing changes for it.
