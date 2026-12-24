# Design

## Context

Current state, measured against ecdbc15:

- `MediaPlayerUpdate` is a map of attributes; each setter and clear writes into it in call
  order (`crates/ucr-integration/src/entity/media_player.rs:412`, `:419`). `clear_media` sends
  `null` for the position, its time, the duration, the texts, id, type and the four images
  (`:432`).
- `MediaPlayer::attributes` hands the map to the engine (`:1127`).
- `position::stamp` adds the time only to an update that has a numeric position and no
  `media_position_updated_at` key, when the position or the state changed
  (`src/engine/position.rs:23`).
- `PlayerArtwork` reports the images in updates of its own, and reports the same artwork again
  when the driver cleared the image (`src/artwork/player.rs:139`).
- The engine keeps `null` as a value, so a `null` that was sent is not sent again
  (`src/engine/core.rs:1037`).

## Goals / Non-Goals

**Goals:** one call that makes the media information of an update complete, independent of the
order of the calls, with the time of a position from the engine.

**Non-Goals:** a change of `clear_media()`; replacing the images; replacing other attributes of
the player such as the source or the volume.

## Decisions

- **A flag, applied when the update becomes attributes.** `replace_media()` sets it;
  `MediaPlayer::attributes` adds `null` for the media attributes the map lacks. So the order of
  the calls does not matter. Alternative: clear at the call, as `clear_media` does. Rejected:
  a value set before would be cleared, the order would matter, and the time problem would stay.
- **A position without its time leaves the time out.** The engine's rule decides, as for
  `position()`. A `null` time next to a numeric position can only come from a clear before the
  position, so it counts as not given. Without a numeric position both are `null`; a time alone
  says nothing.
- **The images stay as they are** (maintainers' decision). They have an
  owner of their own in `PlayerArtwork`, which reports them later than the rest.

## Risks / Trade-offs

- [A driver that sets `image_url` itself expects it to be cleared for media without one] →
  documented on the method and in the book: it clears the image with `clear_media()` or sets
  the image of the new media.
- [The first replace sends `null` for attributes the player never had] → once: the engine keeps
  the `null`, and the same media later sends nothing.

## Migration Plan

Nothing to do for drivers. Verified with unit tests of the attributes in both orders and an
end-to-end test of the time and the images.
