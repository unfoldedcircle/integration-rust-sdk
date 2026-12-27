//! Capabilities `hub-devices`, `error-codes` and `remote-information`, and the lists of
//! `entity-registry`.

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::Driver;
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};
use ucr_integration::entity::{
    CommandError, EntityHandle, Sensor, Switch, SwitchCommand, SwitchState,
};
use ucr_integration::hub::{EntityList, HubHandle, RefreshError, RefreshRequest};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DeviceConnection, Error, ErrorCode, Subscribed};
use ucr_integration_testing::TestRemote;

const SOON: Duration = Duration::from_secs(2);
/// The refresh wait of the tests that run into it.
const WAIT: Duration = Duration::from_millis(300);

/// What the simulated hub does when the driver connects to it.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// It answers, and the driver reads its lamps.
    Up,
    /// It answers, but the driver never gets its lamps.
    Silent,
    /// It does not answer.
    Down,
    /// It refuses the credentials.
    Locked,
}

/// A simulated hub: lamps that are on or off.
#[derive(Clone)]
struct World {
    lamps: Arc<Mutex<BTreeMap<String, bool>>>,
    mode: Arc<Mutex<Mode>>,
    /// How long reading the lamps takes.
    reading: Arc<Mutex<Duration>>,
    /// How often a command reached a handler.
    commands: Arc<AtomicUsize>,
}

impl World {
    fn new(lamps: &[&str]) -> Self {
        let lamps = lamps.iter().map(|id| ((*id).to_owned(), false));
        Self {
            lamps: Arc::new(Mutex::new(lamps.collect())),
            mode: Arc::new(Mutex::new(Mode::Up)),
            reading: Arc::new(Mutex::new(Duration::ZERO)),
            commands: Arc::default(),
        }
    }

    fn set(&self, lamp: &str, on: bool) {
        self.lamps.lock().unwrap().insert(lamp.to_owned(), on);
    }

    fn mode(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    fn reading(&self, time: Duration) {
        *self.reading.lock().unwrap() = time;
    }

    /// The full list of the hub, as the driver gives it at each connection.
    async fn load(&self, hub: &HubHandle) -> Result<(), Error> {
        self.list(hub, None)?.replace_all().await
    }

    /// The lamps `ids` only, as a driver that reads what the Remotes use gives them.
    async fn load_part(&self, hub: &HubHandle, ids: &[&str]) -> Result<(), Error> {
        let list = self.list(hub, Some(ids))?;
        list.replace(ids.iter().map(|id| (*id).to_owned())).await
    }

    /// A list of the lamps, or of those with the ids `only`.
    fn list(&self, hub: &HubHandle, only: Option<&[&str]>) -> Result<EntityList, Error> {
        let lamps = self.lamps.lock().unwrap().clone();
        let mut list = hub.entity_list();
        let lamps = lamps
            .into_iter()
            .filter(|(id, _)| only.is_none_or(|ids| ids.contains(&id.as_str())));
        for (id, on) in lamps {
            let state = if on {
                SwitchState::On
            } else {
                SwitchState::Off
            };
            let lamp = Switch::entity(id.clone(), id).with_attributes(state);
            let commands = self.commands.clone();
            list.put(lamp, move |_: EntityHandle<Switch>, _: SwitchCommand| {
                commands.fetch_add(1, Ordering::Relaxed);
                async { Ok::<(), CommandError>(()) }
            })?;
        }
        Ok(list)
    }
}

type Reports = mpsc::UnboundedReceiver<&'static str>;

/// One connection to the simulated hub.
async fn connection(
    link: Link,
    hub: HubHandle,
    world: World,
    report: mpsc::UnboundedSender<&'static str>,
) -> Result<(), ConnectError> {
    let mode = *world.mode.lock().unwrap();
    match mode {
        Mode::Down => return Err(ConnectError::Unreachable("no answer".into())),
        Mode::Locked => return Err(ConnectError::Unauthorized("wrong key".into())),
        Mode::Up | Mode::Silent => {}
    }
    link.connected().await;
    if mode == Mode::Up {
        let reading = *world.reading.lock().unwrap();
        tokio::time::sleep(reading).await;
        world.load(&hub).await.ok();
        let _ = report.send("loaded");
    }
    link.released().await;
    let _ = report.send("closed");
    Ok(())
}

/// A driver with the hub `home`, kept connected by a supervisor.
async fn hub_driver(world: &World, wait: Duration) -> (Driver, HubHandle, Reports) {
    let driver = Driver::start_with(|builder| builder.refresh_wait(wait)).await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let (report, reports) = mpsc::unbounded_channel();
    let (of, world) = (hub.clone(), world.clone());
    Supervisor::new(hub.device())
        .backoff(Duration::from_millis(50), Duration::from_millis(50))
        .run(move |link| connection(link, of.clone(), world.clone(), report.clone()));
    (driver, hub, reports)
}

async fn next(reports: &mut Reports) -> &'static str {
    let report = tokio::time::timeout(SOON, reports.recv()).await;
    report
        .expect("a report in time")
        .expect("a connect function")
}

