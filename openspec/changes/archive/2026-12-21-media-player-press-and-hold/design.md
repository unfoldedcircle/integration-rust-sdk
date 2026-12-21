# Design

## Context

- `Core::press_and_hold` (`crates/ucr-integration/src/engine/core.rs:1863`) runs for a remote
  entity with the feature `stop_send` (`core.rs:1701`). It starts a hold at `send_cmd` with
  `press: true` and a `command`, keyed by the lane of the entity, answers the keep-alives itself,
  and ends the hold at a `stop_send` without a command or with the held one. Any other command of
  the lane ends a hold (`Replaced`).
- The hold reaches the handler through `EntityKind::held(command, release)`
  (`crates/ucr-integration/src/entity/mod.rs:102`), which only `Remote` implements
  (`entity/remote.rs:363`). The lane (`entity/worker.rs`) is not specific to an entity type.
- The media player parses every command id without a match in `uc_api::MediaPlayerCommand` as
  `Simple` (`entity/media_player.rs:913`).

## Goals / Non-Goals

**Goals:** the renamed feature; press-and-hold for the media player with the lane and the stop
conditions of the remote entity; a typed held command.

**Non-Goals:** a repeat in the library for a driver without press-and-hold; the HOME button of
the web view (`uc_api` v0.25.0).

## Decisions

- **One hold path in the core, two ways in.** The core asks the kind of the entity for the name
  of a held button: the remote's `send_cmd` with `press: true` holds its `command`; the media
  player's command with `press: true` as its only parameter holds its `cmd_id`, if the command
  can be held. The rest (keep-alive, timer, lane, stop conditions, `Replaced`) is shared.
- **Which media-player commands can be held:** a simple command, or a command of the API that
  needs no parameter, except `on`, `off`, `toggle` and `stop_send`. A `press: true` with other
  parameters, or for a command that cannot be held, is passed on as a normal command; the
  parser ignores `press`. A helper in `media_player.rs` decides, so the core does not list
  media-player commands.
- **Typed held command:** `MediaPlayerCommand::Hold { command: Box<MediaPlayerCommand> }` and
  `Release { command: Box<MediaPlayerCommand>, reason: ReleaseReason }`. The driver matches the
  same variants as for a tap. The remote keeps names, which is what its `Send` carries.
  `Box` because the enum is recursive.
- **A media-player `stop_send` without a matching hold is answered `OK` and ends nothing.**
  The remote passes it on as `Stop`, for the repeats of a `Send` the driver may still run; a
  media player has no such repeats, so a `Stop` would be one more variant every driver answers
  with `Ok`. `stop_send` for a media player without the feature reaches the parser and is
  `NotImplemented`.
- **The remote's `stop_send` without `command` still releases the held button,** as before: the
  specification now always names it, but Remotes in the field did not.
- **The feature name follows the model:** `IntgRemoteFeature::PressAndHold`, serialized
  `press_and_hold`. No `stop_send` fallback: on a Remote before the rename the handler gets the
  normal repeat mode (`Send` with `repeat`), which every handler takes already.

## Risks / Trade-offs

- A media player with press-and-hold on a Remote whose UI does not send the mode yet gets taps
  and repeats as before; nothing changes for it.
- A held button on a media player owns the lane of its device, as on the remote entity: a
  command of another entity of the device ends it (`Replaced`).
