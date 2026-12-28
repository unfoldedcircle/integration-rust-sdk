//! The engine: the one task that owns the state of the driver.
//!
//! Connections and handles send it [`Command`]s through a bounded queue. It feeds them to the
//! [`Core`], which has no I/O, and applies the effects. It never waits for a Remote or for
//! driver code.

pub(crate) mod core;
mod position;

pub(crate) use self::position::timestamp;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};
#[cfg(feature = "artwork")]
use uc_api::ws::WsMessage;

use self::core::{ConnId, Core, Dispatch, Effect, Input, Instance, ListEntity, Replaces};
use crate::device::Use;
use crate::discovery::Discovery;
use crate::entity::worker::{ConnectWait, HeldJob, HoldTicket, Job};
use crate::entity::{CommandError, ReleaseReason};
use crate::hub::{self, ErasedRefresh};
use crate::media::{self, ErasedBrowser};
use crate::protocol::entity::EntityDef;
use crate::protocol::outgoing;
use crate::remotes::{RemoteInfo, Remotes};
use crate::setup::{self, ErasedFlow, FlowLink};
use crate::voice::{self, AudioItem, ErasedVoiceHandler, VoiceError, VoiceLink};
use crate::{DeviceConnection, Error, IntegrationHandle};

/// How many commands may wait for the engine. Senders wait when the queue is full.
pub(crate) const COMMAND_QUEUE: usize = 256;
/// How many steps of the engine may wait to be written to one Remote, with all the messages
/// each of them sends.
pub(crate) const OUTBOUND_QUEUE: usize = 256;
/// How long a Remote has to authenticate by message.
const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the engine waits at its end for the handlers to release the held buttons.
const RELEASE_GRACE: Duration = Duration::from_secs(1);
/// How many browse and search requests run at a time.
const MAX_BROWSING: usize = 16;