async fn subscribe(remote: &mut TestRemote, ids: &[&str]) {
    let ids = json!({ "entity_ids": ids });
    let response = remote.request("subscribe_events", Some(ids)).await.unwrap();
    assert_eq!(response["code"], 200);
    settle(remote).await;
}

/// Waits until the driver has taken what the Remote told about itself, such as the entity
/// types it knows. The test client answers those requests while it waits for a response, so
/// a further request and its response come after them.
async fn settle(remote: &mut TestRemote) {
    for _ in 0..2 {
        remote.request("get_driver_version", None).await.unwrap();
    }
}

/// The ids in an `available_entities` response.
fn ids(response: &Value) -> Vec<&str> {
    let entities = response["msg_data"]["available_entities"].as_array();
    let entities = entities.unwrap_or_else(|| panic!("a list of entities: {response}"));
    let ids = entities.iter().map(|e| e["entity_id"].as_str().unwrap());
    ids.collect()
}

/// The states in an `entity_states` response, by entity id.
fn states(response: &Value) -> BTreeMap<&str, &str> {
    let states = response["msg_data"].as_array();
    let states = states.unwrap_or_else(|| panic!("a list of states: {response}"));
    let states = states.iter().filter_map(|s| {
        let state = s["attributes"]["state"].as_str()?;
        Some((s["entity_id"].as_str()?, state))
    });
    states.collect()
}

/// The status code and the text code of an error response.
fn error(response: &Value) -> (u64, &str) {
    assert_eq!(response["msg"], "result", "{response}");
    let code = response["msg_data"]["code"].as_str().unwrap_or_default();
    (response["code"].as_u64().unwrap(), code)
}

#[tokio::test]
async fn a_hub_connects_without_entities_and_the_first_answer_has_them() {
    let world = World::new(&["lamp.hall", "lamp.kitchen"]);
    world.reading(Duration::from_millis(100));
    let (driver, hub, mut reports) = hub_driver(&world, Duration::from_secs(5)).await;
    let mut wanted = hub.device().wanted();
    assert!(!wanted.get());

    // No entity and no subscription: the Remote alone makes the hub wanted.
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    tokio::time::timeout(SOON, wanted.wait_for(true))
        .await
        .unwrap()
        .unwrap();
    // The request arrives before the hub is read, and is answered after.
    let asked = Instant::now();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(ids(&response), ["lamp.hall", "lamp.kitchen"]);
    assert!(
        asked.elapsed() >= Duration::from_millis(50),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(next(&mut reports).await, "loaded");

    // A loaded hub answers at once.
    let asked = Instant::now();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(ids(&response).len(), 2);
    assert!(
        asked.elapsed() < Duration::from_millis(50),
        "{:?}",
        asked.elapsed()
    );
}

/// Forwards a connection of a Remote to the driver. While `frozen` is true, what the Remote
/// sends is held back, and then written in one piece: what a driver that was suspended with
/// the Remote finds in its socket when it goes on.
async fn proxy(
    to: std::net::SocketAddr,
    mut frozen: tokio::sync::watch::Receiver<bool>,
) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut remote, _) = listener.accept().await.unwrap();
        let mut driver = tokio::net::TcpStream::connect(to).await.unwrap();
        remote.set_nodelay(true).unwrap();
        driver.set_nodelay(true).unwrap();
        let (mut from_remote, mut to_remote) = remote.split();
        let (mut from_driver, mut to_driver) = driver.split();
        let up = async {
            let mut buffer = vec![0; 65536];
            let mut held = Vec::new();
            loop {
                tokio::select! {
                    read = from_remote.read(&mut buffer) => match read {
                        Ok(0) | Err(_) => break,
                        Ok(read) => held.extend_from_slice(&buffer[..read]),
                    },
                    changed = frozen.changed() => if changed.is_err() {
                        std::future::pending::<()>().await;
                    },
                }
                if !*frozen.borrow() && !held.is_empty() {
                    if to_driver.write_all(&held).await.is_err() {
                        break;
                    }
                    held.clear();
                }
            }
        };
        let down = async {
            let _ = tokio::io::copy(&mut from_driver, &mut to_remote).await;
        };
        tokio::select! {
            () = up => {}
            () = down => {}
        }
    });
    addr
}

