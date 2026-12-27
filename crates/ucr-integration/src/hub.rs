//! Hubs: devices whose entities are known only after the driver has connected to them.
//!
//! The entities of a TV are known when the driver is set up. Those of a home automation hub
//! are the devices of the user: many, known only after the driver has connected, and changed
//! by the user at any time. A hub is a [device](crate::DeviceHandle) with three additions:
//!
//! - It is [wanted](crate::DeviceHandle::wanted) while a Remote is connected and awake, also
//!   without entities and without a subscription. So the driver can connect and find out what
//!   the entities are.
//! - The driver gives its entities as an [`EntityList`], in one step. A list sends only what
//!   changed, however long it is.
//! - The library knows whether the hub is *loaded*: from
//!   [`EntityList::replace_all`] until the connection to the hub ends. While a Remote uses a
//!   hub that is not loaded, its requests for the entities and for their states wait for the
//!   load, at most the [refresh wait](crate::IntegrationBuilder::refresh_wait). The driver
//!   writes nothing for those requests. A hub that can be asked for single entities can be
//!   loaded with the entities the Remotes use only, see [`EntityList::replace`].
//!
//! ```no_run
//! use ucr_integration::entity::{CommandError, EntityHandle, Light, LightCommand, LightState};
//! use ucr_integration::hub::HubHandle;
//! use ucr_integration::supervisor::{ConnectError, Link, Supervisor};
//!
//! # struct Lamp { id: String, name: String, on: bool }
//! # struct Client;
//! # impl Client {
//! #     async fn connect() -> Result<Self, ConnectError> { Ok(Self) }
//! #     async fn lamps(&mut self) -> Result<Vec<Lamp>, ConnectError> { Ok(Vec::new()) }
//! #     async fn next_change(&mut self) -> Result<Lamp, ConnectError> { std::future::pending().await }
//! #     async fn close(self) {}
//! # }
//! # async fn switch(_: EntityHandle<Light>, _: LightCommand) -> Result<(), CommandError> { Ok(()) }
//! async fn connection(link: Link, hub: HubHandle) -> Result<(), ConnectError> {
//!     let mut client = Client::connect().await?;
//!     // Commands reach the hub from here on.
//!     link.connected().await;
//!
//!     // The whole list, at each connection. Only what changed is sent to the Remotes.
//!     let mut list = hub.entity_list();
//!     let mut lights = std::collections::HashMap::new();
//!     for lamp in client.lamps().await? {
//!         let state = if lamp.on { LightState::On } else { LightState::Off };
//!         let light = Light::entity(lamp.id.clone(), lamp.name).with_attributes(state);
//!         let handler = switch as fn(EntityHandle<Light>, LightCommand) -> _;
//!         match list.put(light, handler) {
//!             Ok(handle) => drop(lights.insert(lamp.id, handle)),
//!             Err(error) => eprintln!("a lamp is left out: {error}"),
//!         }
//!     }
//!     // The hub is loaded: requests of a Remote that waited are answered now.
//!     list.replace_all().await.ok();
//!
//!     loop {
//!         tokio::select! {
//!             // No Remote is awake anymore.
//!             () = link.released() => {
//!                 client.close().await;
//!                 return Ok(());
//!             }
//!             change = client.next_change() => {
//!                 let lamp = change?;
//!                 if let Some(light) = lights.get(&lamp.id) {
//!                     let state = if lamp.on { LightState::On } else { LightState::Off };
//!                     light.update(state).await.ok();
//!                 }
//!             }
//!         }
//!     }
//! }
//!
//! # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
//! let hub = handle.add_hub("home").await?;
//! let supervised = hub.clone();
//! Supervisor::new(hub.device()).run(move |link| connection(link, supervised.clone()));
//! # Ok(())
//! # }
//! ```
//!
//! # What a Remote sees
//!
//! - After a wake the Remote asks for the entity states at once. The answer waits until the
//!   driver has connected again and given its list, and then has the current states. If that
//!   takes longer than the refresh wait, the answer has the states of before the standby, and
//!   the changes follow as events.
//! - While a hub was never loaded and the driver has no entity at all, the answer is an error
//!   with status 503 and the reason as its [code](crate::ErrorCode), never an empty list: that
//!   would say that the hub has no devices.
//! - A hub that the driver reported as [unreachable](crate::DeviceConnection::Unreachable) or
//!   as [refusing the credentials](crate::DeviceConnection::Unauthorized) is not waited for.
//!
//! # With and without a supervisor
//!
//! With a [`Supervisor`](crate::supervisor::Supervisor), the hub stops being loaded when the
//! last Remote goes to standby, also when the Remote woke up again before the driver looked:
//! the supervisor closes the connection, and the next one loads the list again. Without one,
//! the hub stays loaded until the driver reports a connection other than
//! [`Connected`](crate::DeviceConnection::Connected): a driver that keeps its connection while
//! no Remote is awake also keeps its entities current.

