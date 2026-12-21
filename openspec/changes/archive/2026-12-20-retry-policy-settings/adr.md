# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-20
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: retry-policy-settings

## In-Force ADR Context Reviewed

- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the policy is a value without I/O; the supervisor keeps its own task.
- docs/adr/0003-typed-public-api-over-the-uc-api-wire-model.md - respected: typed setters that cannot leave the policy in an invalid state.
- docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md - respected: the policy only computes delays; the driver and the supervisor report the connection as before.
- docs/adr/0001, 0004 to 0009, 0011 - not affected.

## Repository-Level ADRs Created

- None: no major durable architectural decisions were introduced by this change.

## Notes

No ADR fixes the retry policy or the rule that it is only to read. That rule came from the
archived change `2026-12-17-retry-policy` and the living spec `connection-supervisor`; this
change replaces it in the spec delta, after the maintainers' decision of 2026-12-20.