/// The wake of a driver that was suspended with the Remote: `enter_standby`, `exit_standby`
/// and `get_entity_states` arrive together. The answer comes after the new list, with the
/// state the lamp got during the standby, and no event for it comes before.
async fn the_wake_up_sequence(rounds: usize) {
    for round in 0..rounds {
        let world = World::new(&["lamp.hall", "lamp.kitchen"]);
        let (driver, _hub, mut reports) = hub_driver(&world, Duration::from_secs(5)).await;
        let (freeze, frozen) = tokio::sync::watch::channel(false);
        let addr = proxy(driver.addr, frozen).await;
        let mut remote = TestRemote::connect(addr).await.unwrap();
        subscribe(&mut remote, &[]).await;
        assert_eq!(next(&mut reports).await, "loaded");
        let response = remote.request("get_entity_states", None).await.unwrap();
        assert_eq!(states(&response)["lamp.kitchen"], "OFF", "round {round}");
        // The events of the first load.
        common::drain(&mut remote).await;

        freeze.send(true).unwrap();
        remote.send_event("enter_standby", None).await.unwrap();
        remote.send_event("exit_standby", None).await.unwrap();
        let asked = remote
            .send_request("get_entity_states", None)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        // Someone switched the lamp on while the Remote slept.
        world.set("lamp.kitchen", true);
        world.reading(Duration::from_millis(30));
        freeze.send(false).unwrap();

        // Everything up to the answer: the state of the driver, and no entity change.
        let answer = loop {
            let message = remote.next_message().await.unwrap();
            if message["kind"] == "resp" && message["req_id"] == asked {
                break message;
            }
            assert_eq!(message["msg"], "device_state", "round {round}: {message}");
        };
        assert_eq!(answer["msg"], "entity_states", "round {round}: {answer}");
        let now = states(&answer);
        assert_eq!(now["lamp.kitchen"], "ON", "round {round}");
        assert_eq!(now["lamp.hall"], "OFF", "round {round}");
        // The old connection was closed, and the new one read the hub.
        assert_eq!(next(&mut reports).await, "closed", "round {round}");
        assert_eq!(next(&mut reports).await, "loaded", "round {round}");
        // The change is not sent again as an event.
        remote
            .expect_silence(Duration::from_millis(100))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn the_entity_states_after_a_wake_are_those_of_the_new_list() {
    the_wake_up_sequence(8).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_entity_states_after_a_wake_are_those_of_the_new_list_on_threads() {
    the_wake_up_sequence(8).await;
}

#[tokio::test]
async fn a_slow_hub_is_answered_at_the_limit_and_corrected_with_events() {
    let world = World::new(&["lamp.kitchen"]);
    let (driver, _hub, mut reports) = hub_driver(&world, WAIT).await;
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &[]).await;
    assert_eq!(next(&mut reports).await, "loaded");
    remote.request("get_entity_states", None).await.unwrap();
    // The events of the first load.
    common::drain(&mut remote).await;

    world.reading(WAIT * 3);
    common::enter_standby(&mut remote).await;
    assert_eq!(next(&mut reports).await, "closed");
    world.set("lamp.kitchen", true);
    remote.send_event("exit_standby", None).await.unwrap();
    let asked = Instant::now();
    let response = remote.request("get_entity_states", None).await.unwrap();
    let waited = asked.elapsed();
    // The states of before the standby, when the wait is over.
    assert_eq!(states(&response)["lamp.kitchen"], "OFF");
    assert!(waited >= WAIT && waited < WAIT * 2, "{waited:?}");
    // What the hub brings later is an event.
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "lamp.kitchen");
    assert_eq!(event["msg_data"]["attributes"], json!({ "state": "ON" }));
}

#[tokio::test]
async fn a_hub_that_never_loaded_answers_with_the_reason() {
    // The driver connects and never gets the lamps.
    let world = World::new(&["lamp.kitchen"]);
    world.mode(Mode::Silent);
    let (driver, _hub, _reports) = hub_driver(&world, WAIT).await;
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    let asked = Instant::now();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(error(&response), (503, "ENTITIES_LOADING"));
    assert!(asked.elapsed() >= WAIT, "{:?}", asked.elapsed());
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(error(&response), (503, "ENTITIES_LOADING"));
    // A button that is pressed meanwhile is not "not found".
    let command = json!({ "entity_id": "lamp.kitchen", "cmd_id": "on" });
    let response = remote
        .request("entity_command", Some(command))
        .await
        .unwrap();
    assert_eq!(error(&response), (503, "ENTITIES_LOADING"));

    for (mode, code) in [
        (Mode::Down, "DEVICE_UNREACHABLE"),
        (Mode::Locked, "DEVICE_UNAUTHORIZED"),
    ] {
        let world = World::new(&["lamp.kitchen"]);
        world.mode(mode);
        let (driver, _hub, _reports) = hub_driver(&world, Duration::from_secs(5)).await;
        let mut remote = TestRemote::connect(driver.addr).await.unwrap();
        // Not waited for: the answer does not take the five seconds.
        let response = remote
            .request("get_available_entities", None)
            .await
            .unwrap();
        assert_eq!(error(&response), (503, code));
        let response = remote.request("get_entity_states", None).await.unwrap();
        assert_eq!(error(&response), (503, code));
    }
}

#[tokio::test]
async fn a_hub_without_devices_is_an_empty_list() {
    let world = World::new(&[]);
    let (driver, _hub, mut reports) = hub_driver(&world, Duration::from_secs(5)).await;
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(response["code"], 200);
    assert!(ids(&response).is_empty());
    assert_eq!(next(&mut reports).await, "loaded");
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(response["msg_data"], json!([]));
}

#[tokio::test]
async fn a_list_after_the_driver_stopped_is_an_error() {
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let mut list = hub.entity_list();
    list.put(lamp("lamp.kitchen", false), handler).unwrap();
    driver.shutdown().await.unwrap();
    assert!(matches!(list.apply().await, Err(Error::Stopped)));
    assert!(matches!(
        hub.entity_list().replace_all().await,
        Err(Error::Stopped)
    ));
}

#[tokio::test]
async fn two_hubs_of_which_one_never_loads() {
    let world = World::new(&["lamp.kitchen"]);
    let (driver, _hub, mut reports) = hub_driver(&world, WAIT).await;
    // A second hub without a driver behind it: wanted, and never loaded.
    let garden = driver.handle.add_hub("garden").await.unwrap();
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    assert_eq!(next(&mut reports).await, "loaded");

    let asked = Instant::now();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert!(asked.elapsed() >= WAIT, "{:?}", asked.elapsed());
    // The entities of the hub that is loaded, with code 200.
    assert_eq!(ids(&response), ["lamp.kitchen"]);

    // Once the second hub is loaded, nothing waits.
    let mut list = garden.entity_list();
    list.put(
        Sensor::entity("sensor.rain", "Rain"),
        ucr_integration::entity::NoCommands,
    )
    .unwrap();
    list.replace_all().await.unwrap();
    let asked = Instant::now();
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(ids(&response), ["lamp.kitchen", "sensor.rain"]);
    assert!(asked.elapsed() < WAIT, "{:?}", asked.elapsed());
}

async fn ignore(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
    Ok(())
}

fn lamp(id: &str, on: bool) -> ucr_integration::entity::Entity<Switch> {
    let state = if on {
        SwitchState::On
    } else {
        SwitchState::Off
    };
    Switch::entity(id, id).with_attributes(state)
}

#[tokio::test]
async fn a_list_returns_a_handle_of_the_entity_the_hub_has() {
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &[]).await;

    let mut list = hub.entity_list();
    assert!(list.is_empty());
    let first = list.put(lamp("lamp.kitchen", false), handler).unwrap();
    // What a list refuses leaves it as it was.
    let twice = list.put(lamp("lamp.kitchen", true), handler).unwrap_err();
    assert!(matches!(twice, Error::DuplicateEntity(id) if id == "lamp.kitchen"));
    let empty = list.put(lamp("", true), handler).unwrap_err();
    assert!(matches!(empty, Error::InvalidEntity(_)));
    assert_eq!(list.len(), 1);
    list.replace_all().await.unwrap();
    remote.expect_event("entity_available").await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"]["state"], "OFF");

    // The same list again sends nothing, and both handles are handles of the entity.
    let mut list = hub.entity_list();
    let second = list.put(lamp("lamp.kitchen", false), handler).unwrap();
    // Before the list is given, the new handle of an entity that exists changes nothing.
    second.update(SwitchState::On).await.unwrap();
    // A clone that was made before follows as well.
    let (early, second) = (second.clone(), second);
    list.replace_all().await.unwrap();
    remote
        .expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
    for (handle, state) in [(&early, "ON"), (&first, "OFF"), (&second, "ON")] {
        let on = state == "ON";
        handle
            .update(if on {
                SwitchState::On
            } else {
                SwitchState::Off
            })
            .await
            .unwrap();
        let event = remote.expect_event("entity_change").await.unwrap();
        assert_eq!(event["msg_data"]["attributes"]["state"], state);
    }

    // An entity that a full list removed and a later list puts again is a new entity.
    hub.entity_list().replace_all().await.unwrap();
    let event = remote.expect_event("entity_removed").await.unwrap();
    assert_eq!(event["msg_data"]["entity_id"], "lamp.kitchen");
    let mut list = hub.entity_list();
    let third = list.put(lamp("lamp.kitchen", false), handler).unwrap();
    list.apply().await.unwrap();
    remote.expect_event("entity_available").await.unwrap();
    remote.expect_event("entity_change").await.unwrap();
    first.update(SwitchState::On).await.unwrap();
    second.update(SwitchState::On).await.unwrap();
    remote
        .expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
    third.update(SwitchState::On).await.unwrap();
    let event = remote.expect_event("entity_change").await.unwrap();
    assert_eq!(event["msg_data"]["attributes"]["state"], "ON");

    // An id of an entity outside the hub fails the list, and nothing of it is taken.
    driver
        .handle
        .add_entity(lamp("solo", false), handler)
        .await
        .unwrap();
    remote.expect_event("entity_available").await.unwrap();
    remote.expect_event("entity_change").await.unwrap();
    let mut list = hub.entity_list();
    list.put(lamp("lamp.new", false), handler).unwrap();
    list.put(lamp("solo", true), handler).unwrap();
    let taken = list.replace_all().await.unwrap_err();
    assert!(matches!(taken, Error::DuplicateEntity(id) if id == "solo"));
    remote
        .expect_silence(Duration::from_millis(100))
        .await
        .unwrap();

    // The list of a hub that was removed.
    let list = hub.entity_list();
    hub.device().remove().await.unwrap();
    let removed = list.replace_all().await.unwrap_err();
    assert!(matches!(removed, Error::UnknownDevice(id) if id == "home"));
}

