//! The Remotes that are connected to the driver, for the driver to read.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use tokio::sync::watch;

use crate::Error;

/// Identifies a Remote for as long as its connection lasts. A Remote that connects again has
/// another id. It is the number the log shows as `conn`.
///
/// ```no_run
/// # fn example(handle: ucr_integration::IntegrationHandle) {
/// for remote in handle.remotes().get() {
///     println!("Remote {} is connected", remote.id);
/// }
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RemoteId(pub(crate) u64);

impl fmt::Display for RemoteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The entities a Remote subscribed to, as the Remote asked for them.
///
/// The ids are those of the requests of the Remote: they can name entities that the driver does
/// not have, or does not have yet. [`contains`](Self::contains) tells whether one id is
/// subscribed.
///
/// ```
/// use std::collections::BTreeSet;
/// use std::sync::Arc;
/// use ucr_integration::Subscribed;
///
/// let ids = BTreeSet::from(["light.kitchen".to_owned()]);
/// let only = Subscribed::Only(Arc::new(ids.clone()));
/// assert!(only.contains("light.kitchen"));
/// assert!(!only.contains("light.hall"));
///
/// let all_but = Subscribed::AllBut(Arc::new(ids));
/// assert!(!all_but.contains("light.kitchen"));
/// assert!(all_but.contains("light.hall"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Subscribed {
    /// These ids, also of entities that do not exist.
    Only(Arc<BTreeSet<String>>),
    /// All entities but these ids: the Remote subscribed to all entities, and unsubscribed
    /// from these.
    AllBut(Arc<BTreeSet<String>>),
}

impl Subscribed {
    /// Whether the Remote subscribed to the entity with this id.
    pub fn contains(&self, entity_id: &str) -> bool {
        match self {
            Self::Only(ids) => ids.contains(entity_id),
            Self::AllBut(ids) => !ids.contains(entity_id),
        }
    }
}

/// What the driver knows about a connected Remote. One item of [`Remotes`].
///
/// The library still decides what each Remote is sent. This is for a driver that has to tell
/// its hub which entities to report, and for texts in the language of the user.
///
/// ```no_run
/// # fn example(handle: ucr_integration::IntegrationHandle) {
/// // The entities any awake Remote wants to hear about.
/// let remotes = handle.remotes().get();
/// let awake = remotes.iter().filter(|remote| remote.awake);
/// let wanted = |id: &str| awake.clone().any(|remote| remote.subscribed.contains(id));
/// if wanted("light.kitchen") {
///     // Ask the hub to report this light.
/// }
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemoteInfo {
    /// Identifies the Remote for as long as its connection lasts.
    pub id: RemoteId,
    /// The host name of the Remote, if it reported one.
    pub hostname: Option<String>,
    /// The language of the Remote, such as `en_US` or `de_CH`, if it reported one. The library
    /// asks again when the Remote wakes up or asks to connect, since the user can change it.
    pub language: Option<String>,
    /// Whether the Remote uses its entities: it is not in standby, and it has not asked the
    /// driver to disconnect (`disconnect` without a `connect` since).
    pub awake: bool,
    /// What the Remote subscribed to.
    pub subscribed: Subscribed,
}

/// The Remotes that are connected and authenticated, as a value that can be waited on.
/// Returned by [`IntegrationHandle::remotes`](crate::IntegrationHandle::remotes).
///
/// The list changes when a Remote connects or leaves, goes to standby or wakes up, reports its
/// host name or language, or changes a subscription. A clone remembers on its own what it has
/// seen.
///
/// ```no_run
/// # async fn example(handle: ucr_integration::IntegrationHandle) -> Result<(), ucr_integration::Error> {
/// let mut remotes = handle.remotes();
/// loop {
///     for remote in remotes.get() {
///         let language = remote.language.as_deref().unwrap_or("en");
///         println!("{}: {language}, awake: {}", remote.id, remote.awake);
///     }
///     remotes.changed().await?;
/// }
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct Remotes {
    list: watch::Receiver<Arc<[RemoteInfo]>>,
}

impl Remotes {
    pub(crate) fn new(list: watch::Receiver<Arc<[RemoteInfo]>>) -> Self {
        Self { list }
    }

    /// The Remotes of no running driver: an empty list that never changes.
    pub(crate) fn none() -> Self {
        let (_, list) = watch::channel(Arc::from(Vec::new()));
        Self { list }
    }

    /// The Remotes that are connected and authenticated now, in the order they connected.
    pub fn get(&self) -> Vec<RemoteInfo> {
        self.list.borrow().to_vec()
    }

    /// Waits until the list changes and returns the new one. The first call waits for a
    /// change since [`IntegrationHandle::remotes`](crate::IntegrationHandle::remotes) was
    /// called.
    ///
    /// # Errors
    ///
    /// [`Error::Stopped`] if the driver is not running anymore.
    pub async fn changed(&mut self) -> Result<Vec<RemoteInfo>, Error> {
        self.list.changed().await.map_err(|_| Error::Stopped)?;
        Ok(self.list.borrow_and_update().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_list_of_no_driver_is_empty_and_never_changes() {
        let mut remotes = Remotes::none();
        assert!(remotes.get().is_empty());
        assert!(matches!(remotes.changed().await, Err(Error::Stopped)));
    }

    #[tokio::test]
    async fn a_change_is_seen_once() {
        let (sender, list) = watch::channel(Arc::from(Vec::new()));
        let mut remotes = Remotes::new(list);
        let remote = RemoteInfo {
            id: RemoteId(3),
            hostname: Some("remote-1".into()),
            language: None,
            awake: true,
            subscribed: Subscribed::Only(Arc::default()),
        };
        sender.send_replace(Arc::from(vec![remote.clone()]));
        assert_eq!(remotes.changed().await.unwrap(), [remote]);
        assert_eq!(remotes.get().len(), 1);
        assert_eq!(remotes.get()[0].id.to_string(), "3");
        let waiting = tokio::time::timeout(std::time::Duration::from_millis(20), remotes.changed());
        assert!(waiting.await.is_err());
    }
}
