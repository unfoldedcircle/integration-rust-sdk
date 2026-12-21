# Proposal

## Why

Integration-API 0.21.0 (core-api 96d6a37, `uc_api` v0.25.0) lets a web view give the HOME button
another action: a page that handles HOME itself, for example with the key `BrowserHome`. HOME
closes the web view and shows the home screen by default, now the function `home`; a long press
of HOME always does, whatever its action. `pass` is not allowed for HOME. `POWER` and `VOICE`
keep their fixed function. Remote firmware 2.15.0 and newer supports it. The library still
refuses any action for HOME.

## What Changes

- `with_button(PhysicalButton::Home, action)` is accepted for every action but `Pass`.
- `WebviewFunction::Home` (`home`) and `WebviewKey::BrowserHome`.
- The check of a web view refuses `Pass` for HOME, and still refuses `Power` and `Voice`.
- The rustdoc says that an older Remote ignores a web view entity with HOME, the `home`
  function or the `BrowserHome` key.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `entity-kinds`: the HOME button of a web view can have an action.

## Impact

- API: additive (two enum variants of `#[non_exhaustive]` enums).
- Behaviour: a definition with an action for HOME other than `Pass` is no longer refused.
- Code: `src/entity/webview.rs` with its tests; CHANGELOG.