#[tokio::test]
async fn a_command_that_waits_runs_with_the_kept_handler_after_a_list() {
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let (started, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handler = |name: &'static str| {
        let (started, release, calls) = (started.clone(), release.clone(), calls.clone());
        move |_: EntityHandle<Switch>, command: SwitchCommand| {
            let (started, release, calls) = (started.clone(), release.clone(), calls.clone());
            async move {
                calls.lock().unwrap().push(name);
                if command == SwitchCommand::On {
                    started.notify_one();
                    release.notified().await;
                }
                Ok::<(), CommandError>(())
            }
        }
    };
    let mut list = hub.entity_list();
    list.put(lamp("lamp.kitchen", false), handler("first"))
        .unwrap();
    list.replace_all().await.unwrap();

    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    let command = |cmd: &str| json!({ "entity_id": "lamp.kitchen", "cmd_id": cmd });
    // One command runs, a second one waits behind it in the lane of the hub.
    let on = remote
        .send_request("entity_command", Some(command("on")))
        .await
        .unwrap();
    started.notified().await;
    let off = remote
        .send_request("entity_command", Some(command("off")))
        .await
        .unwrap();
    // The list has the entity again, with another handler.
    let mut list = hub.entity_list();
    list.put(lamp("lamp.kitchen", false), handler("second"))
        .unwrap();
    list.replace_all().await.unwrap();
    release.notify_one();

    assert_eq!(remote.expect_response(on).await.unwrap()["code"], 200);
    assert_eq!(remote.expect_response(off).await.unwrap()["code"], 200);
    assert_eq!(*calls.lock().unwrap(), ["first", "first"]);
}

