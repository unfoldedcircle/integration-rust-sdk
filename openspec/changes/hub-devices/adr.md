# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-23
- Reviewer: Claude Fable 5.2, for the maintainers
- Change: hub-devices

## In-Force ADR Context Reviewed

- docs/adr/0001-adopt-openspec.md - the workflow this change follows.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the engine
  never waits for a hub or a refresh function. It keeps the request and answers it in a later
  step. A list is one command; whether a hub is loaded is state of the engine alone.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - respected: the error codes are a
  typed enum of the library, and no type of `uc_api` is in the new API.
- docs/adr/0004-logging-with-tracing-messages-on-their-own-target.md - respected: a list and a
  wait are logged with ids and counts, never with definitions or attributes.
- docs/adr/0005-one-entity-registry-the-library-owns-entity-state.md - refined by ADR 0012: the
  registry stays the only source of an answer, but an answer may wait for a hub. Its sentence that
  a driver never asks who is listening still holds for delivery; a driver may now read the
  subscriptions to tell its hub what to push.
- docs/adr/0009-texts-come-from-catalogs-in-icu-messageformat.md - the reason of an error is a
  code that a client translates; the message stays a text for the log.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - respected: a hub and its load
  never change the device state of the driver. The new connection `Unauthorized` affects only the
  entities of its device, as `Unreachable` does.
- docs/adr/0006, 0007, 0008, 0011 - not affected.

## Repository-Level ADRs Created

- docs/adr/0012-an-answer-about-entities-may-wait-for-a-hub.md - an answer about entities may
  wait, within a limit, for a hub that is loading; the registry stays its only source, and the
  library knows whether a hub is loaded.
- docs/adr/0013-a-text-code-refines-the-status-code-of-an-error.md - a text code belongs to one
  status code and only refines it; the names are defined in the Integration API; in the library
  they are one typed enum.

## Notes

- Both ADRs belong to this proposal: they are accepted when the proposal is merged.
- ADR 0013 names a change of the Integration API that the maintainers prepare. `design.md`,
  decision 9, lists what it needs.