use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures_util::FutureExt;
use serde_json::{Map, Value};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use tracing::{error, warn};

use crate::engine::core::{Input, Instance, Replaces};
use crate::engine::{Command, Executor, ListItem};
use crate::entity::worker::{Lane, Registered, Registration};
use crate::entity::{
    CommandHandler, Entity, EntityHandle, EntityKind, MediaPlayer, SharedHandler, VoiceAssistant,
};
use crate::media::{self, ErasedBrowser, MediaBrowser};
use crate::protocol::entity::EntityDef;
use crate::voice::{self, ErasedVoiceHandler, VoiceHandler};
use crate::{DeviceHandle, Error};

/// Which request of a Remote a [`Refresh`] is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefreshRequest {
    /// The Remote asks which entities there are: the list of the hub has to be current, with
    /// added and removed devices.
    AvailableEntities,
    /// The Remote asks for the states of the entities it subscribed to.
    EntityStates,
}

/// Why a [`Refresh`] failed. The text is for the log: the Remote is answered with the
/// entities the library has.
///
/// ```
/// use ucr_integration::hub::RefreshError;
///
/// let error = RefreshError::new("the hub did not answer");
/// assert_eq!(error.to_string(), "the hub did not answer");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RefreshError(String);

impl RefreshError {
    /// An error with the reason, for the log.
    pub fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}

/// Brings the entities of a hub up to date before the library answers a Remote. Set with
/// [`HubHandle::set_refresh`]. Optional: most hubs do not need one.
///
/// The library calls [`refresh`](Self::refresh) when a Remote asks for the available entities
/// or for the entity states, for a hub that the Remote uses and that is loaded. The answer
/// waits for the result, at most the [refresh wait](crate::IntegrationBuilder::refresh_wait).
/// It is for a hub that does not tell the driver about every added or removed device: read the
/// list again and give it to [`EntityList::replace_all`]. Return at once if there is nothing
/// to read.
///
/// It is not called for a hub that is not loaded: the driver is connecting or reading the
/// list anyway, and the library waits for that.
///
/// One refresh of a hub runs at a time. A request of the same kind that arrives meanwhile
/// waits for the running one. An error or a panic is logged, and the Remote gets the entities
/// the library has. A refresh that takes longer than the wait goes on, and what it changes is
/// sent as events. It is ended when the hub stops being loaded or is removed.
///
/// A closure or function is a refresh too:
///
/// ```no_run
/// use ucr_integration::hub::{HubHandle, RefreshError, RefreshRequest};
///
/// # async fn read_devices() -> Result<Vec<String>, std::io::Error> { Ok(Vec::new()) }
/// async fn refresh(hub: HubHandle, what: RefreshRequest) -> Result<(), RefreshError> {
///     if what != RefreshRequest::AvailableEntities {
///         // The hub pushes every state: nothing to read.
///         return Ok(());
///     }
///     let devices = read_devices().await.map_err(|error| RefreshError::new(error.to_string()))?;
///     let mut list = hub.entity_list();
///     // Put an entity for each device.
///     # drop(devices);
///     list.replace_all().await.map_err(|error| RefreshError::new(error.to_string()))
/// }
///
/// # async fn example(hub: HubHandle) -> Result<(), ucr_integration::Error> {
/// let of = hub.clone();
/// hub.set_refresh(move |what| refresh(of.clone(), what)).await?;
/// # Ok(())
/// # }
/// ```
pub trait Refresh: Send + Sync + 'static {
    /// Brings the entities of the hub up to date for a request of the kind `what`.
    fn refresh(
        &self,
        what: RefreshRequest,
    ) -> impl Future<Output = Result<(), RefreshError>> + Send;
}