/// Reads messages until `count` events with the name arrived. Returns how many
/// `entity_change` events came with them.
async fn read_events(remote: &mut TestRemote, name: &str, count: usize) -> usize {
    let (mut seen, mut changes) = (0, 0);
    while seen < count {
        let message = remote.next_message().await.unwrap();
        if message["msg"] == name {
            seen += 1;
        }
        if message["msg"] == "entity_change" {
            changes += 1;
        }
    }
    changes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_of_two_thousand_entities_is_one_step_for_every_remote() {
    const ENTITIES: usize = 2000;
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    hub.device()
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    let handler = ignore as fn(EntityHandle<Switch>, SwitchCommand) -> _;
    let list = |changed: usize| {
        let mut list = hub.entity_list();
        for n in 0..ENTITIES {
            let id = format!("switch.outlet_{n:04}");
            let name = format!("Outlet {n} of the simulated hub");
            let entity = Switch::entity(id, name).with_area("Living room");
            let state = if n < changed {
                SwitchState::On
            } else {
                SwitchState::Off
            };
            list.put(entity.with_attributes(state), handler).unwrap();
        }
        list
    };

    // One Remote that subscribed to everything, one that subscribed to nothing, and one
    // that subscribed to everything and sleeps.
    let mut all = TestRemote::connect(driver.addr).await.unwrap();
    let mut none = TestRemote::connect(driver.addr).await.unwrap();
    let mut asleep = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut all, &[]).await;
    subscribe(&mut asleep, &[]).await;
    settle(&mut none).await;
    common::enter_standby(&mut asleep).await;

    // The Remotes read nothing while the list is taken: one item waits for each of them.
    let first = list(0);
    let started = Instant::now();
    first.replace_all().await.unwrap();
    let taken = started.elapsed();
    let changes = read_events(&mut all, "entity_available", ENTITIES).await;
    let changes = changes + read_events(&mut all, "entity_change", ENTITIES - changes).await;
    assert_eq!(changes, ENTITIES);
    assert_eq!(
        read_events(&mut none, "entity_available", ENTITIES).await,
        0
    );
    let read = started.elapsed();
    all.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
    none.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();

    // The same list again costs no message.
    let same = list(0);
    let started = Instant::now();
    same.replace_all().await.unwrap();
    let unchanged = started.elapsed();
    all.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
    none.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();

    // Ten changed states are ten events for the Remote that subscribed.
    list(10).replace_all().await.unwrap();
    assert_eq!(read_events(&mut all, "entity_change", 10).await, 10);
    all.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();
    none.expect_silence(Duration::from_millis(100))
        .await
        .unwrap();

    // The Remote that slept gets every entity when it wakes up, and is still connected.
    asleep.send_event("exit_standby", None).await.unwrap();
    let changes = read_events(&mut asleep, "entity_available", ENTITIES).await;
    let changes = changes + read_events(&mut asleep, "entity_change", ENTITIES - changes).await;
    assert_eq!(changes, ENTITIES);
    for remote in [&mut all, &mut none, &mut asleep] {
        let response = remote
            .request("get_available_entities", None)
            .await
            .unwrap();
        assert_eq!(ids(&response).len(), ENTITIES);
    }
    let started = Instant::now();
    let response = all.request("get_entity_states", None).await.unwrap();
    let answered = started.elapsed();
    assert_eq!(states(&response).len(), ENTITIES);

    println!(
        "{ENTITIES} entities, 3 Remotes: list taken in {taken:?}, read by two Remotes after \
         {read:?}, unchanged list in {unchanged:?}, entity states answered in {answered:?}"
    );
}

