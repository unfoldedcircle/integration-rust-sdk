# Proposal

## Why

#193: some images come from a source that is gone after a while, such as a device's temporary HTTP
server or a one-time upload. A driver cannot download them again, so the artwork store must keep
them until the driver removes them. Today the cache removes an image once no entity shows it
(`artwork/mod.rs`, `protected`), loading new bytes under a known key returns the old image
(`load_item`), and only a whole scope can be removed (`clear`).

Use case: the Android TV driver lists a SHIELD's installed apps as sources and shows each app's
banner. The SHIELD serves the banners briefly, on a port that changes, from a server that stops 20
seconds after its last request. The driver downloads them right after reading the list and must
keep them until the app is removed or updated.

## What Changes

- `ArtworkStore::keep(source)` loads the image now and keeps it under the name of its key,
  replacing an image of that key, kept or cached, with its other sizes. A kept image is never
  removed to make room; it is used like any other through an `ArtworkSource` with its key.
- Kept images have their own limit, `ArtworkConfig::kept_size_mb`, default 10; a `keep` that does
  not fit fails and removes nothing. They are kept in the directory `kept` of the cache and survive
  restarts.
- `ArtworkStore::remove(key)` removes the image of one key in the scope, kept or cached.
- `clear` removes the kept images of the scope as well.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `artwork-images`: images can be kept until the driver removes them, and removed by key.

## Impact

- API: additive, `ArtworkStore::keep`, `ArtworkStore::remove`, `ArtworkConfig::kept_size_mb`.
- Storage: up to 10 MB more by default, in `<cache_dir>/kept`.
- Code: `artwork/cache.rs` (an area that never evicts), `artwork/mod.rs` (the API, the lookups);
  tests there; the artwork chapter of the book.
