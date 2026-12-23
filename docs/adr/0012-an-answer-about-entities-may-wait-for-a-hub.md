# ADR 0012 — An answer about entities may wait for a hub; the registry stays its only source

|                |                                      |
| -------------- | ------------------------------------ |
| **Status**     | Accepted                             |
| **Supersedes** | — (none)                             |
| **Date**       | 2026-12-23                           |
| **Deciders**   | integration-rust-sdk maintainers     |
| **Related**    | change `hub-devices`, issues #230, #229, #18; ADR 0002, 0005 |

## Context

ADR 0005 gives the library one registry of entities and lets it answer a Remote from it, without
asking the driver. That fits a device whose entities are known when the driver is set up.

The entities of a hub are known only after the driver has connected to it, and the connection is
closed while no Remote is awake. A Remote asks for the entities and their states right after it
connects or wakes up, before the driver has connected again. An answer at once is an empty list
after a start, and the states of before the standby after a wake. After a standby the Remote does
not ask again.

Two other ways were asked for before. Passing the requests of a Remote on to the driver was
declined in #18: each driver would handle several Remotes, standby and time limits. Holding
`get_entity_states` while any device connects was declined there too, for drivers of a single
device.

## Decision

**The registry stays the only source of an answer.** A driver never answers a request about
entities itself, and keeps no second list. It gives the library the entities of a hub, as a list
in one step or one by one.

**The library knows whether a hub is loaded**: from the full list of the driver until the
connection it was read over ends. The driver does not track this.

**An answer about entities may wait for a hub that a Remote uses and that is loading**, and for a
refresh the driver set for a hub. The wait has a limit well below the time the Remote waits. After
it the library answers with what the registry has, and what comes later is sent as events. Only
the answer waits: the engine goes on, as ADR 0002 demands.

**No entities is not an empty list.** While a hub was never loaded and the driver has no entity,
the answer is an error, not a list without entries.

This is for hubs only. A device that is not a hub is never waited for.

Alternatives considered:

- **The driver answers the requests.** Rejected: a slow hub lets every request time out, and each
  driver compares, delivers and replays after standby itself, which ADR 0005 took away.
- **A function of the driver decides whether the entities are current.** Rejected as the rule: for
  the wake it would be the same wait in every driver. Kept as an option for a hub that has to be
  read again.
- **Answer at once and correct with events.** Rejected: after a wake the Remote shows old states
  until the events come, and after a start it takes an empty list as the truth.

## Consequences

**Positive**

- A hub driver connects, gives its list and reports changes. It writes nothing for the requests
  of a Remote, for several Remotes or for standby.
- After a wake a Remote gets one answer with current states, and after a start no empty list.

**Negative / costs**

- An answer about entities can take seconds, for a driver with a hub.
- The engine keeps requests that wait, with a timer each. Their number per Remote is bounded.
- "Loaded" follows what the driver reports about its connection. A driver that reports nothing
  and closes its connection without a supervisor can give one old answer after a suspend.
- A hub is connected while any Remote is awake, also one that uses none of its entities.
