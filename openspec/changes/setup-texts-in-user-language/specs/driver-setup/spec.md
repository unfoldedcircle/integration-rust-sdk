## MODIFIED Requirements

### Requirement: Messages of the library are translated
The messages the library itself shows in a setup SHALL come from its catalog of
translations: that a value of a page is missing or not valid, with the id of the field, and that
the setup flow failed unexpectedly.

#### Scenario: A flow panics
- **WHEN** a setup flow panics and the user has a German Remote
- **THEN** the error of the setup has a German message

## ADDED Requirements

### Requirement: The texts of a setup are sent in the language of the user
When the language of a setup is known, from the request or else from the Remote, the library
SHALL send each text of a setup page, of the message of a page that asks again, and of the
message of a setup error in that language and in English only. When the language is not known,
all languages SHALL be sent.

#### Scenario: A German Remote
- **WHEN** a setup in `de` shows a page whose texts are in `en`, `de` and `fr`
- **THEN** each text of the page has `de` and `en` only

#### Scenario: The texts of the library
- **WHEN** a setup in `fr_FR` shows a page of the standard setup
- **THEN** each text has `fr_FR` and `en` only, not the other languages of the library

#### Scenario: An unknown language
- **WHEN** a setup starts without a language and the Remote did not report one
- **THEN** each text has all its languages

### Requirement: A text without the language of the user takes the nearest one
A text without the language of the setup SHALL take the same language without a region or in
another region, sent under the code the Remote asked for, or else English only. A text whose
best text is the English one SHALL be sent once, under `en`. A text in neither SHALL keep all its
languages.

#### Scenario: A German Remote in Austria
- **WHEN** a setup in `de_AT` shows a text in `en`, `de` and `fr`
- **THEN** the text has `de_AT` with the German text and `en` with the English one

#### Scenario: An American Remote
- **WHEN** a setup in `en_US` shows a text in `en` and `de`
- **THEN** the text has `en` only
