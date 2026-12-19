# Design

## Context

- `Cache` keeps images as files `<name>-<size>.<ext>` in one directory with a byte limit and removes
  the least recently used ones to make room, except protected names (`artwork/cache.rs:229`). The
  scan at start reads only files the library named and skips directories (`cache.rs`, `scan`).
- `Inner::protected` protects only images in use (`artwork/mod.rs:852`). `load_item` returns the
  cached normal image of a name before it loads anything (`mod.rs:679`).
- A name is a hash of the scope and the key (`artwork/source.rs:197`): `key:<key>` for a source with
  a key, `url:<url>` for a URL without one. `cached(key)` looks up both (`mod.rs:458`).
- `clear` removes the images of a scope by name prefix (`mod.rs:491`).

## Goals / Non-Goals

**Goals:** an image that cannot be downloaded again stays until the driver removes it, also over
restarts; the driver replaces it when the source changes; the LRU cache is unaffected.

**Non-Goals:** keeping images in use longer than today (they are protected already); a list of the
kept images; keeping other sizes than the normal one (they are made again from it).

## Decisions

- **A second `Cache` that never evicts,** in `<cache_dir>/kept`, with its own limit. Lookups of the
  normal image check it first, then the LRU cache. The other sizes go to the LRU cache as before;
  they are made again from the kept normal image when evicted. A subdirectory instead of a name
  prefix: the scan of the LRU cache skips it, and the names stay the same, so an `ArtworkSource`
  with the key finds the kept image.
- **`keep` always loads,** without the cache and the memory of failures, then writes the normal
  image to the kept area. Only then does it remove the other images of the name (the cached normal
  one, the other sizes), and ends a load of the name that runs. A failed `keep` changes nothing.
- **Full means an error,** `ArtworkError::Storage`, never an eviction: the driver decides what to
  remove. A limit lowered below what is kept removes nothing at the start; new `keep`s fail until
  there is room. `kept_size_mb(0)` turns keeping off.
- **Fallbacks:** the first item of the source that loads is kept under its own name, as `load`
  caches it; the returned artwork has the name of the whole source.
- **`remove(key)`** works on the names of `key:<key>` and `url:<key>` in the scope, as `cached`:
  kept and cached images of all sizes, the remembered source, the failure, a running load.

## Risks / Trade-offs

- Kept images take disk space until removed; a driver that never removes them reaches the limit
  and its `keep`s fail with an error it sees.
