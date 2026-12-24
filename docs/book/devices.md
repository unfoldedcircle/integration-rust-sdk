# Devices and their connections

Most drivers talk to a device: a TV, a receiver, a hub. The entities of the driver depend on the connection to it. This
chapter shows how to group entities by device, when to connect, how to report the connection, and how to keep the
list of configured devices.

The examples:

- [device](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/device.rs):
  a device with two entities, connected by hand while a Remote uses it.
- [supervisor](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/supervisor.rs):
  the same with a `Supervisor`, for a device that cannot be reached at first.
- [ws_device](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/ws_device.rs):
  a device reached over WebSocket, kept connected by a supervisor.
- [devices](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/devices.rs):
  several devices from a `DeviceStore`, which the setup fills.
- [hub](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/examples/hub.rs):
  a hub, whose entities are known only after the driver has connected. See [Hubs](hubs.md).

## What a device is

A device is a group of entities in the library. The Remote doesn't see it: the Integration API knows only entities, and
one device state for the whole driver. A device is how the driver tells the library which entities share one
connection. The library then:

- shows all entities of the device as unavailable while the device can't be reached;
- tells the driver whether a Remote uses the device ([`wanted`](#when-to-connect));
- runs the commands for the entities of the device one at a time, in the order they arrived.

The device state of the driver (`IntegrationHandle::set_device_state`) is not the connection of a device. It is
`Connected` from the start and changes only with `set_device_state`, see [Device state](porting.md#device-state-the-drivers-not-a-devices) and
[ADR 0010](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/docs/adr/0010-the-device-state-is-the-drivers-not-a-devices.md).

An entity can also be added without a device, with `IntegrationHandle::add_entity`; [Entities](entities.md) shows how
to define entities and handle their commands. Use a device when several entities
depend on one connection, or when the driver should connect only while the device is used.

## Adding a device and its entities

`IntegrationHandle::add_device` adds a device with an id and returns a `DeviceHandle`. Add the entities to the handle.
From the example `device`:

```rust
let strip = handle.add_device("power-strip").await?;
for (id, name) in [
    ("switch.outlet-1", "Outlet 1"),
    ("switch.outlet-2", "Outlet 2"),
] {
    let outlet = Switch::entity(id, name).with_attributes(SwitchState::Off);
    let handler = switch as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    strip.add_entity(outlet, handler).await?;
}
tokio::spawn(connection(strip));
```

| Method of `DeviceHandle` | What it does |
| --- | --- |
| `id()` | the id of the device |
| `add_entity(entity, handler)` | adds an entity of the device |
| `add_media_player(entity, handler)` | adds a media player whose media a Remote can browse and search |
| `add_voice_assistant(entity, handler)` | adds a voice assistant |
| `set_connection(connection)` | tells the library whether the driver is connected to the device |
| `wanted()` | whether a Remote uses the device, as a value that can be waited on |
| `remove()` | removes the device and all its entities |

A device id is unique in the driver: a second `add_device` with the same id fails with `Error::DuplicateDevice`. An
entity id is unique in the driver too (`Error::DuplicateEntity`). Handles are cheap to clone and work from any task.
Dropping a handle doesn't remove the device.

After `remove()`, the old handle changes nothing, also when a device with the same id was added since: `add_entity`
fails with `Error::UnknownDevice`, and `set_connection` does nothing.

## When to connect

A device is *wanted* while at least one Remote is connected, is not in standby, has not asked the driver to disconnect,
and is subscribed to at least one entity of the device. A driver that connects only while its device is wanted saves
the battery of the device and of the Remote. A [hub](hubs.md) needs no subscription: it is wanted while such a Remote is
connected, also before it has entities.

`DeviceHandle::wanted()` returns a `Wanted`:

| Method of `Wanted` | What it does |
| --- | --- |
| `get()` | whether the device is wanted now |
| `wait_for(value)` | waits until the device is wanted, or not wanted; returns at once if it is so already |
| `changed()` | waits until the value changes, and returns the new value |
| `woken()` | waits until a Remote starts to use the device |
| `released()` | waits until the device stops being wanted, also when it is wanted again by now |

All four waits fail with `Error::Stopped` when the device was removed or the driver stopped. The example `device`
connects and disconnects with `wait_for`:

```rust
async fn connection(strip: DeviceHandle) -> Result<(), Error> {
    let mut wanted = strip.wanted();
    loop {
        wanted.wait_for(true).await?;
        strip.set_connection(DeviceConnection::Connecting).await?;
        tokio::time::sleep(Duration::from_secs(1)).await;
        strip.set_connection(DeviceConnection::Connected).await?;
        info!("connected to the power strip");

        wanted.wait_for(false).await?;
        strip.set_connection(DeviceConnection::Disconnected).await?;
        info!("disconnected from the power strip: no Remote uses it");
    }
}
```

`changed()` misses a value that changes and changes back before the driver looked: for the driver, the device was
wanted all the time. A connection may still have gone stale meanwhile. That's what `woken()` is for. It fires each time
a Remote starts to use the device:

- a Remote woke up from standby;
- a Remote asked to connect again, also when it used the device already;
- a Remote subscribed to the first entity of the device.

The `connect` that follows the subscription at the start of a session is no second wake. A wake is not lost when
another Remote wants the device already, or when a Remote leaves and comes back before the driver looked. It returns at
once if a wake happened since the last call, or since `wanted()` was called. A new `Wanted` doesn't see the wakes
before it.

Keep the work on each wake short: it comes more often than only after standby.

`released()` is the other half: it fires each time the device stops being wanted, and is not lost when the device is
wanted again before the driver looked. That matters for a driver that runs on the Remote: it is suspended with the
Remote. The system can suspend it before it has read `enter_standby`, and when it goes on, it finds `enter_standby` and
`exit_standby` in its socket at once. For `changed()`, the device was wanted all the time. But the device has likely
closed the connection meanwhile, and the driver's own timers did not count the time of the suspend. A driver that
connects only while its device is wanted closes the connection at each `released()` and connects again. The supervisor
does that.

A clone of `Wanted` remembers on its own what it has seen. To wait for a change and a wake in one `select!`, wait on two
clones. The value and the wakes change in one step, so a clone that sees the device wanted also sees the wake that came
with it:

```rust
let mut wanted = device.wanted();
let mut wakes = wanted.clone();
loop {
    tokio::select! {
        now = wanted.changed() => {
            if now? { /* connect */ } else { /* disconnect */ }
        }
        woken = wakes.woken() => {
            woken?;
            // Read the state of the device again.
        }
    }
}
```

A [supervisor](#the-supervisor) does all this, and tries again when the device can't be reached.

## Connection states

The driver reports the connection with `DeviceHandle::set_connection`. The library derives from it what Remotes see of
the entities, and nothing else:

| `DeviceConnection` | Meaning | The entities |
| --- | --- | --- |
| `Disconnected` | not connected, on purpose: nobody uses the device. A new device is in this state | keep the state they had |
| `Connecting` | the driver connects | stay as they were: unavailable after `Unreachable` or `Unauthorized`, else with their state |
| `Connected` | the driver is connected | show their state |
| `Unreachable` | the driver can't reach the device | are shown as unavailable |
| `Unauthorized` | the device refused the credentials of the driver | are shown as unavailable |

While a device is unavailable, the library keeps the attributes its entities report and shows them when the device is
back. Setting the connection the device has already does nothing.

`Connecting` is optional: a driver can go from `Disconnected` to `Connected` directly. It keeps the states, so a device
that connects at once doesn't make its entities unavailable for a moment each time a Remote wakes up.

An entity can also report `Unavailable` as its own state while its device is connected: for example a zone of a
receiver that is switched off at the mains.

`Unreachable` and `Unauthorized` look the same on a Remote today. They differ in what an error tells: when a command
handler answers `CommandError::ServiceUnavailable` for an entity of such a device, the library sends the text code
`DEVICE_UNREACHABLE` or `DEVICE_UNAUTHORIZED` with it, see [Errors](entities.md#errors).

**A command waits while its device connects.** A button press that wakes a Remote from standby sends its command
before the Remote says it is awake. The library ends the standby, the device becomes wanted, and the driver starts to
connect, but the command would reach the handler before the connection is there. So the library holds a command while
the connection of its device is being made: the driver has reported a connection of the device before, the device is
not `Connected`, and it is `Connecting` while a Remote uses it, or the command woke it. The handler gets the command
once the driver reports another state than `Connecting`, or when the wait has run out, and answers as always. The
later commands of the device wait behind it, in order. A device with a supervisor that was `Connected` when it stopped
being wanted counts as not connected from then on, until the driver reports its connection again: the supervisor closes
that connection and makes a new one, and the command waits for `Connected` or `Unreachable`, not for the `Disconnected`
of the old connection. A device with a supervisor that is `Disconnected` while a Remote uses it is about to connect, and
a command for it waits as well: the supervisor may not have had a turn yet, as when the command arrives together with
`exit_standby`. A voice session of such a device waits only for the end of the released connection, see
[Voice assistants](voice.md#limits).

`IntegrationBuilder::connect_wait` sets the wait: 1.5 seconds by default, since a longer one makes the Remote show a
timeout; zero turns it off. `DeviceHandle::set_connect_wait` sets it for one device, for one that takes longer to
connect after a wake or one that shouldn't wait at all; `None` returns to the builder's value. A change applies to the
commands that arrive after it. A wait over 1.5 seconds still carries out the command once the device connects, while
the Remote may already show a timeout. The wait counts toward `command_timeout`. A device that is `Unreachable`, unless the command woke it, one that is
`Disconnected` without a wake or a supervisor, and a device whose driver never reports a connection, don't hold commands. A driver that reports
`Connecting` must also report how the attempt ended, as the supervisor does: otherwise each command waits the whole
time.

## The supervisor

A `Supervisor` runs the connect function of the driver while the device is wanted, reports the connection of the
device, and tries again when the device can't be reached. The function connects, says that the connection is up, and
stays until the connection is over. From the example `supervisor`:

```rust
async fn connection(
    link: Link,
    attempts: Arc<AtomicU32>,
    temperature: EntityHandle<Sensor>,
) -> Result<(), ConnectError> {
    // "Connecting" takes a moment, and the first two attempts fail.
    tokio::time::sleep(Duration::from_millis(300)).await;
    if attempts.fetch_add(1, Ordering::Relaxed) < 2 {
        return Err(ConnectError::Unreachable("no answer".into()));
    }
    link.connected().await;

    let mut value = 21.0;
    let mut readings = tokio::time::interval(Duration::from_secs(5));
    loop {
        tokio::select! {
            // No Remote uses the thermometer anymore.
            () = link.released() => return Ok(()),
            // A Remote woke up: give it a fresh value at once.
            () = link.woken() => readings.reset_immediately(),
            _ = readings.tick() => {
                value += 0.1;
                temperature.update(SensorUpdate::new().value(value)).await.ok();
            }
        }
    }
}
```

Start it for the device. `run` starts a task of its own and needs a Tokio runtime:

```rust
let attempts = Arc::new(AtomicU32::new(0));
Supervisor::new(&thermometer)
    .run(move |link| connection(link, attempts.clone(), temperature.clone()));
```

The function is called for each attempt. It returns `Ok(())` when it closed the connection or the device did, and an
error when the device can't be reached or refused the credentials:

| `ConnectError` | The supervisor |
| --- | --- |
| `Unreachable(reason)` | reports `Unreachable` and tries again after a delay |
| `Unauthorized(reason)` | reports `Unauthorized` and doesn't try again by itself, only at a wake after the rejection or a `retry` |

Each attempt with refused credentials is a failed login on the device, and some devices block an address after a
number of them. So a wake that came while the refused attempt ran doesn't count, as the `connect` that a Remote sends
right after it woke up. A `retry` during the attempt does: call it when the driver got new credentials.

The `Link` of one connection:

| Method of `Link` | What it does |
| --- | --- |
| `connected()` | tells that the connection is up: the device is `Connected` from now on |
| `released()` | waits until the connection is not needed anymore: no Remote uses the device, the device was removed, or the driver stops. Close the connection and return. Each standby of the last Remote that uses the device releases the connection, also when the Remote woke up before the function looked, as `Wanted::released` |
| `woken()` | waits until a Remote starts to use the device, as `Wanted::woken`. The wake that led to this connection doesn't count |
| `device()` | the `DeviceHandle` |

The function has five seconds to return after `released()` (`Supervisor::release_grace`); then it is ended. Once a
Remote wants the device again, at most 250 milliseconds of it are left: a connection that doesn't close at once is
likely dead, and the Remote waits for the next one. A function that has not called `connected()` yet is ended at once:
it has no connection to close. The supervisor waits until a function it ended has stopped, before it reports the
connection and before it calls the function again: two connect functions of one device never run at a time. A function
that blocks its thread instead of awaiting holds the supervisor up.

A command that arrives after the release, as the button press that wakes the Remote, doesn't reach the released
connection. It waits for the next one, within the connect wait (see "A command waits while its device connects" above). This holds only for a device with a
supervisor: a driver without one may keep its connection over a standby.

What the supervisor reports:

- `Connecting` while an attempt runs;
- `Connected` from `Link::connected` on;
- `Unreachable` after an attempt failed, and while it waits for the next one; `Unauthorized` after the device refused
  the credentials;
- `Disconnected` after the function closed a connection because no Remote uses the device.

The device state of the driver is not touched.

### When it tries again

The first attempt is made at once. Each further attempt waits: half a second, then the delay before times the growth
factor, twice as long by default, up to 30 seconds. Each delay is shortened at random by up to the jitter, a fifth by
default. The delay counts from the start of the attempt that failed, so a connect that took long is not followed by the
full delay as well. After a connection that was up, it counts from its end.

| Setting | Default | What it does |
| --- | --- | --- |
| `policy(policy)` | `RetryPolicy::default()` | the whole retry policy: the delays, the growth factor, the jitter and the stable uptime, see below |
| `backoff(initial, max)` | 500 ms, 30 s | the delay before the second attempt, and the longest delay. Below 50 ms counts as 50 ms |
| `stable_after(uptime)` | 30 s | how long a connection has to be up for the delays to start over when it ends |
| `release_grace(grace)` | 5 s | how long the function has to return after `released()`; 250 ms at most once a Remote wants the device again |

`backoff` and `stable_after` change only their own parameters of the policy set so far; a `policy` set after them
replaces the whole policy. For a growth factor of three, for example:
`Supervisor::new(&tv).policy(RetryPolicy::default().with_factor(3.0)).backoff(initial, max)`.

A connection that was up for `stable_after` is made again at once when it ends. One that ends sooner counts as a failed
attempt: a device that drops each connection after a moment is not tried without a pause. Between the end of an
attempt and the start of the next one there are always at least 50 milliseconds.

When a Remote starts to use the device (it wakes up, or asks to connect, for example), the next attempt is made at once
and the delays start over. An attempt that runs is not interrupted: if a Remote woke the device meanwhile and the
attempt fails, the next one follows at once. A connect function that waits long for a device can also wait on
`Link::woken` and start over itself.

`run` returns a `SupervisorHandle`. Its `retry()` makes the next attempt at once and starts the delays over: for a
driver that has reason to believe the device is back, or that got new credentials. A retry while an attempt runs makes
the attempt after it at once, if one is needed. Dropping the handle doesn't end the supervisor.

Its `set_policy(policy)` replaces the retry policy while the supervisor runs, for a driver whose user changed the delays
in the setup flow. The policy applies from the next time an attempt or a connection ends: whether the connection was
stable, and how long the next delay is. A delay that runs already is kept; call `retry()` as well for the next attempt
at once. The count of failed attempts stays, and a connection that is up is not touched:

```rust,ignore
// After the setup flow saved new delays.
supervisor.set_policy(RetryPolicy::default().with_backoff(config.initial, config.max));
supervisor.retry();
```

The supervisor ends when the device is removed or the driver stops, also while a Remote uses the device. A connect
function that panics counts as a failed attempt, also when it panics in its call, before it returns its future. This needs unwinding: with `panic = "abort"` in the driver's profile, the driver ends instead.

### Retrying without a supervisor

A driver that runs its own connection state machine on `wanted`, `Link::woken` and `set_connection`, for several
connections of one device for example, can retry as the supervisor does with `supervisor::RetryPolicy`. Its `default()`
is the policy of `Supervisor::new`, to read: `initial()`, `max()`, `factor()`, `min_gap()`, `stable_after()` and
`jitter()`.
`delay(failed, sample)` is the delay after `failed` attempts in a row, with `sample` a random number in `0.0..1.0` that
picks the jitter (values outside are taken as the nearest end, `NaN` as `0.0`); `random_delay(failed)` picks the sample
at random, as the supervisor does. `is_stable(uptime)` tells whether a connection counts as stable. No I/O: the driver
keeps the count and the timers, and its devices follow the library when it changes its numbers.

```rust
use ucr_integration::supervisor::RetryPolicy;

let policy = RetryPolicy::default();
failed = if policy.is_stable(uptime) { 0 } else { failed + 1 };
let wait = if failed == 0 { policy.min_gap() } else { policy.random_delay(failed) };
```

The driver can set its own parameters, each one optional. A parameter it does not set keeps the library's default,
and follows it when the library changes it:

| Override | Default | Allowed; beyond it |
| --- | --- | --- |
| `with_backoff(initial, max)` | 500 ms, 30 s | initial from 50 ms, below counts as 50 ms; a max below the initial delay counts as the initial delay |
| `with_factor(factor)` | 2.0 | from 1.0, below counts as 1.0 (every delay the initial one); `NaN` keeps the factor |
| `with_jitter(jitter)` | 0.2 | `0.0..=1.0`, outside counts as the nearest end; `NaN` keeps the jitter |
| `with_stable_after(uptime)` | 30 s | any, zero included |

```rust
use std::time::Duration;
use ucr_integration::supervisor::RetryPolicy;

// 0.5 s, then twice as long, up to 5 s; the jitter and the stable uptime are the library's.
let policy = RetryPolicy::default()
    .with_backoff(Duration::from_millis(500), Duration::from_secs(5))
    .with_factor(2.0);
```

A value out of range is never an error. The 50 ms gap cannot be set: `delay` never returns less, also with a jitter
of 1.0. A delay too long for a `Duration` is the maximum. The same policy can go to a supervisor with
`Supervisor::policy`.

### The connection and the commands

The command handler needs the connection that the connect function made. The example `ws_device` shares it in an
`Arc<Mutex<Option<_>>>`: the connect function puts the client in after `connected()` and takes it out at the end, and
the command handler answers `CommandError::ServiceUnavailable` while there is none. The client of the device doesn't
reconnect by itself there: the supervisor decides when to try again.

## Configured devices

A driver keeps the devices it was set up with in a `config::DeviceStore`: a list in a JSON file in the configuration
directory (`config::config_dir`, the environment variable `UC_CONFIG_HOME`, or the current directory). The
[standard setup flow](setup/standard-flow.md) fills it: the library stores, the driver follows the list.

A stored device implements `DeviceConfig`: `Serialize`, `Deserialize`, `Clone`, `PartialEq`, an `id` and a `name`.
The id identifies the device among the devices of the driver and stays the same when its address changes, such as a
serial number. From the example `devices`:

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Lamp {
    id: String,
    name: String,
    address: String,
    /// How long the lamp takes to switch, in milliseconds. A file of an older version of the
    /// example has none.
    #[serde(default)]
    fade_ms: u32,
}

impl DeviceConfig for Lamp {
    fn id(&self) -> &str {
        &self.id
    }

    fn name(&self) -> &str {
        &self.name
    }
}
```

To read a file of an older version of the driver, give new fields a `#[serde(default)]`.

**A device with several ids**, such as one per protocol, or one whose id can change with a firmware update, also
implements `matches`. It returns `true` for each id the device knows, and the standard flow doesn't add the device a
second time. The default is `self.id() == id`. From
[`tests/device_setup.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/device_setup.rs):

```rust
fn matches(&self, id: &str) -> bool {
    self.id == id || self.aliases.iter().any(|alias| alias == id)
}
```

`DeviceStore::matching(id)` returns the configured device that matches an id.

### Following the list

`DeviceStore::open(file_name)` opens the list; a file that doesn't exist is an empty list. `changes()` follows it.
The first changes are a `DeviceChange::Added` for each device that is configured now, so the devices the driver starts
with and the ones a setup adds later are handled in one place. From the example `devices`, shortened:

```rust
let mut devices: HashMap<String, Running> = HashMap::new();
let mut changes = lamps.changes();
// First the lamps that are stored, then what a setup changes.
while let Some(change) = changes.next().await {
    match change {
        DeviceChange::Added(lamp) => {
            devices.insert(lamp.id.clone(), add(&handle, lamp).await?);
        }
        DeviceChange::Updated { old, new: lamp } => {
            if old.address == lamp.address {
                // The connection stays, the entity gets the name.
                if let Some(running) = devices.get(&lamp.id) {
                    running.switch.redefine(entity(&lamp)).await?;
                }
                continue;
            }
            // A new address: start over with it.
            if let Some(running) = devices.remove(&lamp.id) {
                running.device.remove().await?;
            }
            devices.insert(lamp.id.clone(), add(&handle, lamp).await?);
        }
        DeviceChange::Removed(lamp) => {
            if let Some(running) = devices.remove(&lamp.id) {
                running.device.remove().await?;
            }
        }
        _ => {}
    }
}
```

`add` adds the device, its entity and a supervisor. `DeviceChange` is `non_exhaustive`, so the match needs `_`.

| `DeviceChange` | When |
| --- | --- |
| `Added(device)` | the device is new, or was stored when the driver started |
| `Updated { old, new }` | the device has other values than before: a setup, a restored backup, or the driver's own `update` |
| `Removed(device)` | the device is not configured anymore |

On `Updated`, the device and its entities stay; adding them again fails. Compare `old` and `new`: add new entities,
`redefine` changed ones, `remove` the ones that are gone, and connect again only if what the connection uses changed,
such as the address or the credentials.

`next()` returns removed devices first, then changed and added ones in the order of the list. A reader that is late
gets fewer changes, never wrong ones: a device that was added and removed meanwhile doesn't appear.

**The end of a setup waits for the reader.** A follower has applied the list once it calls `next()` again and there is
no change. The standard setup flow ends a setup that changed the list only then, so a Remote that asks for the entities
when the setup ends finds those of a new device. So handle a change in the loop, as above, before asking for the next
one; work that can come later, such as connecting, may run on another task. A follower that is not read delays the end
of each setup by 5 seconds: drop it. `DeviceStore::settled()` is the same wait, for a setup of the driver's own.

### Reading and changing the list

| Method of `DeviceStore` | What it does |
| --- | --- |
| `all()`, `get(id)`, `contains(id)`, `is_empty()` | read the list |
| `matching(id)` | the configured device that `matches` the id |
| `update(id, change)` | changes the stored device in place, such as an address the driver learned |
| `add_or_update(device)`, `remove(id)`, `clear()`, `replace(devices)` | change the list |
| `changes()` | follows the list |
| `settled()` | waits until each follower has applied the list |

In the standard flow the setup changes the list. The driver uses `update` for what it learns itself: it changes the
device as it is stored at that moment, so new credentials that a setup stored meanwhile are not overwritten with an
older copy, as they would be with `get` and `add_or_update`. The other way round, a setup that configures a device
keeps what the driver stored meanwhile only through `DeviceSetup::merge`, also when it pairs a configured device again,
see the
[setup reference](setup/reference.md).

A change is in the file before the list shows it, and a write that has started completes even if its future is
dropped: the file and the list always agree. A store is cheap to clone; the clones are the same list.

For other settings of the driver, `config::ConfigStore<T>` keeps any value as a JSON file. `store` replaces the file as
a whole, so after a crash the file has the old or the new content. It keeps nothing in memory and doesn't lock: let one
task own it.

## Testing

A device is tested without a Remote and without the device, with the test client of
[Testing a driver](testing.md#the-test-client). Subscribe to an entity of the device to make it wanted, and send
`enter_standby`, `exit_standby`, `connect` or `disconnect` to change that. From
[`tests/devices.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/devices.rs):

```rust
let mut remote = TestRemote::connect(driver.addr).await.unwrap();
subscribe(&mut remote, &["a"]).await;
expect_wanted(&mut wanted, true).await;

remote.send_event("enter_standby", None).await.unwrap();
expect_wanted(&mut wanted, false).await;
remote.send_event("exit_standby", None).await.unwrap();
expect_wanted(&mut wanted, true).await;
```

[`tests/supervisor.rs`](https://github.com/unfoldedcircle/integration-rust-sdk/blob/main/crates/ucr-integration/tests/supervisor.rs)
tests a supervisor with a connect function that reports to the test over a channel. A short `backoff` keeps such tests
fast. Keep the `DeviceStore` of a test in a directory of its own: `DeviceStore::with(ConfigStore::at(path))`.