/// What the engine is asked to do. A `reply` receives the outcome.
pub(crate) enum Command {
    /// A Remote connected.
    Open {
        conn: ConnId,
        header_auth: bool,
        link: Link,
    },
    /// The driver adds an entity, to a device or on its own.
    AddEntity {
        def: EntityDef,
        attributes: Map<String, Value>,
        /// The instance of the entity's handle.
        instance: Instance,
        /// The device and the instance of the handle that adds the entity.
        device: Option<(String, Instance)>,
        executor: Executor,
        /// Answers the browse and search requests for the entity, if it is a media player
        /// with a media browser.
        browser: Option<ErasedBrowser>,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver adds a device. `wanted` receives whether a Remote uses it. `hub`: its
    /// entities are known only after the driver connected to it.
    AddDevice {
        id: String,
        instance: Instance,
        hub: bool,
        wanted: watch::Sender<Use>,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver gives a list of entities for a device, in one step. The entities of the
    /// device that it replaces and that are not in it are removed. The reply has, for each
    /// entity of the list, the instance of the entity the device had already and kept.
    ApplyList {
        device: String,
        instance: Instance,
        replaces: Replaces,
        items: Vec<ListItem>,
        reply: oneshot::Sender<Result<Vec<Option<Instance>>, Error>>,
    },
    /// The driver sets the refresh function of a hub.
    SetRefresh {
        device: String,
        instance: Instance,
        refresh: ErasedRefresh,
    },
    /// The driver removes a device with its entities.
    RemoveDevice {
        id: String,
        instance: Instance,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver sets how long the commands of a device wait for its connection; `None` for
    /// the value of the builder.
    SetConnectWait {
        device: String,
        instance: Instance,
        wait: Option<Duration>,
    },
    /// The driver replaces the definition of an entity.
    RedefineEntity {
        def: EntityDef,
        instance: Instance,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    /// The driver removes an entity.
    RemoveEntity {
        id: String,
        instance: Instance,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    Input(Input),
}

/// An entity of a list, with what executes its commands.
pub(crate) struct ListItem {
    pub(crate) def: EntityDef,
    pub(crate) attributes: Map<String, Value>,
    /// The instance of the handle the list returned for the entity.
    pub(crate) instance: Instance,
    pub(crate) executor: Executor,
    /// Answers the browse and search requests, for a media player with a media browser.
    pub(crate) browser: Option<ErasedBrowser>,
}

/// What executes the commands of an entity.
pub(crate) enum Executor {
    /// A command lane. `jobs` is its queue, `key` the registration of the entity's handler;
    /// `removed` tells it when the entity is removed or was not added.
    Lane {
        jobs: mpsc::Sender<Job>,
        key: u64,
        removed: CancellationToken,
    },
    /// The voice handler of a voice assistant, started per voice session.
    Voice(ErasedVoiceHandler),
}

/// What a connection task is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outbound {
    /// Send a text message.
    Message(String),
    /// Close the connection with a WebSocket close code.
    Close(u16),
}

/// What the engine sends to a connection in one step, in order.
pub(crate) type Batch = Vec<Outbound>;

/// The engine's side of a connection.
pub(crate) struct Link {
    /// Bounded by steps, not messages: one step may send a message per entity.
    pub(crate) outbound: mpsc::Sender<Batch>,
    /// Ends the connection task at once.
    pub(crate) cancel: CancellationToken,
    /// The start of the artwork URLs this Remote gets.
    #[cfg(feature = "artwork")]
    pub(crate) artwork_base: std::sync::Arc<str>,
}

/// The connections the engine can send to.
#[derive(Default)]
struct Links {
    open: HashMap<ConnId, Link>,
    /// What the current step sends, per connection.
    batches: HashMap<ConnId, Batch>,
}

impl Links {
    /// Queues something for a connection. It is sent with the rest of the step by
    /// [`flush`](Self::flush).
    fn send(&mut self, conn: ConnId, outbound: Outbound) {
        if self.open.contains_key(&conn) {
            self.batches.entry(conn).or_default().push(outbound);
        }
    }

    /// Replaces the artwork references in a message with URLs for the Remote of a connection.
    #[cfg(feature = "artwork")]
    fn complete(&self, conn: ConnId, mut message: WsMessage) -> WsMessage {
        if let Some(link) = self.open.get(&conn) {
            crate::artwork::complete(&mut message, &link.artwork_base);
        }
        message
    }

    /// Sends what the step queued, one batch per connection. A Remote that does not read what
    /// is sent to it is disconnected instead of waited for.
    fn flush(&mut self) {
        for (conn, batch) in self.batches.drain() {
            let Some(link) = self.open.get(&conn) else {
                continue;
            };
            match link.outbound.try_send(batch) {
                Ok(()) => continue,
                Err(TrySendError::Full(_)) => {
                    warn!(conn, "closing: the Remote does not read its messages");
                }
                Err(TrySendError::Closed(_)) => debug!(conn, "the connection is closed"),
            }
            link.cancel.cancel();
            self.open.remove(&conn);
        }
    }
}

/// The engine's side of the lane that executes the commands of an entity.
struct EntityLink {
    jobs: mpsc::Sender<Job>,
    /// The registration of the entity's handler in the lane.
    key: u64,
    /// Tells the lane that the entity was removed.
    removed: CancellationToken,
}

/// The lanes of the entities, by entity id, and the holds handed to them.
#[derive(Default)]
struct Workers {
    links: HashMap<String, EntityLink>,
    /// The holds that have not ended, by their number.
    holds: HashMap<u64, HoldTicket>,
    /// The holds that ended and may not be released yet.
    ending: Vec<HoldTicket>,
    /// How long a command waits for the connection of its device; zero for not at all.
    connect_wait: Duration,
    /// The waits set for single devices, by device id, in place of `connect_wait`.
    device_waits: HashMap<String, Duration>,
    /// The connection each device reported last, by device id, changed at each report.
    connections: HashMap<String, watch::Sender<DeviceConnection>>,
}

impl Executor {
    /// Tells the lane to forget the handler: its entity was not added, or keeps the handler
    /// it has.
    fn forget(self) {
        if let Self::Lane { removed, .. } = self {
            removed.cancel();
        }
    }
}

impl Workers {
    /// Takes what executes the commands of an entity that was added.
    fn install(
        &mut self,
        entity_id: String,
        executor: Executor,
        voice_handlers: &mut HashMap<String, ErasedVoiceHandler>,
    ) {
        match executor {
            Executor::Lane { jobs, key, removed } => {
                let link = EntityLink { jobs, key, removed };
                self.links.insert(entity_id, link);
            }
            Executor::Voice(handler) => {
                voice_handlers.insert(entity_id, handler);
            }
        }
    }

    fn remove(&mut self, entity_id: &str) {
        if let Some(link) = self.links.remove(entity_id) {
            link.removed.cancel();
        }
    }

    /// Hands a command to the lane of its entity. Returns the error to answer the command
    /// with if the lane cannot take it.
    fn dispatch(&mut self, dispatch: Dispatch) -> Result<(), (ConnId, u32, CommandError)> {
        let (conn, req_id) = (dispatch.conn, dispatch.req_id);
        let not_found = |id: &str| CommandError::NotFound(format!("entity {id}"));
        // A hold that does not reach its lane has nothing to release.
        let ticket = dispatch.hold.as_ref().map(|hold| {
            let ticket = HoldTicket::default();
            self.holds.insert(hold.id, ticket.clone());
            ticket
        });
        let settle = |ticket: &Option<HoldTicket>| ticket.iter().for_each(HoldTicket::settle);
        let Some(link) = self.links.get(&dispatch.entity_id) else {
            settle(&ticket);
            return Err((conn, req_id, not_found(&dispatch.entity_id)));
        };
        let now = tokio::time::Instant::now();
        let connecting = dispatch.connecting.and_then(|device| {
            let wait = self.device_waits.get(&device).copied();
            let wait = wait.unwrap_or(self.connect_wait);
            let connection = self.connections.get(&device).filter(|_| !wait.is_zero())?;
            let connection = connection.subscribe();
            let released = *connection.borrow() == DeviceConnection::Connected;
            Some(ConnectWait {
                connection,
                until: now + wait,
                released,
            })
        });
        let hold = dispatch.hold.zip(ticket.clone());
        let hold = hold.map(|(hold, ticket)| HeldJob {
            command: hold.command,
            ticket,
        });
        let error = match link.jobs.try_send(Job {
            conn,
            req_id,
            key: link.key,
            entity_id: dispatch.entity_id,
            cmd_id: dispatch.cmd_id,
            params: dispatch.params,
            arrived: now,
            hold,
            connecting,
        }) {
            Ok(()) => return Ok(()),
            Err(TrySendError::Full(job)) => {
                warn!(entity = job.entity_id, "too many commands are waiting");
                CommandError::ServiceUnavailable("too many commands are waiting".into())
            }
            Err(TrySendError::Closed(job)) => not_found(&job.entity_id),
        };
        settle(&ticket);
        Err((conn, req_id, error))
    }

    /// Ends a hold: its lane releases it.
    fn end_hold(&mut self, hold: u64, reason: ReleaseReason) {
        if let Some(ticket) = self.holds.remove(&hold) {
            ticket.end(reason);
            self.ending.retain(|ending| !ending.is_settled());
            self.ending.push(ticket);
        }
    }

    /// Ends all holds as the driver stops, and waits a moment for their release.
    async fn release_all(&mut self) {
        let holds: Vec<u64> = self.holds.keys().copied().collect();
        for hold in holds {
            self.end_hold(hold, ReleaseReason::Shutdown);
        }
        let pending = self.ending.drain(..).filter(|ticket| !ticket.is_settled());
        let released = futures_util::future::join_all(pending.map(HoldTicket::settled));
        if tokio::time::timeout(RELEASE_GRACE, released).await.is_err() {
            warn!("a held button was not released before the driver stopped");
        }
    }
}

/// Runs the engine until `shutdown` is cancelled.
///
/// `sender` is the engine's own queue, for the timers and setup flows it starts. `flow` is the
/// setup flow of the driver, if it has one, with the setup timeout, `discovery` what it
/// discovers devices with, and `artwork` the store that is told which artwork is in use.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn run(
    mut core: Core,
    mut commands: mpsc::Receiver<Command>,
    sender: mpsc::WeakSender<Command>,
    flow: Option<(ErasedFlow, Option<Duration>)>,
    discovery: Discovery,
    command_timeout: Duration,
    connect_wait: Duration,
    refresh_wait: Duration,
    hold_timeout: Duration,
    remotes: watch::Sender<Arc<[RemoteInfo]>>,
    #[cfg(feature = "artwork")] artwork: crate::artwork::ArtworkStore,
    shutdown: CancellationToken,
) {
    // The media browsers of the media players, by entity id, and how many requests they are
    // answering at the moment.
    let mut browsers: HashMap<String, ErasedBrowser> = HashMap::new();
    let mut browsing = 0_usize;
    // The setup flow that is running.
    let mut setup: Option<FlowLink> = None;
    let mut links = Links::default();
    let mut workers = Workers {
        connect_wait,
        ..Workers::default()
    };
    // Where the driver reads whether a device is wanted, by device id.
    let mut wanted: HashMap<String, watch::Sender<Use>> = HashMap::new();
    // The voice handlers of the voice assistants, by entity id, and the running sessions.
    let mut voice_handlers: HashMap<String, ErasedVoiceHandler> = HashMap::new();
    let mut voice_sessions: HashMap<u64, VoiceLink> = HashMap::new();
    // The refresh functions of the hubs, by device id, and the refreshes that run.
    let mut refreshes: HashMap<String, ErasedRefresh> = HashMap::new();
    let mut refreshing: HashMap<String, AbortHandle> = HashMap::new();
    loop {
        let command = tokio::select! {
            () = shutdown.cancelled() => break,
            command = commands.recv() => match command {
                Some(command) => command,
                None => break,
            },
        };
        core.set_now(std::time::SystemTime::now());
        // A failed reply means the caller does not wait for it anymore.
        let effects = match command {
            Command::Open {
                conn,
                header_auth,
                link,
            } => {
                links.open.insert(conn, link);
                core.handle(Input::Connected { conn, header_auth })
            }
            Command::AddEntity {
                def,
                attributes,
                instance,
                device,
                executor,
                browser,
                reply,
            } => {
                let id = def.entity_id.clone();
                let voice = matches!(executor, Executor::Voice(_));
                let added = core.add_entity(def, attributes, instance, device, voice);
                let (result, effects) = split(added);
                if result.is_ok() {
                    if let Some(browser) = browser {
                        core.set_browsable(&id);
                        browsers.insert(id.clone(), browser);
                    }
                    workers.install(id, executor, &mut voice_handlers);
                } else {
                    // The lane forgets the handler of an entity that was not added.
                    executor.forget();
                }
                let _ = reply.send(result);
                effects
            }
            Command::ApplyList {
                device,
                instance,
                replaces,
                items,
                reply,
            } => {
                let mut entities = Vec::with_capacity(items.len());
                let mut executors = Vec::with_capacity(items.len());
                for item in items {
                    let voice = matches!(item.executor, Executor::Voice(_));
                    executors.push((item.def.entity_id.clone(), item.executor, item.browser));
                    entities.push(ListEntity {
                        def: item.def,
                        attributes: item.attributes,
                        instance: item.instance,
                        voice,
                    });
                }
                match core.apply_list(&device, instance, entities, replaces) {
                    Ok(applied) => {
                        // First what is gone: an id can be removed and added in one list.
                        for entity in &applied.removed {
                            workers.remove(entity);
                            voice_handlers.remove(entity);
                            browsers.remove(entity);
                        }
                        for ((id, executor, browser), kept) in
                            executors.into_iter().zip(&applied.kept)
                        {
                            // An entity that is kept keeps what executes its commands.
                            if kept.is_some() {
                                executor.forget();
                                continue;
                            }
                            if let Some(browser) = browser {
                                core.set_browsable(&id);
                                browsers.insert(id.clone(), browser);
                            }
                            workers.install(id, executor, &mut voice_handlers);
                        }
                        let _ = reply.send(Ok(applied.kept));
                        applied.effects
                    }
                    Err(error) => {
                        executors
                            .into_iter()
                            .for_each(|(_, executor, _)| executor.forget());
                        let _ = reply.send(Err(error));
                        Vec::new()
                    }
                }
            }
            Command::AddDevice {
                id,
                instance,
                hub,
                wanted: sender,
                reply,
            } => {
                let added = if hub {
                    core.add_hub(id.clone(), instance)
                } else {
                    core.add_device(id.clone(), instance).map(|()| Vec::new())
                };
                let (result, effects) = split(added);
                if result.is_ok() {
                    // Before the effects: a hub can be wanted the moment it is added.
                    wanted.insert(id, sender);
                }
                let _ = reply.send(result);
                effects
            }
            Command::SetRefresh {
                device,
                instance,
                refresh,
            } => {
                // Nothing for a hub that was removed, also when a device with the same id
                // was added since.
                if core.has_device(&device, instance) {
                    refreshes.insert(device.clone(), refresh);
                }
                core.handle(Input::SetRefresh { device, instance })
            }
            Command::RemoveDevice {
                id,
                instance,
                reply,
            } => {
                // Nothing for a device that was removed already, also when another device
                // with the same id was added since.
                let current = core.has_device(&id, instance);
                let (entities, effects) = core.remove_device(&id, instance);
                for entity in &entities {
                    workers.remove(entity);
                    voice_handlers.remove(entity);
                    browsers.remove(entity);
                }
                if current {
                    // Closes the channels: whoever waits for the device to be wanted or
                    // connected is told.
                    wanted.remove(&id);
                    workers.connections.remove(&id);
                    workers.device_waits.remove(&id);
                    refreshes.remove(&id);
                    if let Some(refresh) = refreshing.remove(&id) {
                        refresh.abort();
                    }
                }
                let _ = reply.send(Ok(()));
                effects
            }
            Command::RedefineEntity {
                def,
                instance,
                reply,
            } => {
                let (result, effects) = split(core.redefine_entity(def, instance));
                let _ = reply.send(result);
                effects
            }
            Command::SetConnectWait {
                device,
                instance,
                wait,
            } => {
                // Nothing for a device that was removed, also when another device with the
                // same id was added since.
                if core.has_device(&device, instance) {
                    match wait {
                        Some(wait) => workers.device_waits.insert(device, wait),
                        None => workers.device_waits.remove(&device),
                    };
                }
                Vec::new()
            }
            Command::RemoveEntity {
                id,
                instance,
                reply,
            } => {
                // Nothing for an entity that was removed already, also when another entity
                // with the same id was added since.
                if core.has_entity(&id, instance) {
                    workers.remove(&id);
                    voice_handlers.remove(&id);
                    browsers.remove(&id);
                }
                let effects = core.handle(Input::RemoveEntity { id, instance });
                let _ = reply.send(Ok(()));
                effects
            }
            Command::Input(input) => {
                match &input {
                    Input::Disconnected { conn } => {
                        links.open.remove(conn);
                    }
                    // The flow has returned.
                    Input::SetupFinished { setup: id, .. } => {
                        setup.take_if(|link| link.setup == *id);
                    }
                    // The voice handler has returned.
                    Input::VoiceFinished { session, .. } => {
                        voice_sessions.remove(session);
                    }
                    // A media browser has answered.
                    Input::MediaFinished { .. } => browsing = browsing.saturating_sub(1),
                    _ => {}
                }
                core.handle(input)
            }
        };

        let mut effects = VecDeque::from(effects);
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Send { conn, message } => {
                    #[cfg(feature = "artwork")]
                    let message = links.complete(conn, message);
                    links.send(conn, Outbound::Message(outgoing::to_text(&message)));
                }
                #[cfg(feature = "artwork")]
                Effect::Artwork { used, unused } => artwork.track(&used, &unused),
                Effect::Close { conn, code } => links.send(conn, Outbound::Close(code)),
                Effect::StartAuthTimer { conn } => {
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(AUTH_TIMEOUT).await;
                        if let Some(sender) = sender.upgrade() {
                            let timeout = Command::Input(Input::AuthTimeout { conn });
                            // An error means the engine has stopped.
                            let _ = sender.send(timeout).await;
                        }
                    });
                }
                Effect::StartAnswerTimer { conn, req_id } => {
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(refresh_wait).await;
                        if let Some(sender) = sender.upgrade() {
                            let timeout = Command::Input(Input::AnswerTimeout { conn, req_id });
                            // An error means the engine has stopped.
                            let _ = sender.send(timeout).await;
                        }
                    });
                }
                Effect::Refresh { device, what, run } => {
                    match (refreshes.get(&device), sender.upgrade()) {
                        (Some(refresh), Some(engine)) => {
                            let task = hub::spawn(refresh, device.clone(), what, run, engine);
                            refreshing.insert(device, task);
                        }
                        // The hub was removed in this very moment.
                        _ => {
                            let result = Ok(());
                            let finished = Input::RefreshFinished {
                                device,
                                run,
                                result,
                            };
                            effects.extend(core.handle(finished));
                        }
                    }
                }
                Effect::AbortRefresh { device } => {
                    if let Some(refresh) = refreshing.remove(&device) {
                        refresh.abort();
                    }
                }
                Effect::StartSetup { setup: id, request } => {
                    if let (Some((flow, timeout)), Some(engine)) = (&flow, sender.upgrade()) {
                        let handle =
                            IntegrationHandle::new(engine, command_timeout, discovery.clone())
                                .with_remotes(Remotes::new(remotes.subscribe()));
                        #[cfg(feature = "artwork")]
                        let handle = handle.with_artwork(artwork.clone());
                        setup = Some(setup::spawn(flow, id, request, handle, *timeout));
                    }
                }
                Effect::SetupReply {
                    setup: id,
                    page,
                    data,
                } => {
                    if let Some(link) = setup.as_ref().filter(|link| link.setup == id) {
                        // The core accepts one answer per page, and the flow empties the queue
                        // before it shows a page: there is room for an answer to a page the
                        // flow gave up and one to the page it shows.
                        let _ = link.replies.try_send((page, data));
                    }
                }
                Effect::AbortSetup { setup: id } => {
                    // Dropping the link fails the questions of the flow.
                    if let Some(link) = setup.take_if(|link| link.setup == id) {
                        link.aborted.cancel();
                    }
                }
                Effect::Connection { device, connection } => {
                    let link = workers.connections.entry(device);
                    link.or_insert_with(|| watch::Sender::new(connection))
                        .send_replace(connection);
                }
                Effect::Use {
                    device,
                    wanted: value,
                    woken,
                } => {
                    if let Some(sender) = wanted.get(&device) {
                        // One change, so that no one sees the value without its wake.
                        sender.send_modify(|device| {
                            if let Some(value) = value {
                                device.wanted = value;
                                if !value {
                                    device.releases += 1;
                                }
                            }
                            if woken {
                                device.wakes += 1;
                            }
                        });
                    }
                }
                Effect::Browse {
                    conn,
                    req_id,
                    entity_id,
                    query,
                    max_id,
                } => {
                    let refused = match (browsers.get(&entity_id), sender.upgrade()) {
                        (Some(_), Some(_)) if browsing >= MAX_BROWSING => {
                            warn!(entity = entity_id, "too many browse requests are running");
                            let busy = "too many browse requests are running";
                            Some(CommandError::ServiceUnavailable(busy.into()))
                        }
                        (Some(browser), Some(engine)) => {
                            browsing += 1;
                            let asked = media::Asked {
                                conn,
                                req_id,
                                entity_id: entity_id.clone(),
                            };
                            media::spawn(browser, query, max_id, asked, command_timeout, engine);
                            None
                        }
                        // The entity was removed in this very moment.
                        _ => Some(CommandError::NotFound(format!("entity {entity_id}"))),
                    };
                    if let Some(error) = refused {
                        let result = Err(error);
                        effects.extend(core.handle(Input::MediaFinished {
                            conn,
                            req_id,
                            entity_id,
                            result,
                        }));
                    }
                }
                Effect::StartVoice {
                    session,
                    info,
                    released,
                } => {
                    let handler = voice_handlers.get(&info.entity_id);
                    // The next report of the device: the one after the release.
                    let released = released
                        .and_then(|device| workers.connections.get(&device))
                        .map(watch::Sender::subscribe);
                    match (handler, sender.upgrade()) {
                        (Some(handler), Some(engine)) => {
                            let link = voice::spawn(handler, session, info, released, engine);
                            voice_sessions.insert(session, link);
                        }
                        // The entity was removed in this very moment.
                        _ => {
                            let result = Err(VoiceError::unexpected("the entity was removed"));
                            let finished = Input::VoiceFinished { session, result };
                            effects.extend(core.handle(finished));
                        }
                    }
                }
                Effect::VoiceAudio { session, chunk } => {
                    let Some(link) = voice_sessions.get(&session) else {
                        continue;
                    };
                    let item = chunk.map_or(AudioItem::End, AudioItem::Chunk);
                    if let Err(TrySendError::Full(_)) = link.audio.try_send(item) {
                        warn!(session, "the voice handler does not read the audio");
                        effects.extend(core.handle(Input::VoiceOverflow { session }));
                    }
                }
                Effect::AbortVoice { session } => {
                    // Dropping the link fails the handler's requests for audio.
                    if let Some(link) = voice_sessions.remove(&session) {
                        link.aborted.cancel();
                    }
                }
                Effect::StartHoldTimer { lane, generation } => {
                    let sender = sender.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(hold_timeout).await;
                        if let Some(sender) = sender.upgrade() {
                            let timeout = Command::Input(Input::HoldTimeout { lane, generation });
                            // An error means the engine has stopped.
                            let _ = sender.send(timeout).await;
                        }
                    });
                }
                Effect::EndHold { hold, reason } => workers.end_hold(hold, reason),
                Effect::Dispatch(dispatch) => {
                    let entity_id = dispatch.entity_id.clone();
                    if let Err((conn, req_id, error)) = workers.dispatch(dispatch) {
                        let result = Err(error);
                        effects.extend(core.handle(Input::CommandFinished {
                            conn,
                            req_id,
                            entity_id,
                            result,
                        }));
                    }
                }
            }
        }
        links.flush();
        if let Some(list) = core.take_remotes() {
            remotes.send_replace(list.into());
        }
    }
    workers.release_all().await;
}

