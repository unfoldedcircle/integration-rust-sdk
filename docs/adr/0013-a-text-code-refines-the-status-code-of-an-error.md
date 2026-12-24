# ADR 0013 — A text code refines the status code of an error; the list is the Integration API's

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-23                           |
| **Deciders**   | integration-rust-sdk maintainers     |
| **Related**    | change `hub-devices`, issue #230; ADR 0003 |

## Context

An error response of the Integration API has a status code, as in HTTP, and an error object with
a text `code` and a `message`. The API has no list of text codes. The library sent a handful of
them as string literals, one per status code, and the Remote acts on the status code alone.

A status code is too coarse to tell a user what to do. 503 can mean that a hub is still loading,
that it is switched off, or that it refused the password. A client can only say so in the language
of the user if the reason is a code and not an English message.

## Decision

**The status code is the contract, the text code refines it.** Every text code belongs to exactly
one status code and is never sent with another. A client that does not know a text code acts on
the status code. So a new text code never breaks a client.

**The names are defined in the Integration API**, as an extensible list. The library sends only
codes of that list. A code the library needs first is proposed for the API in the same change.

**Naming.** Upper snake case. The generic code of a status is named after the status:
`SERVICE_UNAVAILABLE` for 503. A finer code names what is concerned and its condition, in this
order: `DEVICE_UNREACHABLE`, `ENTITIES_LOADING`. A code says what is the case, not what the client
should do.

**In the library the codes are one typed, non-exhaustive enum** (`ErrorCode`), which knows the
status code of each. A driver never passes a code as a string: it returns a typed error, and the
library takes the code from it.

**The library names the reason it knows.** Where it knows more than the generic code, from the
connection of a device or the state of a hub, it sends the finer code. A code that a driver named
itself is sent as it is.

Setup errors and voice errors keep the lists the Integration API defines for them.

Alternatives considered:

- **Free strings from drivers.** Rejected: every driver invents names, a typo is a new code, and a
  client cannot translate what it cannot list.
- **More status codes instead.** Rejected: clients map the known ones, and an unknown status code
  becomes an internal error in the Remote.
- **A list in the library only.** Rejected: clients are written against the API, not against this
  library.

## Consequences

**Positive**

- A client can show the reason of an error in the language of the user.
- Status and text code cannot disagree, and old clients see what they saw before.
- One place lists every code the library can send.

**Negative / costs**

- A new code needs a change of the Integration API as well as of the library.
- The enum grows with the API. It is non-exhaustive, so a driver that matches on it needs a
  wildcard arm.
