## ADDED Requirements

### Requirement: The media information of a player can be replaced
A media player update SHALL be able to replace the media information: what the update gives of
the title, artist, album, playlist, media id and type, duration, position and its time SHALL be
sent, and the rest of them SHALL be sent as `null`, whatever the order of the calls. A position
without its time SHALL keep the time of receipt rule; without a position, the position and its
time SHALL be sent as `null`. The images SHALL not be changed.

#### Scenario: The next track has no artist
- **WHEN** the driver replaces the media with a title and a new position, while the player has an artist and an image
- **THEN** the `entity_change` has the title, the position with the time of receipt, and `null` for the artist, and no image

#### Scenario: The same media again
- **WHEN** the driver replaces the media with the same values again
- **THEN** nothing is sent
