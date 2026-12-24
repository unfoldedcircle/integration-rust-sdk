//! A driver for a hub: a device whose entities are known only after the driver has connected
//! to it. The hub is simulated, an imaginary "Acme Home" with outlets. Someone switches one
//! of them every few seconds, and every minute the hub gets a further outlet, which it does
//! not tell the driver about.
//!
//! What it shows:
//! - `add_hub`: the hub is wanted while a Remote is connected and awake, also before it has
//!   entities;
//! - a `Supervisor` that connects while the hub is wanted;
//! - `EntityList::replace_all`: the full list at each connection, which sends only what
//!   changed and tells the library that the hub is loaded;
//! - a `Refresh` function that reads the list again when a Remote asks for the available
//!   entities, since the hub does not push new outlets;
//! - a command handler that reaches the hub through shared state.
//!
//! Run it with `cargo run --example hub` and register it in the Remote as an external
//! integration with the URL `ws://<address of this computer>:9106`. The cookbook walks
//! through it in the chapter "Hubs":
//! <https://unfoldedcircle.github.io/integration-rust-sdk/hubs.html>

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::broadcast;
use tracing::{info, warn};
use ucr_integration::entity::{CommandError, EntityHandle, Switch, SwitchCommand, SwitchState};
use ucr_integration::hub::{HubHandle, RefreshError, RefreshRequest};
use ucr_integration::setup::{Field, Form};
use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
use ucr_integration::{DriverMetadata, Error, Integration};

/// The simulated hub. A real driver has the client of its hub here.
#[derive(Clone)]
struct AcmeHome {
    /// The outlets by id: their name and whether they are on.
    outlets: Arc<Mutex<BTreeMap<String, (String, bool)>>>,
    /// Whether the driver is connected: commands need the connection.
    connected: Arc<Mutex<bool>>,
    /// The hub tells when an outlet was switched. It does not tell about new outlets.
    switched: broadcast::Sender<(String, bool)>,
}

impl AcmeHome {
    /// A hub with three outlets, in a home where things happen.
    fn start() -> Self {
        let outlets =
            (1..=3).map(|n| (format!("switch.outlet_{n}"), (format!("Outlet {n}"), false)));
        let home = Self {
            outlets: Arc::new(Mutex::new(outlets.collect())),
            connected: Arc::default(),
            switched: broadcast::channel(16).0,
        };
        let house = home.clone();
        tokio::spawn(async move {
            let mut tick = 0_usize;
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                tick = tick.wrapping_add(1);
                let count = house.outlets.lock().unwrap().len();
                house.toggle(&format!("switch.outlet_{}", tick % count + 1));
                if tick.is_multiple_of(6) && count < 12 {
                    let id = format!("switch.outlet_{}", count + 1);
                    let name = format!("Outlet {}", count + 1);
                    house.outlets.lock().unwrap().insert(id, (name, false));
                }
            }
        });
        home
    }

    async fn connect(&self) -> Result<(), ConnectError> {
        // Connecting takes a moment.
        tokio::time::sleep(Duration::from_millis(300)).await;
        *self.connected.lock().unwrap() = true;
        Ok(())
    }

    fn disconnect(&self) {
        *self.connected.lock().unwrap() = false;
    }

    /// All outlets, as a request to the hub that takes a moment.
    async fn read_outlets(&self) -> Vec<(String, String, bool)> {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let outlets = self.outlets.lock().unwrap();
        let outlets = outlets
            .iter()
            .map(|(id, (name, on))| (id.clone(), name.clone(), *on));
        outlets.collect()
    }

    fn toggle(&self, id: &str) {
        let mut outlets = self.outlets.lock().unwrap();
        if let Some((_, on)) = outlets.get_mut(id) {
            *on = !*on;
            // Nobody listens while the driver is not connected.
            let _ = self.switched.send((id.to_owned(), *on));
        }
    }

    fn switch(&self, id: &str, on: bool) -> Result<(), CommandError> {
        if !*self.connected.lock().unwrap() {
            return Err(CommandError::ServiceUnavailable(
                "not connected to the hub".into(),
            ));
        }
        let mut outlets = self.outlets.lock().unwrap();
        let outlet = outlets.get_mut(id);
        let (_, state) = outlet.ok_or_else(|| CommandError::NotFound(format!("outlet {id}")))?;
        *state = on;
        let _ = self.switched.send((id.to_owned(), on));
        Ok(())
    }
}

/// The handles of the entities, by id, as the last list returned them.
type Handles = Arc<Mutex<HashMap<String, EntityHandle<Switch>>>>;

