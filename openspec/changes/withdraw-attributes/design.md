# Design

## Context

Current state, measured against 672ca83:

- `LightUpdate` (`crates/ucr-integration/src/entity/light.rs:107-113`), `CoverUpdate`
  (`entity/cover.rs:124-127`), `ClimateUpdate` (`entity/climate.rs:166-170`) and `SelectUpdate`
  (`entity/select.rs:52-56`) hold each attribute as an `Option`: set or not in the update.
- `SensorUpdate` and `NumberUpdate` hold the value as `Option<Option<_>>`; `no_value` sets
  `Some(None)`, which becomes `null` (`entity/sensor.rs:204`, `entity/number.rs:217`).
- `MediaPlayerUpdate` is a map of attributes; its private `clear` inserts `null`
  (`entity/media_player.rs:419`).
- The engine stores what an update sends, `null` included, and sends only what changed
  (`engine/core.rs:799-822`). No change is needed there.

## Goals / Non-Goals

**Goals:** every attribute of a typed update that a device can stop giving can be withdrawn.

**Non-Goals**, the other points of #223:

- A media attribute alone, such as the title: `clear_media` followed by what the device gives
  does it, because only what changed is sent.
- Tilt features and commands of a cover: `uc_api` has none yet (its tilt features are commented
  out).
- Whole numbers sent as `21.0`: a JSON number has the same value either way.
- Limits of the Integration API: both temperature limits of a climate entity are set together
  and its step is at least 0.1; a profile name of a voice assistant has 1 to 50 characters; a
  button always has the feature `press`.
- The same result for the driver: the defaults of `repeat`, `hold` and `cycle` are those of Home
  Assistant; a media position and duration in whole seconds lose only a fraction the Remote does
  not show; code 501 for an unknown command is the library's specified answer.
- `play_media_action` as the parameter of `play_media`: it appears in no version of the
  Integration API, and the Remote's UI has sent `action` since it plays media.

## Decisions

- **One method per attribute, not a generic `clear(Attribute)`.** The methods name what they
  withdraw, next to the setters, and need no public attribute enum (ADR 0003). Alternative: a
  `clear` per kind that takes an attribute. Rejected: it needs one public enum per kind, or the
  enums of `uc_api` in the public API.
- **Names: `no_*`, and `clear_*` on the media player,** as the existing `no_value` and
  `clear_media` of those kinds.
- **`no_color` withdraws hue and saturation together:** they describe one colour, and a device
  withdraws both.
- **`Option<Option<_>>` as for the sensor:** `Some(None)` sends `null`. The last call wins.
- **The tilt position before the API supports tilt.** The Integration API documents the attribute
  `tilt_position`, 0 to 100, as planned, and `uc_api` has `CoverAttribute::TiltPosition`. The
  Home Assistant driver sends it today, and the maintainers want to test it on a Remote.
  Alternative: leave it out until tilt is released. Rejected for that reason. The rustdoc says
  that a Remote may not show it yet.

## Risks / Trade-offs

- [The Remote shows `null` differently from an attribute it never got] → `null` already means
  "no value" for the sensor, number and media attributes.

## Migration Plan

Nothing to do for drivers. Verified with unit tests of every update.
