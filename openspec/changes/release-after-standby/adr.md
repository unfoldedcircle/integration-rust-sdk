# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-23
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: release-after-standby

## In-Force ADR Context Reviewed

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the engine
  owns the count and the mark of a released connection; the supervisor tells it by message.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - respected: a release changes
  no device state and nothing Remotes see.
- The other ADRs - not affected.

## Repository-Level ADRs Created

None.