#[tokio::test]
async fn a_refresh_brings_a_loaded_hub_up_to_date_before_the_answer() {
    let world = World::new(&["lamp.kitchen"]);
    // Long enough for the first request to arrive before the hub is read.
    world.reading(Duration::from_millis(150));
    let (driver, hub, mut reports) = hub_driver(&world, Duration::from_secs(5)).await;
    let asked_for = Arc::new(Mutex::new(Vec::new()));
    let (of, read, kinds) = (hub.clone(), world.clone(), asked_for.clone());
    hub.set_refresh(move |what: RefreshRequest| {
        let (hub, world, kinds) = (of.clone(), read.clone(), kinds.clone());
        async move {
            kinds.lock().unwrap().push(what);
            if what != RefreshRequest::AvailableEntities {
                return Ok(());
            }
            // The hub does not tell about new lamps: read the list again.
            tokio::time::sleep(Duration::from_millis(50)).await;
            let loaded = world.load(&hub).await;
            loaded.map_err(|error| RefreshError::new(error.to_string()))
        }
    })
    .await
    .unwrap();

    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    // The first request waits for the load, not for a refresh.
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(ids(&response), ["lamp.kitchen"]);
    assert_eq!(next(&mut reports).await, "loaded");
    assert!(asked_for.lock().unwrap().is_empty());

    // A lamp that the hub got meanwhile is in the answer.
    world.set("lamp.new", false);
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    assert_eq!(ids(&response), ["lamp.kitchen", "lamp.new"]);
    let response = remote.request("get_entity_states", None).await.unwrap();
    assert_eq!(response["code"], 200);
    let asked_for = asked_for.lock().unwrap().clone();
    assert_eq!(
        asked_for,
        [
            RefreshRequest::AvailableEntities,
            RefreshRequest::EntityStates
        ]
    );
}