/// Reads the outlets of the hub and gives them to the library as the full list. An entity
/// that is unchanged sends nothing, a new one is added, one that is gone is removed.
async fn load(hub: &HubHandle, home: &AcmeHome, handles: &Handles) -> Result<(), Error> {
    let mut list = hub.entity_list();
    let mut listed = HashMap::new();
    for (id, name, on) in home.read_outlets().await {
        let state = if on {
            SwitchState::On
        } else {
            SwitchState::Off
        };
        let outlet = Switch::entity(id.clone(), name).with_attributes(state);
        // The handler reaches the hub through `home`, which outlives each connection: an
        // entity that the hub has already keeps the handler it was added with.
        let of = home.clone();
        let handler = move |outlet: EntityHandle<Switch>, command: SwitchCommand| {
            let home = of.clone();
            async move {
                let on = match command {
                    SwitchCommand::On => true,
                    SwitchCommand::Off => false,
                    _ => return Err(CommandError::NotImplemented("only on and off".into())),
                };
                // The hub reports the new state, and the connection passes it on.
                home.switch(outlet.id(), on)
            }
        };
        match list.put(outlet, handler) {
            Ok(handle) => drop(listed.insert(id, handle)),
            Err(error) => warn!(%error, "an outlet is left out"),
        }
    }
    let count = list.len();
    list.replace_all().await?;
    // The handles of this list: those of outlets that are gone are of no use anymore.
    *handles.lock().unwrap() = listed;
    info!(count, "the outlets of the hub are loaded");
    Ok(())
}

/// One connection to the hub: from connecting to its end.
async fn connection(
    link: Link,
    hub: HubHandle,
    home: AcmeHome,
    handles: Handles,
) -> Result<(), ConnectError> {
    home.connect().await?;
    let mut switched = home.switched.subscribe();
    // Commands reach the hub from here on.
    link.connected().await;
    info!("connected to the hub");

    // The full list, at each connection. A request of a Remote for the entities or their
    // states that arrived meanwhile is answered now.
    if let Err(error) = load(&hub, &home, &handles).await {
        warn!(%error, "the outlets are not loaded");
    }

    loop {
        tokio::select! {
            // No Remote is awake anymore.
            () = link.released() => {
                home.disconnect();
                info!("disconnected from the hub: no Remote uses it");
                return Ok(());
            }
            change = switched.recv() => match change {
                Ok((id, on)) => {
                    let handle = handles.lock().unwrap().get(&id).cloned();
                    if let Some(outlet) = handle {
                        let state = if on { SwitchState::On } else { SwitchState::Off };
                        outlet.update(state).await.ok();
                    }
                }
                // The driver was too slow and missed changes: read everything again.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    load(&hub, &home, &handles).await.ok();
                }
                Err(broadcast::error::RecvError::Closed) => {
                    return Err(ConnectError::Unreachable("the hub is gone".into()));
                }
            },
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // The level is info, or what the environment variable `UC_LOG_LEVEL` says.
    ucr_integration::logging::init();

    let metadata = DriverMetadata::new("hub-example", "Hub example", env!("CARGO_PKG_VERSION"))?
        // Its own port, so that several examples can run and be configured at once.
        .with_port(9106)
        // The intro page of the setup: the Remote keeps it until the version changes, so it
        // only says what the example does.
        .with_setup_form(Form::new("Hub example").field(Field::label(
            "info",
            "About this example",
            "A simulated hub with outlets. The driver reads them when a Remote wakes up, someone switches one every few seconds, and a new outlet appears every minute.",
        )));
    let integration = Integration::builder(metadata).bind().await?;
    let handle = integration.handle();
    info!("listening on {}", integration.local_addr());

    let home = AcmeHome::start();
    let handles = Handles::default();
    // No entities yet: they are known once the driver is connected to the hub.
    let hub = handle.add_hub("acme-home").await?;

    // The hub does not tell about new outlets. Before a Remote gets the list of available
    // entities, read the outlets again. The states are pushed: nothing to do for those.
    let (of, read, kept) = (hub.clone(), home.clone(), handles.clone());
    hub.set_refresh(move |what: RefreshRequest| {
        let (hub, home, handles) = (of.clone(), read.clone(), kept.clone());
        async move {
            if what != RefreshRequest::AvailableEntities {
                return Ok(());
            }
            let loaded = load(&hub, &home, &handles).await;
            loaded.map_err(|error| RefreshError::new(error.to_string()))
        }
    })
    .await?;

    // Connected while a Remote is awake, tried again while the hub cannot be reached.
    let supervised = hub.clone();
    Supervisor::new(hub.device())
        .run(move |link| connection(link, supervised.clone(), home.clone(), handles.clone()));

    // Until Ctrl-C or SIGTERM.
    integration.run_until_shutdown().await
}
