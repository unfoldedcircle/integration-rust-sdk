# Proposal

## Why

#215: press-and-hold changed in the Integration API after #177 (Integration-API 0.22.0,
core-api#127):

- The remote-entity feature that enables the mode is now `press_and_hold`, not `stop_send`; the
  `stop_send` command keeps its name. `uc_api` v0.26.0 renamed `IntgRemoteFeature::StopSend` to
  `PressAndHold`. The library still announces `stop_send`.
- The media-player entity gets the same mode (`uc_api` v0.27.0: `MediaPlayerFeature::PressAndHold`,
  `MediaPlayerCommand::StopSend`). TVs, receivers and streaming boxes have their own functions for
  a held key: a volume ramp, a cursor that moves on, a context menu on a long press of enter.
  remote-ui#133 sends it.
- `stop_send` now always names the released `command`.

## What Changes

- `uc_api` v0.24.0 to v0.27.0. A remote entity with press-and-hold announces `press_and_hold`.
  A Remote with the renamed feature also takes `stop_send` from a driver; an older one drops the
  unknown `press_and_hold` and sends the normal repeat mode, which the handler gets as `Send`s.
- `MediaPlayer::entity(..).with_press_and_hold()` and `MediaPlayerFeature::PressAndHold`. The
  handler gets a held button as one `MediaPlayerCommand::Hold { command }` and one
  `MediaPlayerCommand::Release { command, reason }`, with the held command typed, such as
  `CursorUp` or `Simple("ZOOM")`.
- The hold tracking of the remote entity is reused: the first request with `press: true` starts
  the hold, the following ones keep it alive, and the same stop conditions end it.
- Held media-player commands: commands without parameters and simple commands, not `on`, `off`,
  `toggle`. A media-player `stop_send` while nothing is held is answered `OK` by the library;
  the media player has no repeat that could still run.
- The remote entity still takes a `stop_send` without `command`, as a Remote sent it before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: the feature name of press-and-hold; press-and-hold for media players.

## Impact

- API: additive (`with_press_and_hold` and the feature of the media player, `MediaPlayerCommand::Hold`
  and `Release`). The wire name of the remote's feature changes before the first release.
- Behaviour: a driver built with this version gets the normal repeat mode on a Remote before the
  rename.
- `uc_api` v0.25.0 also allows a custom action for the HOME button of a web view. The library's
  web view still refuses it; that is a change of its own.
- Code: `Cargo.toml`, `engine/core.rs` (holds of media players), `entity/remote.rs`,
  `entity/media_player.rs`; tests in these files and `tests/press_and_hold.rs`; the example
  `long_command`; the entities chapter of the book; CHANGELOG.