#[tokio::test]
async fn a_part_loads_a_hub_and_the_available_entities_wait_for_a_refresh() {
    let world = World::new(&["lamp.hall", "lamp.kitchen"]);
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let asked_for = Arc::new(Mutex::new(Vec::new()));
    let (of, read, kinds) = (hub.clone(), world.clone(), asked_for.clone());
    hub.set_refresh(move |what: RefreshRequest| {
        let (hub, world, kinds) = (of.clone(), read.clone(), kinds.clone());
        async move {
            kinds.lock().unwrap().push(what);
            if what != RefreshRequest::AvailableEntities {
                return Ok(());
            }
            let loaded = world.load(&hub).await;
            loaded.map_err(|error| RefreshError::new(error.to_string()))
        }
    })
    .await
    .unwrap();
    // The part is given once the requests of the Remote wait for it.
    let gate = Arc::new(Notify::new());
    let (of, read, open) = (hub.clone(), world.clone(), gate.clone());
    Supervisor::new(hub.device()).run(move |link: Link| {
        let (hub, world, gate) = (of.clone(), read.clone(), open.clone());
        async move {
            link.connected().await;
            gate.notified().await;
            // Only the lamp the Remote uses.
            world.load_part(&hub, &["lamp.kitchen"]).await.unwrap();
            link.released().await;
            Ok(())
        }
    });

    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut remote, &["lamp.kitchen"]).await;
    let available = remote
        .send_request("get_available_entities", None)
        .await
        .unwrap();
    let entity_states = remote
        .send_request("get_entity_states", None)
        .await
        .unwrap();
    settle(&mut remote).await;
    gate.notify_one();

    let response = remote.expect_response(entity_states).await.unwrap();
    assert_eq!(states(&response), BTreeMap::from([("lamp.kitchen", "OFF")]));
    let response = remote.expect_response(available).await.unwrap();
    assert_eq!(ids(&response), ["lamp.hall", "lamp.kitchen"]);
    assert_eq!(
        asked_for.lock().unwrap().clone(),
        [RefreshRequest::AvailableEntities]
    );

    // An entity outside the ids of the part is taken, and removes nothing.
    let mut list = world.list(&hub, Some(&["lamp.kitchen"])).unwrap();
    list.put(lamp("lamp.new", true), ignore).unwrap();
    list.replace(["lamp.kitchen".to_owned()]).await.unwrap();
    subscribe(&mut remote, &["lamp.hall", "lamp.new"]).await;
    let response = remote.request("get_entity_states", None).await.unwrap();
    let expected = [
        ("lamp.hall", "OFF"),
        ("lamp.kitchen", "OFF"),
        ("lamp.new", "ON"),
    ];
    assert_eq!(states(&response), BTreeMap::from(expected));
}

