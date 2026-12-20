# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-19
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: command-waits-for-connection

## In-Force ADR Context Reviewed

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the core decides from its state and stays without timing; the worker waits on a `watch` the engine owns.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - respected: the wait reads the device connection, not the driver's device state.
- docs/adr/0001, 0003 to 0009, 0011 - not affected.

## Repository-Level ADRs Created

None.
