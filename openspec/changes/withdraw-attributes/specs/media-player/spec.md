## ADDED Requirements

### Requirement: The other attributes of a media player can be cleared
A media player update SHALL be able to clear the volume, whether it is muted, the repeat mode,
whether it shuffles, the source and the list of sources, and the sound mode and the list of
sound modes, each on its own and sent as `null`.

#### Scenario: A player without a source
- **WHEN** a driver reports a media player update with the source cleared
- **THEN** the `entity_change` has `source` `null`