#[tokio::test]
async fn the_driver_reads_the_connected_remotes() {
    let driver = Driver::start().await;
    let mut remotes = driver.handle.remotes();
    assert!(remotes.get().is_empty());

    let mut first = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut first, &["lamp.kitchen"]).await;
    let mut second = TestRemote::connect(driver.addr).await.unwrap();
    subscribe(&mut second, &[]).await;
    common::enter_standby(&mut second).await;

    // The answers of the Remotes arrive one by one: wait until the list has all of it.
    let list = tokio::time::timeout(SOON, async {
        loop {
            let list = remotes.get();
            let complete = list.len() == 2
                && list
                    .iter()
                    .all(|remote| remote.hostname.is_some() && remote.language.is_some())
                && !list[1].awake;
            if complete {
                return list;
            }
            remotes.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert_ne!(list[0].id, list[1].id);
    assert_eq!(list[0].hostname.as_deref(), Some("test-remote"));
    assert_eq!(list[0].language.as_deref(), Some("en_US"));
    assert!(list[0].awake);
    // The id of an entity that does not exist is a subscription too.
    assert!(list[0].subscribed.contains("lamp.kitchen"));
    assert!(!list[0].subscribed.contains("lamp.hall"));
    assert!(matches!(list[1].subscribed, Subscribed::AllBut(_)));
    assert!(list[1].subscribed.contains("lamp.hall"));

    first.close().await;
    let left = async { while remotes.changed().await.unwrap().len() != 1 {} };
    tokio::time::timeout(SOON, left).await.unwrap();
    assert_eq!(remotes.get()[0].id, list[1].id);
}

#[tokio::test]
async fn an_unavailable_answer_for_a_hub_that_cannot_be_reached_names_the_reason() {
    let driver = Driver::start().await;
    let hub = driver.handle.add_hub("home").await.unwrap();
    let offline = |_: EntityHandle<Switch>, command: SwitchCommand| async move {
        Err::<(), _>(match command {
            SwitchCommand::Toggle => CommandError::DeviceUnauthorized("the bridge says no".into()),
            _ => CommandError::ServiceUnavailable("no connection".into()),
        })
    };
    let mut list = hub.entity_list();
    list.put(lamp("lamp.kitchen", false), offline).unwrap();
    list.replace_all().await.unwrap();
    let mut remote = TestRemote::connect(driver.addr).await.unwrap();
    let command = |cmd: &str| Some(json!({ "entity_id": "lamp.kitchen", "cmd_id": cmd }));

    for (connection, code) in [
        (DeviceConnection::Connected, ErrorCode::ServiceUnavailable),
        (DeviceConnection::Unreachable, ErrorCode::DeviceUnreachable),
        (
            DeviceConnection::Unauthorized,
            ErrorCode::DeviceUnauthorized,
        ),
    ] {
        hub.device().set_connection(connection).await.unwrap();
        let response = remote
            .request("entity_command", command("on"))
            .await
            .unwrap();
        assert_eq!(error(&response), (503, code.as_str()));
        assert_eq!(
            response["msg_data"]["message"],
            "service unavailable: no connection"
        );
    }
    // A reason the handler names itself is sent as it is.
    hub.device()
        .set_connection(DeviceConnection::Connected)
        .await
        .unwrap();
    let response = remote
        .request("entity_command", command("toggle"))
        .await
        .unwrap();
    assert_eq!(error(&response), (503, "DEVICE_UNAUTHORIZED"));
}
