# Proposal

## Why

#239: a driver whose device reports the whole state of a player with each change has to clear
what is not given any more, such as the artist of the track before. Today that is
`clear_media()` first, then a setter for each value that is given. This loses the time of a
position: `clear_media()` puts `media_position_updated_at: null` in the update, and the engine
adds the time only when the update does not have the attribute. Without `clear_media()` the
engine adds the time, but the old artist stays.

## What Changes

- `MediaPlayerUpdate::replace_media()`: what the update gives of the media information is set,
  everything else of it is cleared, whatever the order of the calls. The media information is
  the title, artist, album and playlist, the id and type, the duration, and the position with
  its time.
- A position without its time keeps the rule of the engine: the time is added when the position
  or the state changed. A null time that a clear left in the update counts as not given then.
  Without a position, the position and its time are both cleared.
- The images are not part of it, by the maintainers' decision: they often come later than the
  rest, from `PlayerArtwork` or a driver that loads them. Clearing them with each update would
  make the image of a player with `PlayerArtwork` disappear and come back at each event.
- `clear_media()` is unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `media-player`: an update can replace the media information.

## Impact

- API: one new method, `MediaPlayerUpdate::replace_media`. No new dependency.
- Behaviour: none without a call of the method.
- Code: `src/entity/media_player.rs` with its unit tests, `tests/media.rs`; the book; CHANGELOG.