impl<F, Fut> Refresh for F
where
    F: Fn(RefreshRequest) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), RefreshError>> + Send,
{
    fn refresh(
        &self,
        what: RefreshRequest,
    ) -> impl Future<Output = Result<(), RefreshError>> + Send {
        self(what)
    }
}

type RefreshCall = Pin<Box<dyn Future<Output = Result<(), RefreshError>> + Send>>;
/// The refresh function of a hub, without its type.
pub(crate) type ErasedRefresh = Arc<dyn Fn(RefreshRequest) -> RefreshCall + Send + Sync>;

fn erase(refresh: impl Refresh) -> ErasedRefresh {
    let refresh = Arc::new(refresh);
    Arc::new(move |what| {
        let refresh = refresh.clone();
        Box::pin(async move { refresh.refresh(what).await })
    })
}

/// Starts the task that runs the refresh `run` of a hub and reports its result to the engine.
/// The returned handle ends it.
pub(crate) fn spawn(
    refresh: &ErasedRefresh,
    device: String,
    what: RefreshRequest,
    run: u64,
    engine: mpsc::Sender<Command>,
) -> AbortHandle {
    let call = refresh(what);
    let task = tokio::spawn(async move {
        // The function is driver code: a panic must not go unanswered. Unwind safety: nothing
        // of the call is used after a panic.
        let result = AssertUnwindSafe(call).catch_unwind().await;
        let result = result.unwrap_or_else(|_| {
            error!(device, "the refresh function panicked");
            Err(RefreshError::new(
                "the refresh function failed unexpectedly",
            ))
        });
        let finished = Input::RefreshFinished {
            device,
            run,
            result,
        };
        // An error means the engine has stopped.
        let _ = engine.send(Command::Input(finished)).await;
    });
    task.abort_handle()
}

/// A hub of a running driver. Returned by
/// [`IntegrationHandle::add_hub`](crate::IntegrationHandle::add_hub). See the
/// [module](self) for what a hub is.
///
/// What a hub does as a device is reached with [`device`](Self::device): its connection,
/// [`wanted`](DeviceHandle::wanted), a [`Supervisor`](crate::supervisor::Supervisor), single
/// entities and [`remove`](DeviceHandle::remove). Handles are cheap to clone and can be used
/// from any task. Dropping a handle does not remove the hub.
///
/// ```no_run
/// use ucr_integration::supervisor::Supervisor;
///
/// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
/// let hub = handle.add_hub("home").await?;
/// assert_eq!(hub.id(), "home");
/// // Wanted while a Remote is connected and awake, also without entities.
/// let mut wanted = hub.device().wanted();
/// wanted.wait_for(true).await?;
/// # let _ = Supervisor::new(hub.device());
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct HubHandle {
    device: DeviceHandle,
}

impl HubHandle {
    pub(crate) fn new(device: DeviceHandle) -> Self {
        Self { device }
    }

    /// The id of the hub.
    pub fn id(&self) -> &str {
        self.device.id()
    }

    /// The hub as a device.
    pub fn device(&self) -> &DeviceHandle {
        &self.device
    }

    /// Starts a list of entities for the hub. Nothing changes until the list is given with
    /// [`EntityList::apply`], [`EntityList::replace`] or [`EntityList::replace_all`].
    pub fn entity_list(&self) -> EntityList {
        EntityList {
            hub: self.clone(),
            ids: HashSet::new(),
            items: Vec::new(),
        }
    }

    /// Sets the function that brings the entities of the hub up to date before the library
    /// answers a Remote, see [`Refresh`]. It replaces one set before. Setting it for a hub that
    /// was removed does nothing, also when a hub with the same id was added since.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn set_refresh(&self, refresh: impl Refresh) -> Result<(), Error> {
        let commands = self.device.commands();
        if self.device.is_removed() && !commands.is_closed() {
            return Ok(());
        }
        let set = Command::SetRefresh {
            device: self.device.id().to_owned(),
            instance: self.device.instance(),
            refresh: erase(refresh),
        };
        commands.send(set).await.map_err(|_| Error::Stopped)
    }
}

