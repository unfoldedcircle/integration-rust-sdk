# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-20
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: device-connect-wait

## In-Force ADR Context Reviewed

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the engine owns the waits; the handle sends a command on the engine's queue.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - not affected: the wait reads the device connection as before.
- docs/adr/0001, 0003 to 0009, 0011 - not affected.

## Repository-Level ADRs Created

None.
