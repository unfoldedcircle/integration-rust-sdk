# Proposal

## Why

#223, item 1, from the port of the Home Assistant driver: Home Assistant stops giving an
attribute when it no longer applies, such as the brightness of a light that is off, or the hue
and saturation of a light that shows a colour temperature. The library keeps the latest value of
every attribute (ADR 0005), and the typed updates of the light, cover, climate, select and most
attributes of the media player can only set a value. A value the device withdrew is reported
forever, in `get_entity_states` too. Only the sensor and number (`no_value`) and the media of a
media player (`clear_media`, `clear_position`, `clear_duration`) can send `null`.

## What Changes

- New methods that withdraw an attribute: the update sends `null`, and the Remote no longer shows
  a value.
  - `LightUpdate::no_brightness`, `no_color` (hue and saturation), `no_color_temperature`
  - `CoverUpdate::no_position`
  - `ClimateUpdate::no_current_temperature`, `no_target_temperature`
  - `SelectUpdate::no_current_option`, `no_options`
  - `MediaPlayerUpdate::clear_volume`, `clear_muted`, `clear_repeat`, `clear_shuffle`,
    `clear_source`, `clear_source_list`, `clear_sound_mode`, `clear_sound_mode_list`
- What is set last in an update wins, as for `clear_media`.
- #223, item 2: `CoverUpdate::tilt_position` and `no_tilt_position` report the tilt position of
  a cover, 0 to 100, so that a driver can send it and a Remote can be tested with it. Tilt
  features and commands stay out.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: typed updates can withdraw attributes; a cover reports its tilt position.
- `media-player`: the attributes outside the media can be cleared one by one.

## Impact

- API: new methods on five update builders, two of them for the tilt position. No change of existing methods, no new dependency.
- Code: `src/entity/{light,cover,climate,select,media_player}.rs` with their tests; the book;
  CHANGELOG.
