# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-27
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: hub-partial-list

## In-Force ADR Context Reviewed

- docs/adr/0012-an-answer-about-entities-may-wait-for-a-hub.md - respected: an answer still waits
  only for a hub that is loading or refreshed, within the refresh wait counted from the request.
- docs/adr/0013-a-text-code-refines-the-status-code-of-an-error.md - respected: the error after a
  part is the 503 of missing entities with its reason.
- docs/adr/0002-tokio-tasks-and-channels-one-engine-owns-the-state.md - respected: the new state
  lives in the engine, and the list is still one command.
- The other ADRs - not affected.

## Repository-Level ADRs Created

None.
