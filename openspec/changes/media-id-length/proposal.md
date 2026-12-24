# Proposal

## Why

The Remote takes a `media_id` with up to 2048 characters instead of 255 from Core-API 0.62.1 on
(api-model-rs v0.27.1, Integration-API 0.21.2). Ids that contain a path or a URL with metadata
exceed 255 characters: those of HEOS in Home Assistant have up to 465. The library leaves out
every media item with an id over 255 characters, so a user does not see it, also on a Remote that
could show it.

## What Changes

- Media items with an id of up to 2048 characters are sent in the answers to `browse_media` and
  `search_media`.
- A Remote that reports an API version before 0.62.1, or none, still gets only the items with an
  id of up to 255 characters: it refuses the whole answer if a single id is longer.
- The rustdoc of `MediaItem` and the book name both limits.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: the limit of the id of a media item, which depends on the version of the Remote.

## Impact

- API: no change of the public API. No new dependency.
- Behaviour: a driver whose items have ids of 256 to 2048 characters shows them on a newer Remote.
- Code: `src/media.rs`, `src/engine/core.rs`, `src/engine/mod.rs` with their tests; the book;
  CHANGELOG.