/// The outcome for the caller and the effects of a change of the registry.
fn split(result: Result<Vec<Effect>, Error>) -> (Result<(), Error>, Vec<Effect>) {
    match result {
        Ok(effects) => (Ok(()), effects),
        Err(error) => (Err(error), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(capacity: usize) -> (Link, mpsc::Receiver<Batch>, CancellationToken) {
        let (outbound, receiver) = mpsc::channel(capacity);
        let cancel = CancellationToken::new();
        let link = Link {
            outbound,
            cancel: cancel.clone(),
            #[cfg(feature = "artwork")]
            artwork_base: "http://127.0.0.1:9090".into(),
        };
        (link, receiver, cancel)
    }

    fn message(n: usize) -> Outbound {
        Outbound::Message(n.to_string())
    }

    #[test]
    fn a_full_queue_closes_only_that_connection() {
        let (stalled, _stalled_rx, stalled_cancel) = link(1);
        let (healthy, mut healthy_rx, healthy_cancel) = link(2);
        let mut links = Links::default();
        links.open.insert(1, stalled);
        links.open.insert(2, healthy);

        for n in 0..2 {
            links.send(1, message(n));
            links.send(2, message(n));
            links.flush();
        }

        assert!(stalled_cancel.is_cancelled());
        assert!(!links.open.contains_key(&1));
        assert!(!healthy_cancel.is_cancelled());
        assert_eq!(healthy_rx.try_recv(), Ok(vec![message(0)]));
        assert_eq!(healthy_rx.try_recv(), Ok(vec![message(1)]));

        // Nothing happens for a connection that is gone.
        links.send(1, Outbound::Close(1008));
        links.flush();
    }

    #[test]
    fn a_step_counts_once_however_much_it_sends() {
        let (link, mut receiver, cancel) = link(1);
        let mut links = Links::default();
        links.open.insert(1, link);

        for n in 0..1000 {
            links.send(1, message(n));
        }
        links.send(1, Outbound::Close(1000));
        links.flush();

        assert!(!cancel.is_cancelled());
        let batch = receiver.try_recv().unwrap();
        assert_eq!(batch.len(), 1001);
        assert_eq!(batch[999], message(999));
        assert_eq!(batch[1000], Outbound::Close(1000));
    }

    #[test]
    fn a_connection_that_ended_is_dropped() {
        let (ended, ended_rx, ended_cancel) = link(1);
        drop(ended_rx);
        let mut links = Links::default();
        links.open.insert(1, ended);

        links.send(1, Outbound::Message("x".into()));
        links.flush();
        assert!(ended_cancel.is_cancelled());
        assert!(links.open.is_empty());
    }

    #[cfg(feature = "artwork")]
    #[test]
    fn each_connection_gets_the_artwork_urls_of_its_base() {
        let (mut one, mut one_rx, _) = link(1);
        one.artwork_base = "http://127.0.0.1:9090".into();
        let (mut two, mut two_rx, _) = link(1);
        two.artwork_base = "https://nas.example:9999".into();
        let mut links = Links::default();
        links.open.insert(1, one);
        links.open.insert(2, two);

        let attributes = serde_json::json!({ "media_image_url": "uc-artwork:abc/normal" });
        let state = crate::protocol::entity::EntityState {
            entity_type: "media_player",
            entity_id: "mp",
            attributes: attributes.as_object().unwrap(),
        };
        for conn in [1, 2] {
            let message = links.complete(conn, outgoing::entity_change(&state));
            links.send(conn, Outbound::Message(outgoing::to_text(&message)));
        }
        links.flush();
        let text = |batch: Batch| match &batch[0] {
            Outbound::Message(text) => text.clone(),
            Outbound::Close(_) => panic!("a message"),
        };
        let one = text(one_rx.try_recv().unwrap());
        assert!(
            one.contains("http://127.0.0.1:9090/artwork/abc/normal"),
            "{one}"
        );
        let two = text(two_rx.try_recv().unwrap());
        assert!(
            two.contains("https://nas.example:9999/artwork/abc/normal"),
            "{two}"
        );
    }

    fn dispatch(entity_id: &str, req_id: u32) -> Dispatch {
        Dispatch {
            conn: 3,
            req_id,
            entity_id: entity_id.to_owned(),
            cmd_id: "on".to_owned(),
            params: Map::new(),
            hold: None,
            connecting: None,
        }
    }

    #[test]
    fn a_command_goes_to_the_worker_of_its_entity() {
        let (jobs, mut jobs_rx) = mpsc::channel(1);
        let mut workers = Workers::default();
        workers
            .links
            .insert("switch-1".to_owned(), entity_link(jobs));

        assert!(workers.dispatch(dispatch("switch-1", 5)).is_ok());
        let job = jobs_rx.try_recv().unwrap();
        assert_eq!((job.conn, job.req_id), (3, 5));
        assert_eq!(
            (job.entity_id.as_str(), job.cmd_id.as_str()),
            ("switch-1", "on")
        );
    }

    #[test]
    fn a_command_that_cannot_wait_is_answered_with_an_error() {
        let (jobs, jobs_rx) = mpsc::channel(1);
        let mut workers = Workers::default();
        let link = entity_link(jobs);
        let removed = link.removed.clone();
        workers.links.insert("switch-1".to_owned(), link);

        assert!(workers.dispatch(dispatch("switch-1", 1)).is_ok());
        assert_eq!(
            workers.dispatch(dispatch("switch-1", 2)),
            Err((
                3,
                2,
                CommandError::ServiceUnavailable("too many commands are waiting".into())
            ))
        );
        // The worker ended, or there never was one.
        drop(jobs_rx);
        let not_found = |id: &str| CommandError::NotFound(format!("entity {id}"));
        assert_eq!(
            workers.dispatch(dispatch("switch-1", 3)),
            Err((3, 3, not_found("switch-1")))
        );
        assert_eq!(
            workers.dispatch(dispatch("other", 4)),
            Err((3, 4, not_found("other")))
        );

        // Removing the entity tells its lane.
        assert!(!removed.is_cancelled());
        workers.remove("switch-1");
        assert!(removed.is_cancelled());
        assert!(workers.links.is_empty());
    }

    fn entity_link(jobs: mpsc::Sender<Job>) -> EntityLink {
        EntityLink {
            jobs,
            key: 1,
            removed: CancellationToken::new(),
        }
    }
}