impl fmt::Debug for HubHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HubHandle")
            .field("id", &self.device.id())
            .finish_non_exhaustive()
    }
}

/// What executes the commands of an entity of a list, until the list is given.
enum Pending {
    /// A handler for the lane of the hub.
    Lane(Registration, Registered),
    /// The voice handler of a voice assistant.
    Voice(ErasedVoiceHandler),
}

/// An entity of a list.
struct Item {
    def: EntityDef,
    attributes: Map<String, Value>,
    /// The instance of the handle the list returned, which the handle shares.
    instance: Arc<AtomicU64>,
    executor: Pending,
    browser: Option<ErasedBrowser>,
}

/// The handlers of a list that the engine has not taken yet. Dropping it forgets them.
struct Unsent(Vec<CancellationToken>);

impl Drop for Unsent {
    fn drop(&mut self) {
        self.0.iter().for_each(CancellationToken::cancel);
    }
}

/// A list of entities for a hub, which the library takes in one step. Started with
/// [`HubHandle::entity_list`].
///
/// Put each entity with its handler, then give the list:
///
/// - [`apply`](Self::apply) adds the entities the hub does not have, and changes the ones
///   that differ. The other entities of the hub stay.
/// - [`replace`](Self::replace) also removes the entities of the hub with the ids it is given
///   that are not in the list, and tells the library that the hub is loaded for them. Use it
///   for the entities the Remotes use, for a hub that can be asked for single entities.
/// - [`replace_all`](Self::replace_all) also removes the entities of the hub that are not in
///   the list, and tells the library that the hub is loaded. Use it for the full list of the
///   hub, at each connection.
///
/// For an entity the hub has already, the library compares: a definition that differs is
/// replaced, and attributes that differ are taken as an [update](EntityHandle::update). An
/// entity that is the same sends nothing, so the same list of 2000 entities after each
/// reconnect costs no message. **Such an entity keeps the handler it was added with**; the
/// one in the list is dropped. A handler therefore reaches the connection to the hub through
/// state it shares with the connect function, not through a connection it was created with.
///
/// A Remote sees the changes of a list at once: the list is one step for the library, and
/// counts once toward what waits to be sent to a Remote.
///
/// ```no_run
/// use ucr_integration::entity::{
///     CommandError, EntityHandle, NoCommands, Sensor, SensorUpdate, Switch, SwitchCommand,
///     SwitchState,
/// };
///
/// async fn switch(_: EntityHandle<Switch>, _: SwitchCommand) -> Result<(), CommandError> {
///     Ok(())
/// }
///
/// # async fn example(hub: ucr_integration::hub::HubHandle) -> Result<(), ucr_integration::Error> {
/// let mut list = hub.entity_list();
/// let handler = switch as fn(EntityHandle<Switch>, SwitchCommand) -> _;
/// let outlet = Switch::entity("switch.outlet", "Outlet").with_attributes(SwitchState::On);
/// let outlet = list.put(outlet, handler)?;
/// let power = Sensor::entity("sensor.power", "Power").with_attributes(SensorUpdate::new().value(12));
/// let power = list.put(power, NoCommands)?;
/// assert_eq!(list.len(), 2);
/// list.replace_all().await?;
///
/// // The handles work as the ones of `add_entity`.
/// outlet.update(SwitchState::Off).await?;
/// power.update(SensorUpdate::new().value(0)).await?;
/// # Ok(())
/// # }
/// ```
pub struct EntityList {
    hub: HubHandle,
    /// The ids of the entities put so far.
    ids: HashSet<String>,
    items: Vec<Item>,
}

impl EntityList {
    /// Puts an entity into the list, with the handler that executes its commands. Returns the
    /// handle of the entity.
    ///
    /// The handle works once the list is given. For an entity the hub has already, it is one
    /// more handle of that entity: the handles returned before stay valid, and the entity
    /// keeps its handler. Until the list is given, an update through the handle of such an
    /// entity is ignored. As everywhere, the handle of an entity that was removed stays
    /// without effect when a later list puts the entity again: take the handle of that list.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidEntity`] if the id is empty or the definition cannot be used,
    /// [`Error::DuplicateEntity`] if the list has an entity with the id already. The list is
    /// as it was then, so a driver can leave such an entity out and go on.
    pub fn put<K: EntityKind>(
        &mut self,
        entity: Entity<K>,
        handler: impl CommandHandler<K>,
    ) -> Result<EntityHandle<K>, Error> {
        self.check(&entity)?;
        let handle = self.handle(&entity);
        let (registration, registered) = Lane::prepare(handle.clone(), handler);
        self.push(
            entity,
            &handle,
            Pending::Lane(registration, registered),
            None,
        );
        Ok(handle)
    }

