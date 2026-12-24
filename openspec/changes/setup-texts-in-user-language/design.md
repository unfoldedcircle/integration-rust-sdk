# Design

## Context

Current state, measured against 8185038:

- The engine keeps the language of a setup only in the `SetupRequest` it gives the flow
  (`crates/ucr-integration/src/engine/core.rs:1418`).
- It turns a page into the wire types with `to_wire` and sends it in `setup_page`, with the
  message of a page that asks again (`src/engine/core.rs:1468`), and the message of a setup error
  in `setup_finished` (`src/engine/core.rs:1546`). These three are all the texts of a setup.
- The wire types carry texts as `HashMap<String, String>`: the title of a page, the label of a
  setting, the unit of a number, the label of a dropdown item, the value of a label field, and
  the title and two messages of a confirmation (`uc_api::model::settings`).
- The Remote picks the entry for the language of its UI, then `en`, then any entry
  (`integration-api/UCR-integration-asyncapi.yaml`, `error_message`).

## Goals / Non-Goals

**Goals:** a setup sends each text in the language of the user and English, also the texts of
the library, without work in the flow.

**Non-Goals:** the intro page of the metadata, which the Remote reads before a setup; a filter in
`Text` or the catalogs, which a flow still uses in all languages; a change of `SetupContext`.

## Decisions

- **The engine reduces the texts when it sends them.** It is the one place that sends setup
  texts and knows the language. The setup keeps its language from the request. Alternative: in
  the flow's task, when a page is made. Rejected: the error message and the message of an older
  Remote's page are made in the engine.
- **The wire types are walked, not the JSON.** A JSON object with two-letter keys and string
  values is not always a text: a field id such as `id` has two letters.
- **The best text goes under the code the Remote asked for.** A Remote that looks up `de_AT` and
  finds only `de_DE` falls back to English; under `de_AT` it shows the German text.
- **The region of the same name comes first** (`de_DE` before `de_CH`), then the codes in order,
  so the choice does not depend on the order of a map.
- **English stays** as the fallback the API allows. When the best text is the English one, it is
  sent once, under `en`, which every Remote falls back to: the testing crate's `TestRemote`
  reports `en_US` and reads `en`, and an English text is not sent twice.

## Risks / Trade-offs

- [A Remote that shows a stored `error_message` later in another UI language] → it shows the
  English text, as the API intends with the fallback.
- [The language of the Remote is not known yet when the first setup starts] → all languages, as
  before.

## Migration Plan

Nothing to do for drivers. Verified with unit tests of the choice of a text, an engine test of
every kind of text, and the end-to-end tests of the standard setup.
