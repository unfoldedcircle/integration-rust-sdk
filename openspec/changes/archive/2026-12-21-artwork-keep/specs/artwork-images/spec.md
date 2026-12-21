## ADDED Requirements

### Requirement: Artwork can be kept until the driver removes it
A driver SHALL be able to keep an image under its key: the library SHALL load it at once, replace
an image of that key with it, never remove it to make room, keep it over a restart, and use it for
an artwork source with that key. Kept images SHALL have a limit of their own; an image that does
not fit SHALL fail and change nothing.

#### Scenario: A banner from a server that stops
- **WHEN** a driver keeps an image under a key, and the cache then needs room for other images
- **THEN** a Remote still gets the kept image, also after a restart

#### Scenario: A new image under the same key
- **WHEN** a driver keeps a second image under a key
- **THEN** Remotes get the second image in all sizes

#### Scenario: The kept images are full
- **WHEN** a driver keeps an image that does not fit in the limit of kept images
- **THEN** it gets an error, and the image kept before under that key is still served

### Requirement: Artwork of one key can be removed
A driver SHALL be able to remove the image of one key in a scope, kept or cached, in all sizes.
`clear` SHALL remove the kept images of its scope as well.

#### Scenario: An app is removed
- **WHEN** a driver removes the key of a kept image
- **THEN** the image is no longer found by its key, and the other images stay