    /// Puts a media player into the list whose media a Remote can browse and search:
    /// `handler` executes its commands and is its [`MediaBrowser`]. A media player without
    /// media browsing is put with [`put`](Self::put).
    ///
    /// # Errors
    ///
    /// As [`put`](Self::put).
    pub fn put_media_player<H>(
        &mut self,
        entity: Entity<MediaPlayer>,
        handler: H,
    ) -> Result<EntityHandle<MediaPlayer>, Error>
    where
        H: CommandHandler<MediaPlayer> + MediaBrowser,
    {
        self.check(&entity)?;
        let handle = self.handle(&entity);
        let handler = Arc::new(handler);
        let browser = media::erase(handler.clone());
        let (registration, registered) = Lane::prepare(handle.clone(), SharedHandler(handler));
        let executor = Pending::Lane(registration, registered);
        self.push(entity, &handle, executor, Some(browser));
        Ok(handle)
    }

    /// Puts a voice assistant into the list, with the handler of its voice sessions, see
    /// [`VoiceHandler`].
    ///
    /// # Errors
    ///
    /// As [`put`](Self::put).
    pub fn put_voice_assistant(
        &mut self,
        entity: Entity<VoiceAssistant>,
        handler: impl VoiceHandler,
    ) -> Result<EntityHandle<VoiceAssistant>, Error> {
        self.check(&entity)?;
        let handle = self.handle(&entity);
        let executor = Pending::Voice(voice::erase(handler));
        self.push(entity, &handle, executor, None);
        Ok(handle)
    }

    /// How many entities the list has.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the list has no entity.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Gives the list: adds the entities the hub does not have and changes the ones that
    /// differ. The other entities of the hub stay.
    ///
    /// Use it for entities that appear while the driver is connected, and while a hub that
    /// starts up does not know all its devices yet: a full list then would remove entities
    /// that come back a moment later.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateEntity`] if an id of the list belongs to an entity of another device
    /// or to an entity without a device, [`Error::UnknownDevice`] if the hub was removed, also
    /// when a hub with the same id was added since. Nothing is changed then.
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn apply(self) -> Result<(), Error> {
        self.give(Replaces::Nothing).await
    }

    /// Gives the list as the current state of the entities `ids`: as [`apply`](Self::apply),
    /// and the entities of the hub with one of the ids that are not in the list are removed.
    /// The other entities of the hub stay. The hub is loaded for these entities from now on,
    /// until its connection ends.
    ///
    /// It is for a hub that can be asked for single entities: after a connect, read only the
    /// entities the Remotes [subscribed to](crate::IntegrationHandle::remotes), and give them
    /// with those ids. `ids` can be empty when no Remote uses an entity.
    ///
    /// - Requests of a Remote for the entity states that waited for the load are answered.
    /// - Requests for the available entities that waited get a [`Refresh`] with
    ///   [`RefreshRequest::AvailableEntities`] first: the driver reads the full list there and
    ///   gives it to [`replace_all`](Self::replace_all). The
    ///   [refresh wait](crate::IntegrationBuilder::refresh_wait) still counts from the request.
    /// - Until the full list was given once, the available entities are not answered with the
    ///   part: if the refresh fails, is missing or takes too long, the answer is an error with
    ///   [`ErrorCode::EntitiesLoading`](crate::ErrorCode::EntitiesLoading). A command for an
    ///   entity the driver does not have is answered so as well, not as not found.
    ///
    /// An entity of the list that is not one of `ids` is taken as well, as by
    /// [`apply`](Self::apply), and logged as a warning: the driver read an entity it did not
    /// name.
    ///
    /// # Errors
    ///
    /// As [`apply`](Self::apply).
    pub async fn replace(self, ids: impl IntoIterator<Item = String>) -> Result<(), Error> {
        let ids: HashSet<String> = ids.into_iter().collect();
        let mut unnamed: Vec<&str> = self
            .ids
            .iter()
            .filter(|id| !ids.contains(*id))
            .map(String::as_str)
            .collect();
        if !unnamed.is_empty() {
            unnamed.sort_unstable();
            let hub = self.hub.id();
            warn!(hub, entities = ?unnamed, "entities of the list are not among its ids: taken");
        }
        self.give(Replaces::These(ids)).await
    }

