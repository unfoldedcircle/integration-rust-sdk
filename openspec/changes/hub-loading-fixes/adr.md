# ADR Review Manifest

## ADR Review Completed

- Date: 2026-12-24
- Reviewer: Claude Opus 5.5, for the maintainers
- Change: hub-loading-fixes

## In-Force ADR Context Reviewed

- docs/adr/0012-an-answer-about-entities-may-wait-for-a-hub.md - respected: an answer still waits
  only for a hub that is loading; a hub reported as unreachable or refusing was not to be waited
  for, and now that holds during its retries too.
- docs/adr/0013-a-text-code-refines-the-status-code-of-an-error.md - respected: the reason stays
  the failure the driver reported.
- The other ADRs - not affected.

## Repository-Level ADRs Created

None.
