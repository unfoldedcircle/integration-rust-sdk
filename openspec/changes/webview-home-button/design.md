# Design

## Context

- `Webview::validate` refuses `PhysicalButton::Home`, `Power` and `Voice` as "a button with a
  fixed function" (`crates/ucr-integration/src/entity/webview.rs:759`).
- `WebviewFunction` and `WebviewKey` are the library's own copies of the API names
  (`webview.rs:363`, `webview.rs:392`), serialized as the API names them.
- The Integration API: "an older Remote ignores a web view entity with `HOME`, the `home`
  function or the `BrowserHome` key". The Remote's firmware version reaches the library with
  `get_version`, per Remote.

## Goals / Non-Goals

**Goals:** a driver can give HOME an action, as the Integration API allows; the check refuses what
a Remote refuses.

**Non-Goals:** removing HOME, `home` or `BrowserHome` from the definition for a Remote before
firmware 2.15.0. The library would change a definition per Remote, and the version may not be
known yet when the Remote asks for the entities. The driver decides, as it does for other
features of newer firmware.

## Decisions

- **The check follows the API:** HOME with `Pass` is refused with its own reason ("pass is not
  allowed for HOME"); `Power` and `Voice` stay "a button with a fixed function".
- **No version check in the library:** the rustdoc of `with_button`, `WebviewFunction::Home` and
  `WebviewKey::BrowserHome` names firmware 2.15.0 and what an older Remote does.

## Risks / Trade-offs

- A driver that sets HOME for every Remote loses the web view entity on Remotes before firmware
  2.15.0. Documented where the driver sets it.
