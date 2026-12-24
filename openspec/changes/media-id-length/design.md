# Design

## Context

Current state, measured against a71ff9a:

- `conform` leaves out an item with an id over `MAX_TEXT`, 255 characters
  (`crates/ucr-integration/src/media.rs:519`). It is called for the browsed item, its children and
  search results, inside the browser that `media::erase` returns, which does not know the Remote.
- `RemoteInfo::api_version` has the version a Remote reports with `get_version`
  (`src/engine/core.rs:303`). `release_at_least` compares a version including the patch number
  (`core.rs:2072`).
- The Remote answers `get_version` with the version of its REST Core-API. The limit of 2048
  characters came with 0.62.1; firmware 2.15.0 reports 0.62.0.

## Goals / Non-Goals

**Goals:** items with longer ids reach a Remote that takes them; nothing changes for an older one.

**Non-Goals:** a check of the ids a Remote sends in requests; raising `INTEGRATION_API_VERSION`,
which needs the tag of 0.21.2 in core-api.

## Decisions

- **The limit depends on the Remote.** The core knows the version when the request arrives, and
  gives the limit with `Effect::Browse` to the browser. Alternative: 2048 for every Remote, with a
  note in the rustdoc, as for other features of newer firmware. Rejected: an older Remote refuses
  the whole answer because of one item, where today only that item is missing. Unlike an entity
  definition, an answer goes to one Remote, and its version is known by then.
- **An unknown version counts as older,** as for the setup flow.
- **The API version, not the firmware version:** it changed with the limit, and is also right for
  the Core Simulator and development builds.

## Bounds

- The id of a media item: 2048 characters, or 255 for an older Remote. A longer one is left out
  with a warning; a browsed item with a longer id fails the request with 500, as before.
- An answer has at most 100 items, so their ids add at most about 200,000 characters to it.

## Risks / Trade-offs

- [A Remote asks to browse before it answered `get_version`] → it gets the items with short ids
  only, until it browses again.

## Migration Plan

Nothing to do for drivers. Verified with unit tests and end-to-end tests with the test client, in
all feature sets.
