# Proposal

## Why

#240: the Integration API asks a driver to return the texts of its setup pages and its
`error_message` in the `language` of `setup_driver`, and allows `en` as a fallback, "instead of
every language it supports". The library gives a flow that language (`SetupContext::language`),
but its pages always go out in every language: a text of a catalog has them all, and so do the
texts of the library itself, such as those of the standard setup. With the 15 languages of the
library, each label is sent in all of them. A flow cannot fix this itself: it would have to
filter each text, and does not reach the texts of the library.

## What Changes

- The engine reduces each text of a setup page, of the message of a page that asks again, and
  of the message of a setup error to the language of the user and English when it sends them.
- The language is the one of the setup request, or else the one the Remote reported, as
  `SetupContext::language` has it.
- A text without the language takes the same language without a region, in the region of the
  same name, or in another region (`de`, `de_DE`, then any `de_…` for `de_AT`), sent under the
  code the Remote asked for, so that the Remote finds it. Without that, English only. A text in
  neither keeps all its languages.
- English stays next to the user's language, as the fallback the API allows. When the best text
  is the English one, as for `en_US`, it is sent once, under `en`.
- If the language is not known, all languages are sent, as today. The intro page of the metadata
  is read before a setup and keeps all languages.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `driver-setup`: the texts of a setup are sent in the language of the user and English.

## Impact

- API: no change. No new dependency.
- Behaviour: setup messages are smaller; a page shows the same text as before.
- Code: `src/text.rs`, `src/setup/form.rs`, `src/engine/core.rs` with their tests;
  `tests/device_setup.rs`; rustdoc of `SetupContext::language`; the book; CHANGELOG.
