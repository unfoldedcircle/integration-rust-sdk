# artwork-images Specification

## Purpose

Lets a driver load, scale and cache the artwork of its media players with a few calls, within limits
that protect the memory and storage of the Remote.

## Requirements

### Requirement: Images are requested at the size the library needs
Before it downloads an image, the library SHALL rewrite the URL to ask for the normal size when a
size rule knows its server. Built-in rules SHALL cover Plex, Jellyfin and Emby, Google's image
servers and YouTube thumbnails, and a rule SHALL only lower a size the URL asks for. A driver SHALL
be able to add rules, which run first, and to turn the built-in ones off.

#### Scenario: A Plex poster
- **WHEN** a driver loads a Plex transcode URL with `width=1000` and `height=1500`
- **THEN** the server receives a request with `width=320` and `height=480`

#### Scenario: A smaller request
- **WHEN** a driver loads a Plex transcode URL with `width=200` and `height=300`
- **THEN** the server receives the URL unchanged

#### Scenario: Built-in rules off
- **WHEN** the driver turned the built-in rules off and loads a Plex transcode URL
- **THEN** the server receives the URL unchanged

### Requirement: A rewritten request falls back to the original
If the rewritten request fails, other than by a timeout or a busy downloader, the library SHALL
load the original URL. The image SHALL keep the name of its original URL or key. The driver's
headers and certificate choice SHALL go with the rewritten request only on the origin of the
original URL.

#### Scenario: The server refuses the size
- **WHEN** the rewritten request is answered with 404 and the original with an image
- **THEN** the driver gets the artwork, and the image is found in the cache by the original URL

#### Scenario: Another origin
- **WHEN** a rule of the driver rewrites a request with a token header to another host
- **THEN** that host receives the request without the token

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
