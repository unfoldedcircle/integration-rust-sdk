## MODIFIED Requirements

### Requirement: Media items are sent within the limits of the API
The driver SHALL send a media item only with a title and an id within the limit of the Remote. It
SHALL cut a title, subtitle, artist or album over 255 characters to 255, leave out a class or
type over 255 characters, a thumbnail over 32768 characters and an empty optional text, and log
a warning for each item it changes or leaves out. Lengths count characters.

#### Scenario: A thumbnail that is too large
- **WHEN** a browser returns an item with a thumbnail of 1 MB
- **THEN** the item is sent without the thumbnail and a warning is logged

#### Scenario: A child without a title
- **WHEN** a browser returns a child item with an empty title
- **THEN** the answer has the other children only

### Requirement: An answer that cannot be sent fails
When the browsed item itself has no title or an id over the limit of the Remote, the driver SHALL
answer the request with code 500.

#### Scenario: The browsed item has no title
- **WHEN** a browser returns a browsed item with an empty title
- **THEN** the Remote receives `result` with code 500

## ADDED Requirements

### Requirement: The limit of a media id depends on the Remote
The id of a media item SHALL have at most 2048 characters for a Remote that reports API version
0.62.1 or newer, and at most 255 for a Remote that reports an older version or none.

#### Scenario: A long id for a newer Remote
- **WHEN** a Remote with API version 0.62.1 browses and a child has an id of 465 characters
- **THEN** the answer has that child

#### Scenario: A long id for an older Remote
- **WHEN** a Remote with API version 0.62.0 browses and a child has an id of 465 characters
- **THEN** the answer has the other children only, and a warning is logged