    /// Gives the list as the full list of the hub: as [`apply`](Self::apply), and the
    /// entities of the hub that are not in the list are removed. The hub is loaded from now
    /// on, until its connection ends: requests of a Remote that waited for the entities are
    /// answered.
    ///
    /// Call it at each connection, once the driver has read every entity of the hub, also
    /// when the hub has none.
    ///
    /// # Errors
    ///
    /// As [`apply`](Self::apply).
    pub async fn replace_all(self) -> Result<(), Error> {
        self.give(Replaces::All).await
    }

    /// Checks an entity as adding it does, and that the list does not have its id yet.
    fn check<K: EntityKind>(&self, entity: &Entity<K>) -> Result<(), Error> {
        if entity.id().is_empty() {
            return Err(Error::InvalidEntity("the id is empty".into()));
        }
        K::validate(&entity.def.features, &entity.def.options).map_err(Error::InvalidEntity)?;
        if self.ids.contains(entity.id()) {
            return Err(Error::DuplicateEntity(entity.id().to_owned()));
        }
        Ok(())
    }

    fn handle<K: EntityKind>(&self, entity: &Entity<K>) -> EntityHandle<K> {
        EntityHandle::new(entity.id(), self.hub.device.commands().clone())
    }

    fn push<K: EntityKind>(
        &mut self,
        entity: Entity<K>,
        handle: &EntityHandle<K>,
        executor: Pending,
        browser: Option<ErasedBrowser>,
    ) {
        self.ids.insert(entity.id().to_owned());
        self.items.push(Item {
            def: entity.def,
            attributes: entity.attributes,
            instance: handle.instance_cell(),
            executor,
            browser,
        });
    }

    async fn give(self, replaces: Replaces) -> Result<(), Error> {
        let device = &self.hub.device;
        let Some((id, instance)) = device.device()? else {
            return Err(Error::UnknownDevice(device.id().to_owned()));
        };
        let lane = device.lane();
        let mut registrations = Vec::new();
        // Until the engine has the list, dropping it or failing to send it forgets the
        // handlers. Afterwards the engine decides which of them it keeps.
        let mut unsent = Unsent(Vec::new());
        let mut instances = Vec::with_capacity(self.items.len());
        let mut items = Vec::with_capacity(self.items.len());
        for item in self.items {
            let executor = match item.executor {
                Pending::Lane(registration, Registered { key, removed }) => {
                    registrations.push(registration);
                    unsent.0.push(removed.clone());
                    let jobs = lane.jobs();
                    Executor::Lane { jobs, key, removed }
                }
                Pending::Voice(handler) => Executor::Voice(handler),
            };
            items.push(ListItem {
                def: item.def,
                attributes: item.attributes,
                instance: Instance(item.instance.load(Ordering::Relaxed)),
                executor,
                browser: item.browser,
            });
            instances.push(item.instance);
        }
        // The handlers first, so that the first command for a new entity finds its handler.
        lane.register_all(registrations).await?;
        let (reply, result) = oneshot::channel();
        let list = Command::ApplyList {
            device: id,
            instance,
            replaces,
            items,
            reply,
        };
        let commands = device.commands();
        commands.send(list).await.map_err(|_| Error::Stopped)?;
        unsent.0.clear();
        let kept = result.await.map_err(|_| Error::Stopped)??;
        // The handle of an entity the hub had already becomes a handle of that entity.
        for (instance, kept) in instances.iter().zip(kept) {
            if let Some(kept) = kept {
                instance.store(kept.0, Ordering::Relaxed);
            }
        }
        Ok(())
    }
}

impl fmt::Debug for EntityList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntityList")
            .field("hub", &self.hub.id())
            .field("entities", &self.items.len())
            .finish_non_exhaustive()
    }
}
