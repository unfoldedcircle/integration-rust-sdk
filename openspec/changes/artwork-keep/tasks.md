# Tasks

## 1. Store

- [x] 1.1 `src/artwork/cache.rs`: an area that never evicts, with its own limit in memory
- [x] 1.2 `src/artwork/mod.rs`: `kept_size_mb`, the kept area in the store, lookups of the normal image in both, `keep`, `remove`, `clear` of both; tests: kept over the pressure of the cache and a restart, replaced, full, removed, cleared, found by `load` and `cached`

## 2. Docs and gates

- [x] 2.1 The artwork chapter of the book, rustdoc, CHANGELOG, gates

## Workflow follow-up

- Archive the change after its pull request has merged to `main`, after `media-artwork`, which
  adds the capability `artwork-images`.
