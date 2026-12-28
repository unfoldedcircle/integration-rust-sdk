//! The media player entity.

use std::borrow::Cow;
use std::str::FromStr;
use std::time::SystemTime;

use serde_json::{Map, Value};
use tracing::warn;
use uc_api::MediaPlayerAttribute as Attribute;

use super::params::Params;
use super::remote::ReleaseReason;
use super::{CommandError, Entity, EntityKind, UNAVAILABLE, UNKNOWN, rules, sealed};
use crate::Text;

/// A device that plays audio or video: a receiver, a TV, a streaming box, a speaker.
///
/// ```
/// use ucr_integration::entity::{
///     MediaPlayer, MediaPlayerDeviceClass, MediaPlayerFeature, MediaPlayerState, MediaPlayerUpdate,
/// };
///
/// let receiver = MediaPlayer::entity("media_player.receiver", "Receiver")
///     .with_features([
///         MediaPlayerFeature::OnOff,
///         MediaPlayerFeature::Volume,
///         MediaPlayerFeature::VolumeUpDown,
///         MediaPlayerFeature::MuteToggle,
///         MediaPlayerFeature::SelectSource,
///         MediaPlayerFeature::MediaTitle,
///     ])
///     .with_device_class(MediaPlayerDeviceClass::Receiver)
///     .with_simple_commands(["ZONE2_ON", "ZONE2_OFF"])
///     .with_attributes(
///         MediaPlayerUpdate::new()
///             .state(MediaPlayerState::On)
///             .volume(35)
///             .source_list(["TV", "Bluetooth"])
///             .source("TV"),
///     );
/// ```
///
/// To let a Remote browse and search the media of the player, add it with
/// [`IntegrationHandle::add_media_player`](crate::IntegrationHandle::add_media_player) and a
/// [`MediaBrowser`](crate::media::MediaBrowser).
///
/// # Press and hold
///
/// A media player made with [`with_press_and_hold`](Entity::<MediaPlayer>::with_press_and_hold)
/// gets a held button as one [`MediaPlayerCommand::Hold`] and one
/// [`MediaPlayerCommand::Release`], for a TV or receiver whose held key has a function of its
/// own: a volume that ramps, a cursor that moves on, a context menu on a long press of enter.
///
/// - A tap is the command, as without the feature. A held button is sent again and again with
///   `press: true`; the first of these is the `Hold` of the command, such as
///   `Hold { command: CursorUp }`, and the library answers the others itself.
/// - Commands without parameters and simple commands can be held, not `On`, `Off` and `Toggle`.
/// - The hold ends as on the [`Remote`](super::Remote#press-and-hold): when the user releases the
///   button, after the [hold timeout](crate::IntegrationBuilder::hold_timeout) without a
///   request, when the Remote is gone or in standby, when another
///   command arrives for an entity of the same device, when the entity is removed, and when the
///   driver stops. Every `Hold` the handler was called with is followed by exactly one `Release`
///   before any other command of the device.
/// - Start the long press in `Hold` and return: the `Release` waits for the handler to return,
///   up to the command timeout.
#[derive(Debug, Clone, Copy)]
pub struct MediaPlayer;

impl MediaPlayer {
    /// Defines a media player entity without features; set them with
    /// [`with_features`](Entity::<MediaPlayer>::with_features).
    ///
    /// `id` identifies the entity in the driver and must not change, because the Remote stores
    /// it for every entity the user configured.
    pub fn entity(id: impl Into<String>, name: impl Into<Text>) -> Entity<MediaPlayer> {
        Entity::new(uc_api::EntityType::MediaPlayer.as_ref(), id, name)
    }
}

impl Entity<MediaPlayer> {
    /// Sets the features of the player, replacing the ones set before. The Remote offers the
    /// controls of the features, and shows the attributes that belong to them.
    #[must_use]
    pub fn with_features(mut self, features: impl IntoIterator<Item = MediaPlayerFeature>) -> Self {
        self.def.features = features.into_iter().map(|f| f.name()).collect();
        self
    }

    /// Adds the feature [`MediaPlayerFeature::PressAndHold`]: a held button arrives as one
    /// [`MediaPlayerCommand::Hold`] and one [`MediaPlayerCommand::Release`], see the
    /// [`MediaPlayer`](MediaPlayer#press-and-hold). Call it after
    /// [`with_features`](Self::with_features), which replaces the features.
    #[must_use]
    pub fn with_press_and_hold(mut self) -> Self {
        let feature = MediaPlayerFeature::PressAndHold.name();
        if !self.def.features.contains(&feature) {
            self.def.features.push(feature);
        }
        self
    }

    /// Sets what kind of player it is. The Remote may show another icon for it.
    #[must_use]
    pub fn with_device_class(mut self, class: MediaPlayerDeviceClass) -> Self {
        let class = match class {
            MediaPlayerDeviceClass::Receiver => uc_api::MediaPlayerDeviceClass::Receiver,
            MediaPlayerDeviceClass::SetTopBox => uc_api::MediaPlayerDeviceClass::SetTopBox,
            MediaPlayerDeviceClass::Speaker => uc_api::MediaPlayerDeviceClass::Speaker,
            MediaPlayerDeviceClass::StreamingBox => uc_api::MediaPlayerDeviceClass::StreamingBox,
            MediaPlayerDeviceClass::Tv => uc_api::MediaPlayerDeviceClass::TV,
        };
        self.def.device_class = Some(class.as_ref().to_owned());
        self
    }

    /// Sets commands of the device that no feature covers. The user can put them on buttons;
    /// the handler receives them as [`MediaPlayerCommand::Simple`]. A name has uppercase letters,
    /// digits and the characters `/_.:+#*°@%()?-`, up to 60 characters.
    #[must_use]
    pub fn with_simple_commands<S: Into<String>>(
        mut self,
        commands: impl IntoIterator<Item = S>,
    ) -> Self {
        let option = uc_api::MediaPlayerOptionField::SimpleCommands.as_ref();
        let commands: Vec<String> = commands.into_iter().map(Into::into).collect();
        self.def.options.insert(option.to_owned(), commands.into());
        self
    }

    /// Sets how many volume levels the device has, from 2 to 100. The default is 100.
    #[must_use]
    pub fn with_volume_steps(mut self, steps: u8) -> Self {
        let option = uc_api::MediaPlayerOptionField::VolumeSteps.as_ref();
        self.def.options.insert(option.to_owned(), steps.into());
        self
    }

    /// Sets whether the ids that browsing and searching return stay valid, so that the Remote
    /// can store them, for example in a shortcut. Without it, both always return stable ids.
    #[must_use]
    pub fn with_stable_ids(mut self, browse: StableIds, search: StableIds) -> Self {
        let option = uc_api::MediaPlayerOptionField::StableIdSupport.as_ref();
        let bits = browse.bits() | search.bits() << 2;
        self.def.options.insert(option.to_owned(), bits.into());
        self
    }
}

/// Whether the media ids of browsing or searching stay valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StableIds {
    /// The ids always stay valid.
    Always,
    /// The ids stay valid when the request asks for it with
    /// [`stable_ids`](crate::media::BrowseRequest::stable_ids), which may cost time.
    OnRequest,
    /// The ids may change.
    Never,
}

impl StableIds {
    /// The bits of the option for browsing; searching uses them two bits higher.
    fn bits(self) -> u8 {
        match self {
            Self::Always => 0b01,
            Self::OnRequest => 0b10,
            Self::Never => 0,
        }
    }
}

/// Defines the features with their documentation, and their names from the `uc_api` enum.
macro_rules! features {
    ($($(#[$doc:meta])* $feature:ident,)+) => {
        /// What a media player can do or report.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum MediaPlayerFeature {
            $($(#[$doc])* $feature,)+
        }

        impl MediaPlayerFeature {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$feature,)+];

            fn name(self) -> String {
                let feature = match self {
                    $(Self::$feature => uc_api::MediaPlayerFeature::$feature,)+
                };
                feature.as_ref().to_owned()
            }
        }
    };
}

features! {
    /// It can be turned on and off.
    OnOff,
    /// It can toggle its power.
    Toggle,
    /// Its volume can be set to a level.
    Volume,
    /// Its volume can be stepped up and down.
    VolumeUpDown,
    /// It can toggle mute.
    MuteToggle,
    /// It can be muted.
    Mute,
    /// It can be unmuted.
    Unmute,
    /// It can toggle between playing and paused.
    PlayPause,
    /// It can stop.
    Stop,
    /// It can skip to the next item.
    Next,
    /// It can go to the previous item.
    Previous,
    /// It can fast forward.
    FastForward,
    /// It can rewind.
    Rewind,
    /// It has a repeat mode.
    Repeat,
    /// It can shuffle.
    Shuffle,
    /// It can seek to a position.
    Seek,
    /// It reports the duration of the media.
    MediaDuration,
    /// It reports the position in the media.
    MediaPosition,
    /// It reports the title of the media.
    MediaTitle,
    /// It reports the artist of the media.
    MediaArtist,
    /// It reports the album of the media.
    MediaAlbum,
    /// It reports an image of the media.
    MediaImageUrl,
    /// It reports the type of the media.
    MediaType,
    /// It has a directional pad with an enter key.
    DPad,
    /// It has number keys.
    Numpad,
    /// It has a home key.
    Home,
    /// It has a menu key.
    Menu,
    /// It has a context menu key.
    ContextMenu,
    /// It has a programme guide.
    Guide,
    /// It has an info key.
    Info,
    /// It has the red, green, yellow and blue keys.
    ColorButtons,
    /// It has channel up and down.
    ChannelSwitcher,
    /// An input source can be selected.
    SelectSource,
    /// A sound mode can be selected.
    SelectSoundMode,
    /// It can eject the media.
    Eject,
    /// It can open and close, for example a disc tray.
    OpenClose,
    /// The audio track can be switched.
    AudioTrack,
    /// The subtitle can be switched.
    Subtitle,
    /// It can record.
    Record,
    /// It has a settings menu.
    Settings,
    /// A held button arrives as one [`MediaPlayerCommand::Hold`] and one
    /// [`MediaPlayerCommand::Release`], see
    /// [`with_press_and_hold`](Entity::<MediaPlayer>::with_press_and_hold).
    PressAndHold,
    /// It can play a media item by its id.
    PlayMedia,
    /// It can play a media item now, next, or add it to the queue.
    PlayMediaAction,
    /// Its playlist can be cleared.
    ClearPlaylist,
    /// Its media can be browsed.
    BrowseMedia,
    /// Its media can be searched.
    SearchMedia,
    /// It reports the media classes a search can be limited to.
    SearchMediaClasses,
    /// It can be grouped with other players for synchronous playback: it reports its
    /// [`group_members`](MediaPlayerUpdate::group_members) and
    /// [`group_candidates`](MediaPlayerUpdate::group_candidates), and handles
    /// [`Join`](MediaPlayerCommand::Join), [`Unjoin`](MediaPlayerCommand::Unjoin),
    /// [`UnjoinMembers`](MediaPlayerCommand::UnjoinMembers) and
    /// [`SetGroup`](MediaPlayerCommand::SetGroup).
    Grouping,
    /// The volume of the whole group can be set and stepped up and down: it reports its
    /// [`group_volume`](MediaPlayerUpdate::group_volume).
    GroupVolume,
    /// The whole group can be muted and unmuted: it reports
    /// [`group_muted`](MediaPlayerUpdate::group_muted).
    GroupMute,
    /// It can take over the playback of another player: it reports its
    /// [`transfer_sources`](MediaPlayerUpdate::transfer_sources), and handles
    /// [`TransferPlayback`](MediaPlayerCommand::TransferPlayback).
    TransferPlayback,
}

/// The most characters of the name of a player of a group.
const MAX_GROUP_MEMBER_NAME: usize = 64;

/// A player of a group: one that plays in sync with another, or one that can be grouped with
/// it. For the feature [`Grouping`](MediaPlayerFeature::Grouping).
///
/// The player is an entity the driver offers; a Remote does not need to have it configured.
/// For a player it has not configured, a Remote shows the name given here; for a configured
/// one it shows the name of the entity.
///
/// ```
/// use ucr_integration::entity::{GroupMember, MediaPlayerUpdate};
///
/// let update = MediaPlayerUpdate::new()
///     .group_members([
///         GroupMember::new("media_player.living_room").with_name("Living room"),
///         GroupMember::new("media_player.kitchen").with_name("Kitchen"),
///     ])
///     .group_candidates([GroupMember::new("media_player.bedroom").with_name("Bedroom")]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupMember {
    entity_id: String,
    name: Option<String>,
    fixed: bool,
}

impl GroupMember {
    /// The player with this entity id of the driver.
    pub fn new(entity_id: impl Into<String>) -> Self {
        Self {
            entity_id: entity_id.into(),
            name: None,
            fixed: false,
        }
    }

    /// Sets the name a Remote shows for the player if it has not configured it. At most 64
    /// characters are sent.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Marks a member that cannot be removed from the group. For
    /// [`group_members`](MediaPlayerUpdate::group_members).
    #[must_use]
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }
}

/// The players of a group attribute as the API defines them. A player without an entity id is
/// left out, a name is cut to its limit, an empty name is not sent. The number of players is
/// not limited: that is for the Remote to do.
fn group_players(
    attribute: Attribute,
    players: impl IntoIterator<Item = GroupMember>,
) -> Vec<Value> {
    let attribute = attribute.as_ref();
    let mut players: Vec<GroupMember> = players.into_iter().collect();
    players.retain(|player| {
        let has_id = !player.entity_id.is_empty();
        if !has_id {
            warn!("a player of `{attribute}` without an entity id is not sent");
        }
        has_id
    });
    let player = |player: GroupMember| {
        let mut object = Map::with_capacity(3);
        if player.fixed {
            object.insert("fixed".to_owned(), true.into());
        }
        if let Some(mut name) = player.name.filter(|name| !name.is_empty()) {
            if let Some((end, _)) = name.char_indices().nth(MAX_GROUP_MEMBER_NAME) {
                let entity_id = &player.entity_id;
                warn!(
                    %entity_id,
                    "the name of a player of `{attribute}` is cut to {MAX_GROUP_MEMBER_NAME} characters"
                );
                name.truncate(end);
            }
            object.insert("name".to_owned(), name.into());
        }
        object.insert("entity_id".to_owned(), player.entity_id.into());
        Value::Object(object)
    };
    players.into_iter().map(player).collect()
}

/// The kind of a media player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MediaPlayerDeviceClass {
    /// An audio-video receiver.
    Receiver,
    /// A set-top box.
    SetTopBox,
    /// A smart speaker or a stereo.
    Speaker,
    /// A box for streaming services.
    StreamingBox,
    /// A television.
    Tv,
}

/// The state of a media player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MediaPlayerState {
    /// The player is on.
    On,
    /// The player is off.
    Off,
    /// The player plays.
    Playing,
    /// The player is paused.
    Paused,
    /// The player is in a low-power state and accepts commands.
    Standby,
    /// The player is buffering to start playing.
    Buffering,
    /// The player cannot be reached. The Remote shows it as inactive.
    Unavailable,
    /// The player can be reached, but its state is not known.
    Unknown,
}

/// What a player repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RepeatMode {
    /// Nothing.
    Off,
    /// The whole playlist.
    All,
    /// The current item.
    One,
}

impl RepeatMode {
    fn name(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::All => "ALL",
            Self::One => "ONE",
        }
    }
}

/// When a media item is to be played.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PlayAction {
    /// Now, instead of what is playing.
    PlayNow,
    /// After the current item.
    PlayNext,
    /// At the end of the queue.
    AddToQueue,
    /// An action of the driver.
    Other(String),
}

impl PlayAction {
    fn name(&self) -> &str {
        match self {
            Self::PlayNow => "PLAY_NOW",
            Self::PlayNext => "PLAY_NEXT",
            Self::AddToQueue => "ADD_TO_QUEUE",
            Self::Other(name) => name,
        }
    }
}

/// A change of attributes of a media player. Only what is set is reported.
///
/// ```
/// use ucr_integration::entity::{MediaPlayerState, MediaPlayerUpdate};
///
/// let now_playing = MediaPlayerUpdate::new()
///     .state(MediaPlayerState::Playing)
///     .title("So What")
///     .artist("Miles Davis")
///     .album("Kind of Blue")
///     .duration(562)
///     .position(0);
/// ```
///
/// A [`MediaPlayerState`] can be used wherever an update is expected. When the media ends or
/// the player has none, [`clear_media`](Self::clear_media) clears everything that describes it.
///
/// ```
/// use ucr_integration::entity::{MediaPlayerState, MediaPlayerUpdate};
///
/// let stopped = MediaPlayerUpdate::new().state(MediaPlayerState::On).clear_media();
/// ```
///
/// For a device that reports the whole media with each change,
/// [`replace_media`](Self::replace_media) clears what the update does not give.
///
/// ```
/// use ucr_integration::entity::{MediaPlayerState, MediaPlayerUpdate};
///
/// // The next track has no album: the album of the track before is cleared.
/// let next = MediaPlayerUpdate::from(MediaPlayerState::Playing)
///     .replace_media()
///     .title("Freddie Freeloader")
///     .artist("Miles Davis")
///     .position(0);
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaPlayerUpdate {
    attributes: Map<String, Value>,
    /// Whether the media information the update does not give is cleared.
    replace_media: bool,
}

/// The media information that [`MediaPlayerUpdate::replace_media`] replaces, besides the
/// position and its time.
const REPLACED_MEDIA: [Attribute; 7] = [
    Attribute::MediaDuration,
    Attribute::MediaTitle,
    Attribute::MediaArtist,
    Attribute::MediaAlbum,
    Attribute::MediaPlaylist,
    Attribute::MediaId,
    Attribute::MediaType,
];

impl MediaPlayerUpdate {
    /// An update that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    fn set(mut self, attribute: Attribute, value: impl Into<Value>) -> Self {
        self.attributes
            .insert(attribute.as_ref().to_owned(), value.into());
        self
    }

    /// Sends `null` for the attributes: the Remote no longer shows a value for them.
    fn clear(mut self, attributes: &[Attribute]) -> Self {
        for attribute in attributes {
            self.attributes
                .insert(attribute.as_ref().to_owned(), Value::Null);
        }
        self
    }

    /// Clears everything that describes the media: the position and its time, the duration,
    /// the title, artist, album and playlist, the id and type, and the images. For a player
    /// that stopped, or plays something it cannot describe. A value set before in the same
    /// update is cleared as well; one set after is kept.
    #[must_use]
    pub fn clear_media(self) -> Self {
        self.clear(&[
            Attribute::MediaPosition,
            Attribute::MediaPositionUpdatedAt,
            Attribute::MediaDuration,
            Attribute::MediaTitle,
            Attribute::MediaArtist,
            Attribute::MediaAlbum,
            Attribute::MediaPlaylist,
            Attribute::MediaId,
            Attribute::MediaType,
            Attribute::MediaImageUrl,
            Attribute::MediaImageUrlSmall,
            Attribute::MediaImageUrlMedium,
            Attribute::MediaImageUrlLarge,
        ])
    }

    /// Replaces the media information: what the update gives of it is set, everything else of
    /// it is cleared, whatever the order of the calls. For a device that reports the whole
    /// media with each change, so that the artist of the track before does not stay when the
    /// next track has none.
    ///
    /// The media information is the title, artist, album and playlist, the id and type, the
    /// duration, and the position with its time. A position without its time keeps the rule
    /// of [`position`](Self::position): the library adds the time when the position or the
    /// state changed. A time that a clear such as [`clear_media`](Self::clear_media) left in
    /// the update counts as not given then. Without a position, both are cleared.
    ///
    /// The images are not part of it: they stay as they are, also when the update sets none.
    /// They often come later than the rest, from the `PlayerArtwork` of the feature `artwork`
    /// or from a driver that loads them. A
    /// driver that sets [`image_url`](Self::image_url) itself clears it when the media has
    /// none, with [`clear_media`](Self::clear_media) or by setting the image of the new media.
    #[must_use]
    pub fn replace_media(mut self) -> Self {
        self.replace_media = true;
        self
    }

    /// Clears the position and its time, so that the Remote stops counting, such as for a
    /// live stream.
    #[must_use]
    pub fn clear_position(self) -> Self {
        self.clear(&[Attribute::MediaPosition, Attribute::MediaPositionUpdatedAt])
    }

    /// Clears the duration of the media.
    #[must_use]
    pub fn clear_duration(self) -> Self {
        self.clear(&[Attribute::MediaDuration])
    }

    /// Clears the volume, such as for a player that does not report it at the moment.
    #[must_use]
    pub fn clear_volume(self) -> Self {
        self.clear(&[Attribute::Volume])
    }

    /// Clears whether the player is muted.
    #[must_use]
    pub fn clear_muted(self) -> Self {
        self.clear(&[Attribute::Muted])
    }

    /// Clears the repeat mode.
    #[must_use]
    pub fn clear_repeat(self) -> Self {
        self.clear(&[Attribute::Repeat])
    }

    /// Clears whether the player shuffles.
    #[must_use]
    pub fn clear_shuffle(self) -> Self {
        self.clear(&[Attribute::Shuffle])
    }

    /// Clears the source.
    #[must_use]
    pub fn clear_source(self) -> Self {
        self.clear(&[Attribute::Source])
    }

    /// Clears the list of sources.
    #[must_use]
    pub fn clear_source_list(self) -> Self {
        self.clear(&[Attribute::SourceList])
    }

    /// Clears the sound mode.
    #[must_use]
    pub fn clear_sound_mode(self) -> Self {
        self.clear(&[Attribute::SoundMode])
    }

    /// Clears the list of sound modes.
    #[must_use]
    pub fn clear_sound_mode_list(self) -> Self {
        self.clear(&[Attribute::SoundModeList])
    }

    /// Sets the state.
    #[must_use]
    pub fn state(self, state: MediaPlayerState) -> Self {
        let state = match state {
            MediaPlayerState::On => "ON",
            MediaPlayerState::Off => "OFF",
            MediaPlayerState::Playing => "PLAYING",
            MediaPlayerState::Paused => "PAUSED",
            MediaPlayerState::Standby => "STANDBY",
            MediaPlayerState::Buffering => "BUFFERING",
            MediaPlayerState::Unavailable => UNAVAILABLE,
            MediaPlayerState::Unknown => UNKNOWN,
        };
        self.set(Attribute::State, state)
    }

    /// Sets the volume, from 0 to 100. Larger values are reported as 100.
    #[must_use]
    pub fn volume(self, volume: u8) -> Self {
        self.set(Attribute::Volume, volume.min(100))
    }

    /// Sets whether the player is muted.
    #[must_use]
    pub fn muted(self, muted: bool) -> Self {
        self.set(Attribute::Muted, muted)
    }

    /// Sets the duration of the media in seconds.
    #[must_use]
    pub fn duration(self, seconds: u32) -> Self {
        self.set(Attribute::MediaDuration, seconds)
    }

    /// Sets the position in the media in seconds: a snapshot, valid at the
    /// [time](Self::position_updated_at) it was read. While the state is playing, the Remote
    /// counts on from it by itself, so don't send it every second.
    ///
    /// Send a new position whenever it no longer follows from the last one: when playback
    /// starts, pauses or resumes, after a seek, fast forward or rewind, when a new media item
    /// starts (also at 0 again), and when buffering ends. Send the state in the same update if
    /// it changed too. While playback goes on, a position every 10 to 60 seconds corrects the
    /// drift between the player and the Remote; more often only costs energy.
    ///
    /// A new position without its time is sent with the time the library received it, and so
    /// is the same position with a new state: a player that resumes where it paused counts
    /// from the resume.
    ///
    /// That time, like the one of [`position_at`](Self::position_at), comes from the clock of
    /// the host the driver runs on. Keep that clock in sync, for example with NTP. From
    /// Integration API 0.21.1 on, the Remote corrects a constant difference to the clock of a
    /// driver on another host, but a clock that jumps makes the shown position jump.
    #[must_use]
    pub fn position(self, seconds: u32) -> Self {
        self.set(Attribute::MediaPosition, seconds)
    }

    /// Sets the position in the media in seconds together with the time it was read from the
    /// device, on the clock of the driver's host: `SystemTime::now()` when the device
    /// answered, not when the update is sent, if the two differ. A new time restarts the
    /// count, also at the same position, such as 0 for the next track. The time is sent in
    /// RFC 3339 in UTC with milliseconds, as [`position_updated_at`](Self::position_updated_at)
    /// takes it.
    #[must_use]
    pub fn position_at(self, seconds: u32, measured: SystemTime) -> Self {
        self.position(seconds)
            .position_updated_at(crate::engine::timestamp(measured))
    }

    /// Sets the time the position was read, as an RFC 3339 date and time in UTC, preferably
    /// with milliseconds, such as `2026-12-11T10:00:00.000Z`. It is on the clock of the host
    /// the driver runs on: a device that reports the time of its position on its own clock
    /// needs a conversion first, for example the current time minus the age of the position.
    /// Don't forward the device's value.
    ///
    /// Change the time only when the position was read again, not when another attribute
    /// such as the volume changes: the position would be shown too far back. Leave it out
    /// when it is not known, rather than estimating it; the library then adds the time it
    /// received the position. A new time restarts the count, also at the same position, such
    /// as 0 for the next track. The library always sends it together with the position.
    /// [`position_at`](Self::position_at) takes the time as a `SystemTime`.
    #[must_use]
    pub fn position_updated_at(self, timestamp: impl Into<String>) -> Self {
        self.set(Attribute::MediaPositionUpdatedAt, timestamp.into())
    }

    /// Sets the title of the media.
    #[must_use]
    pub fn title(self, title: impl Into<String>) -> Self {
        self.set(Attribute::MediaTitle, title.into())
    }

    /// Sets the artist of the media.
    #[must_use]
    pub fn artist(self, artist: impl Into<String>) -> Self {
        self.set(Attribute::MediaArtist, artist.into())
    }

    /// Sets the album of the media.
    #[must_use]
    pub fn album(self, album: impl Into<String>) -> Self {
        self.set(Attribute::MediaAlbum, album.into())
    }

    /// Sets the id of the media, as the device knows it.
    #[must_use]
    pub fn media_id(self, id: impl Into<String>) -> Self {
        self.set(Attribute::MediaId, id.into())
    }

    /// Sets the type of the media: one of the content types of the Integration API, such as
    /// `music`, `video`, `movie` or `tv_show`, or a type of the driver.
    #[must_use]
    pub fn media_type(self, media_type: impl Into<String>) -> Self {
        self.set(Attribute::MediaType, media_type.into())
    }

    /// Sets the image of the media: a URL the Remote can fetch, or a data URI with a base64
    /// image. Prefer a URL: an image in the message makes every update large. The Remote
    /// scales it; a device that has the image in several sizes sets them with
    /// [`image_url_small`](Self::image_url_small), [`image_url_medium`](Self::image_url_medium)
    /// and [`image_url_large`](Self::image_url_large) instead.
    #[must_use]
    pub fn image_url(self, url: impl Into<String>) -> Self {
        self.set(Attribute::MediaImageUrl, url.into())
    }

    /// Sets the small size of the image of the media.
    #[must_use]
    pub fn image_url_small(self, url: impl Into<String>) -> Self {
        self.set(Attribute::MediaImageUrlSmall, url.into())
    }

    /// Sets the medium size of the image of the media.
    #[must_use]
    pub fn image_url_medium(self, url: impl Into<String>) -> Self {
        self.set(Attribute::MediaImageUrlMedium, url.into())
    }

    /// Sets the large size of the image of the media.
    #[must_use]
    pub fn image_url_large(self, url: impl Into<String>) -> Self {
        self.set(Attribute::MediaImageUrlLarge, url.into())
    }

    /// Sets the image of the media to artwork of an
    /// [`ArtworkStore`](crate::artwork::ArtworkStore). Each Remote gets it in the form it can
    /// show; with [all sizes](crate::artwork::ArtworkConfig::all_sizes), it also sets the
    /// small, medium and large image. Needs the feature `artwork`.
    #[cfg(feature = "artwork")]
    #[must_use]
    pub fn artwork(mut self, artwork: &crate::artwork::Artwork) -> Self {
        for (attribute, value) in artwork.player_attributes() {
            self.attributes.insert(attribute.to_owned(), value);
        }
        self
    }

    /// Clears the image of the media in all sizes.
    #[cfg(feature = "artwork")]
    pub(crate) fn clear_images(self) -> Self {
        self.clear(&[
            Attribute::MediaImageUrl,
            Attribute::MediaImageUrlSmall,
            Attribute::MediaImageUrlMedium,
            Attribute::MediaImageUrlLarge,
        ])
    }

    /// Sets the actions [`PlayMedia`](MediaPlayerCommand::PlayMedia) supports. A player with
    /// the feature [`PlayMediaAction`](MediaPlayerFeature::PlayMediaAction) must report them.
    #[must_use]
    pub fn play_media_actions(self, actions: impl IntoIterator<Item = PlayAction>) -> Self {
        let actions: Vec<String> = actions.into_iter().map(|a| a.name().to_owned()).collect();
        self.set(Attribute::PlayMediaAction, actions)
    }

    /// Sets the media classes a search can be limited to, such as `album` or `track`. For the
    /// feature [`SearchMediaClasses`](MediaPlayerFeature::SearchMediaClasses).
    #[must_use]
    pub fn search_media_classes<S: Into<String>>(
        self,
        classes: impl IntoIterator<Item = S>,
    ) -> Self {
        let classes: Vec<String> = classes.into_iter().map(Into::into).collect();
        self.set(Attribute::SearchMediaClasses, classes)
    }

    /// Sets the players grouped with this one for synchronous playback, this player included,
    /// with the leader of the group first if the device has one. No players: the player is not
    /// grouped. For the feature [`Grouping`](MediaPlayerFeature::Grouping).
    ///
    /// Every player of a group reports the same members. When a group changes, update each
    /// player that joined, left or stayed. A player that is a permanent group of other players
    /// reports its speakers and not itself.
    ///
    /// All players given are sent. A Remote limits their number.
    #[must_use]
    pub fn group_members(self, members: impl IntoIterator<Item = GroupMember>) -> Self {
        let attribute = Attribute::GroupMembers;
        self.set(attribute, group_players(attribute, members))
    }

    /// Sets the players that can be added to the group of this player, without this player. The
    /// current members are not needed: a Remote offers both lists to the user. For the feature
    /// [`Grouping`](MediaPlayerFeature::Grouping).
    ///
    /// All players given are sent. A Remote limits their number.
    #[must_use]
    pub fn group_candidates(self, candidates: impl IntoIterator<Item = GroupMember>) -> Self {
        let attribute = Attribute::GroupCandidates;
        self.set(attribute, group_players(attribute, candidates))
    }

    /// Sets the volume of the whole group, from 0 to 100. Larger values are reported as 100.
    /// Every player of a group reports the same one; for a player that is not grouped it is its
    /// own volume. For the feature [`GroupVolume`](MediaPlayerFeature::GroupVolume).
    #[must_use]
    pub fn group_volume(self, volume: u8) -> Self {
        self.set(Attribute::GroupVolume, volume.min(100))
    }

    /// Sets whether all players of the group that can be muted are muted. For the feature
    /// [`GroupMute`](MediaPlayerFeature::GroupMute).
    #[must_use]
    pub fn group_muted(self, muted: bool) -> Self {
        self.set(Attribute::GroupMuted, muted)
    }

    /// Sets the players whose playback can be moved to this player now, without this player and
    /// without players that follow the leader of a group. For the feature
    /// [`TransferPlayback`](MediaPlayerFeature::TransferPlayback).
    ///
    /// All players are sent; the Remote limits their number. A player without an entity id is left
    /// out.
    #[must_use]
    pub fn transfer_sources(self, sources: impl IntoIterator<Item = GroupMember>) -> Self {
        let attribute = Attribute::TransferSources;
        self.set(attribute, group_players(attribute, sources))
    }

    /// Sets the title of the playlist that is playing.
    #[must_use]
    pub fn playlist(self, title: impl Into<String>) -> Self {
        self.set(Attribute::MediaPlaylist, title.into())
    }

    /// Sets the repeat mode.
    #[must_use]
    pub fn repeat(self, mode: RepeatMode) -> Self {
        self.set(Attribute::Repeat, mode.name())
    }

    /// Sets whether the player shuffles.
    #[must_use]
    pub fn shuffle(self, shuffle: bool) -> Self {
        self.set(Attribute::Shuffle, shuffle)
    }

    /// Sets the selected input source.
    #[must_use]
    pub fn source(self, source: impl Into<String>) -> Self {
        self.set(Attribute::Source, source.into())
    }

    /// Sets the input sources that can be selected.
    #[must_use]
    pub fn source_list<S: Into<String>>(self, sources: impl IntoIterator<Item = S>) -> Self {
        let sources: Vec<String> = sources.into_iter().map(Into::into).collect();
        self.set(Attribute::SourceList, sources)
    }

    /// Sets the selected sound mode.
    #[must_use]
    pub fn sound_mode(self, mode: impl Into<String>) -> Self {
        self.set(Attribute::SoundMode, mode.into())
    }

    /// Sets the sound modes that can be selected.
    #[must_use]
    pub fn sound_mode_list<S: Into<String>>(self, modes: impl IntoIterator<Item = S>) -> Self {
        let modes: Vec<String> = modes.into_iter().map(Into::into).collect();
        self.set(Attribute::SoundModeList, modes)
    }
}

impl From<MediaPlayerState> for MediaPlayerUpdate {
    fn from(state: MediaPlayerState) -> Self {
        Self::new().state(state)
    }
}

/// A command for a media player.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MediaPlayerCommand {
    /// Turn the player on.
    On,
    /// Turn the player off.
    Off,
    /// Toggle the power.
    Toggle,
    /// Play if paused, pause if playing.
    PlayPause,
    /// Stop playing.
    Stop,
    /// Go to the previous item.
    Previous,
    /// Skip to the next item.
    Next,
    /// Fast forward.
    FastForward,
    /// Rewind.
    Rewind,
    /// Seek in the current item.
    #[non_exhaustive]
    Seek {
        /// The position in seconds.
        position: u32,
    },
    /// Set the volume to a level from 0 to 100.
    Volume(u8),
    /// Step the volume up.
    VolumeUp,
    /// Step the volume down.
    VolumeDown,
    /// Toggle mute.
    MuteToggle,
    /// Mute.
    Mute,
    /// Unmute.
    Unmute,
    /// Set the repeat mode.
    Repeat(RepeatMode),
    /// Turn shuffle on or off.
    Shuffle(bool),
    /// The next channel.
    ChannelUp,
    /// The previous channel.
    ChannelDown,
    /// Directional pad: up.
    CursorUp,
    /// Directional pad: down.
    CursorDown,
    /// Directional pad: left.
    CursorLeft,
    /// Directional pad: right.
    CursorRight,
    /// Directional pad: enter.
    CursorEnter,
    /// A number key, 0 to 9.
    Digit(u8),
    /// The red key.
    FunctionRed,
    /// The green key.
    FunctionGreen,
    /// The yellow key.
    FunctionYellow,
    /// The blue key.
    FunctionBlue,
    /// The home menu.
    Home,
    /// The menu.
    Menu,
    /// The context menu.
    ContextMenu,
    /// The programme guide.
    Guide,
    /// Information about what is playing.
    Info,
    /// Back, or exit a menu.
    Back,
    /// Select the input source with this name, one of the reported sources.
    SelectSource(String),
    /// Select the sound mode with this name, one of the reported sound modes.
    SelectSoundMode(String),
    /// Record, or open the recording menu.
    Record,
    /// Open the recordings.
    MyRecordings,
    /// Switch to live view.
    Live,
    /// Eject the media.
    Eject,
    /// Open or close.
    OpenClose,
    /// Switch the audio track.
    AudioTrack,
    /// Switch the subtitle.
    Subtitle,
    /// Open the settings.
    Settings,
    /// Play a media item, usually one that media browsing returned.
    #[non_exhaustive]
    PlayMedia {
        /// The id of the item.
        media_id: String,
        /// The type of the item.
        media_type: Option<String>,
        /// When to play it; `None` means now.
        action: Option<PlayAction>,
    },
    /// Remove all items from the playlist.
    ClearPlaylist,
    /// Add these players to the group of this player. If it is not grouped, it keeps playing and
    /// the others follow it. Players that are members already stay, and a player of another
    /// group leaves that one first.
    ///
    /// A Remote sends the group commands to any player of a group. If the device only takes a
    /// change at the leader or the permanent group, send it there: this player must not leave
    /// its group to form a new one.
    #[non_exhaustive]
    Join {
        /// The entity ids of the players to add. They are players the driver offers;
        /// a Remote does not need to have them configured. Answer one the driver does not
        /// know with [`CommandError::NotFound`].
        members: Vec<String>,
    },
    /// This player leaves its group. Not an error if it is not grouped.
    Unjoin,
    /// Remove these players from the group of this player, which stays in it.
    #[non_exhaustive]
    UnjoinMembers {
        /// The entity ids of the players to remove. One that is not a member of the
        /// group is ignored: it must not be removed from another group.
        members: Vec<String>,
    },
    /// Make the group consist of this player and these players: add the missing ones and remove
    /// the others. No players: this player plays alone.
    #[non_exhaustive]
    SetGroup {
        /// The entity ids of the players, like those of [`Join`](Self::Join). Answer a list that
        /// leaves out a [`fixed`](GroupMember::fixed) member with an error.
        members: Vec<String>,
    },
    /// Set the volume of the whole group to a level from 0 to 100. Of the player itself if it is
    /// not grouped, as for the other group volume and mute commands.
    GroupVolume(u8),
    /// Step the volume of the whole group up.
    GroupVolumeUp,
    /// Step the volume of the whole group down.
    GroupVolumeDown,
    /// Toggle mute of the whole group.
    GroupMuteToggle,
    /// Mute the whole group.
    GroupMute,
    /// Unmute the whole group.
    GroupUnmute,
    /// Move the playback of another player to this player. The source stops, and this player
    /// continues if the source was playing. A player that follows the leader of a group leaves that
    /// group first.
    #[non_exhaustive]
    TransferPlayback {
        /// The entity id of the player whose playback moves. None: a player that is playing, the
        /// driver selects it.
        source: Option<String>,
    },
    /// A command that is not one of the above: one of the simple commands of the entity
    /// ([`with_simple_commands`](Entity::<MediaPlayer>::with_simple_commands)). Answer a name
    /// the driver does not know with [`CommandError::NotImplemented`].
    Simple(String),
    /// A button is held: start the long press of the command, such as
    /// [`CursorUp`](Self::CursorUp) or a [`Simple`](Self::Simple) command. Only for a player with
    /// [`MediaPlayerFeature::PressAndHold`], once per hold; a [`Release`](Self::Release) follows.
    /// Start the long press and return.
    #[non_exhaustive]
    Hold {
        /// The held command.
        command: Box<MediaPlayerCommand>,
    },
    /// The held button is released, or the hold ended otherwise: end the long press of the
    /// command. Exactly once after every [`Hold`](Self::Hold) the handler was called with, also
    /// when it failed. The result is only logged.
    #[non_exhaustive]
    Release {
        /// The held command, as in the `Hold`.
        command: Box<MediaPlayerCommand>,
        /// Why the hold ended.
        reason: ReleaseReason,
    },
}

impl MediaPlayerCommand {
    /// The command with this name of the Integration API, such as `play_pause` or `seek`, and
    /// its parameters, read as the library reads a command of a Remote. For a driver that maps
    /// names of its own, such as the buttons of a device, to commands: the list of names stays
    /// the one of the library. A name that is no command of the API is
    /// [`Simple`](Self::Simple).
    ///
    /// ```
    /// use serde_json::json;
    /// use ucr_integration::entity::MediaPlayerCommand;
    ///
    /// let params = json!({ "media_position": 90 }).as_object().cloned().unwrap_or_default();
    /// let seek = MediaPlayerCommand::from_name("seek", params);
    /// assert!(matches!(seek, Ok(MediaPlayerCommand::Seek { position: 90, .. })));
    /// assert_eq!(
    ///     MediaPlayerCommand::from_name("play_pause", Default::default()),
    ///     Ok(MediaPlayerCommand::PlayPause)
    /// );
    /// ```
    ///
    /// # Errors
    ///
    /// [`CommandError::BadRequest`] if a parameter is missing or invalid.
    pub fn from_name(name: &str, params: Map<String, Value>) -> Result<Self, CommandError> {
        <MediaPlayer as EntityKind>::parse_command(name, params)
    }

    /// The command id of the Integration API, as a Remote sends it, such as `play_pause`: for
    /// log lines and error texts, also of a command the driver does not support. The way back
    /// from [`from_name`](Self::from_name). A [`Simple`](Self::Simple) command is its name. A
    /// [`Digit`](Self::Digit) above 9, which no Remote sends, is named `digit_9`.
    /// [`Unjoin`](Self::Unjoin) and [`UnjoinMembers`](Self::UnjoinMembers) are both `unjoin`, the
    /// one command of the API, without and with members. A [`Hold`](Self::Hold) is named as its
    /// command, a [`Release`](Self::Release) `stop_send`.
    ///
    /// The name stays valid after the command is taken apart: a fixed name is a `'static` text,
    /// and only the name of a simple command is copied.
    ///
    /// ```
    /// use ucr_integration::entity::MediaPlayerCommand;
    ///
    /// assert_eq!(MediaPlayerCommand::PlayPause.name(), "play_pause");
    /// assert_eq!(MediaPlayerCommand::Digit(3).name(), "digit_3");
    /// assert_eq!(MediaPlayerCommand::Simple("SLEEP".into()).name(), "SLEEP");
    /// ```
    pub fn name(&self) -> Cow<'static, str> {
        use uc_api::MediaPlayerCommand as Wire;
        let name: &'static str = match self {
            Self::On => Wire::On.as_ref(),
            Self::Off => Wire::Off.as_ref(),
            Self::Toggle => Wire::Toggle.as_ref(),
            Self::PlayPause => Wire::PlayPause.as_ref(),
            Self::Stop => Wire::Stop.as_ref(),
            Self::Previous => Wire::Previous.as_ref(),
            Self::Next => Wire::Next.as_ref(),
            Self::FastForward => Wire::FastForward.as_ref(),
            Self::Rewind => Wire::Rewind.as_ref(),
            Self::VolumeUp => Wire::VolumeUp.as_ref(),
            Self::VolumeDown => Wire::VolumeDown.as_ref(),
            Self::MuteToggle => Wire::MuteToggle.as_ref(),
            Self::Mute => Wire::Mute.as_ref(),
            Self::Unmute => Wire::Unmute.as_ref(),
            Self::ChannelUp => Wire::ChannelUp.as_ref(),
            Self::ChannelDown => Wire::ChannelDown.as_ref(),
            Self::CursorUp => Wire::CursorUp.as_ref(),
            Self::CursorDown => Wire::CursorDown.as_ref(),
            Self::CursorLeft => Wire::CursorLeft.as_ref(),
            Self::CursorRight => Wire::CursorRight.as_ref(),
            Self::CursorEnter => Wire::CursorEnter.as_ref(),
            Self::FunctionRed => Wire::FunctionRed.as_ref(),
            Self::FunctionGreen => Wire::FunctionGreen.as_ref(),
            Self::FunctionYellow => Wire::FunctionYellow.as_ref(),
            Self::FunctionBlue => Wire::FunctionBlue.as_ref(),
            Self::Home => Wire::Home.as_ref(),
            Self::Menu => Wire::Menu.as_ref(),
            Self::ContextMenu => Wire::ContextMenu.as_ref(),
            Self::Guide => Wire::Guide.as_ref(),
            Self::Info => Wire::Info.as_ref(),
            Self::Back => Wire::Back.as_ref(),
            Self::Record => Wire::Record.as_ref(),
            Self::MyRecordings => Wire::MyRecordings.as_ref(),
            Self::Live => Wire::Live.as_ref(),
            Self::Eject => Wire::Eject.as_ref(),
            Self::OpenClose => Wire::OpenClose.as_ref(),
            Self::AudioTrack => Wire::AudioTrack.as_ref(),
            Self::Subtitle => Wire::Subtitle.as_ref(),
            Self::Settings => Wire::Settings.as_ref(),
            Self::ClearPlaylist => Wire::ClearPlaylist.as_ref(),
            Self::Seek { .. } => Wire::Seek.as_ref(),
            Self::Volume(_) => Wire::Volume.as_ref(),
            Self::Repeat(_) => Wire::Repeat.as_ref(),
            Self::Shuffle(_) => Wire::Shuffle.as_ref(),
            Self::Digit(0) => Wire::Digit_0.as_ref(),
            Self::Digit(1) => Wire::Digit_1.as_ref(),
            Self::Digit(2) => Wire::Digit_2.as_ref(),
            Self::Digit(3) => Wire::Digit_3.as_ref(),
            Self::Digit(4) => Wire::Digit_4.as_ref(),
            Self::Digit(5) => Wire::Digit_5.as_ref(),
            Self::Digit(6) => Wire::Digit_6.as_ref(),
            Self::Digit(7) => Wire::Digit_7.as_ref(),
            Self::Digit(8) => Wire::Digit_8.as_ref(),
            Self::Digit(9) => Wire::Digit_9.as_ref(),
            Self::Digit(_) => Wire::Digit_9.as_ref(),
            Self::SelectSource(_) => Wire::SelectSource.as_ref(),
            Self::SelectSoundMode(_) => Wire::SelectSoundMode.as_ref(),
            Self::PlayMedia { .. } => Wire::PlayMedia.as_ref(),
            Self::Join { .. } => Wire::Join.as_ref(),
            // One command on the wire, without and with `group_members`.
            Self::Unjoin | Self::UnjoinMembers { .. } => Wire::Unjoin.as_ref(),
            Self::SetGroup { .. } => Wire::SetGroup.as_ref(),
            Self::GroupVolume(_) => Wire::GroupVolume.as_ref(),
            Self::GroupVolumeUp => Wire::GroupVolumeUp.as_ref(),
            Self::GroupVolumeDown => Wire::GroupVolumeDown.as_ref(),
            Self::GroupMuteToggle => Wire::GroupMuteToggle.as_ref(),
            Self::GroupMute => Wire::GroupMute.as_ref(),
            Self::GroupUnmute => Wire::GroupUnmute.as_ref(),
            Self::TransferPlayback { .. } => Wire::TransferPlayback.as_ref(),
            Self::Simple(name) => return Cow::Owned(name.clone()),
            Self::Hold { command } => return command.name(),
            Self::Release { .. } => Wire::StopSend.as_ref(),
        };
        Cow::Borrowed(name)
    }
}

/// Whether a media player holds the command `cmd_id` when it comes with `press: true` alone: a
/// simple command, or a command of the API without parameters other than `on`, `off`, `toggle`
/// and `stop_send`.
pub(crate) fn holds(cmd_id: &str) -> bool {
    use uc_api::MediaPlayerCommand as Wire;
    match Wire::from_str(cmd_id) {
        Ok(Wire::On | Wire::Off | Wire::Toggle | Wire::StopSend) => false,
        Ok(_) => MediaPlayer::parse_command(cmd_id, Map::new()).is_ok(),
        Err(_) => !cmd_id.is_empty(),
    }
}

impl sealed::Sealed for MediaPlayer {}

impl EntityKind for MediaPlayer {
    type Command = MediaPlayerCommand;
    type Update = MediaPlayerUpdate;

    fn validate(_features: &[String], options: &Map<String, Value>) -> Result<(), String> {
        use uc_api::MediaPlayerOptionField as Option;
        rules::integer_in(options, Option::VolumeSteps.as_ref(), 2..=100)?;
        rules::command_names(options, Option::SimpleCommands.as_ref())
    }

    fn parse_command(
        cmd_id: &str,
        params: Map<String, Value>,
    ) -> Result<Self::Command, CommandError> {
        use MediaPlayerCommand as Command;
        use uc_api::MediaPlayerCommand as Wire;

        let params = Params::new(params);
        let Ok(command) = Wire::from_str(cmd_id) else {
            return Ok(Command::Simple(cmd_id.to_owned()));
        };
        let invalid = |name: &str| CommandError::BadRequest(format!("invalid parameter: {name}"));
        let missing = |name: &str| CommandError::BadRequest(format!("missing parameter: {name}"));
        Ok(match command {
            Wire::On => Command::On,
            Wire::Off => Command::Off,
            Wire::Toggle => Command::Toggle,
            Wire::PlayPause => Command::PlayPause,
            Wire::Stop => Command::Stop,
            Wire::Previous => Command::Previous,
            Wire::Next => Command::Next,
            Wire::FastForward => Command::FastForward,
            Wire::Rewind => Command::Rewind,
            Wire::Seek => Command::Seek {
                position: params.required_integer("media_position", 0..=i64::from(u32::MAX))?,
            },
            Wire::Volume => Command::Volume(params.required_integer("volume", 0..=100)?),
            Wire::VolumeUp => Command::VolumeUp,
            Wire::VolumeDown => Command::VolumeDown,
            Wire::MuteToggle => Command::MuteToggle,
            Wire::Mute => Command::Mute,
            Wire::Unmute => Command::Unmute,
            Wire::Repeat => {
                let name = params.required_text("repeat")?;
                let modes = [RepeatMode::Off, RepeatMode::All, RepeatMode::One];
                let mode = modes.into_iter().find(|mode| mode.name() == name);
                Command::Repeat(mode.ok_or_else(|| invalid("repeat"))?)
            }
            Wire::Shuffle => {
                let missing = || CommandError::BadRequest("missing parameter: shuffle".into());
                Command::Shuffle(params.flag("shuffle")?.ok_or_else(missing)?)
            }
            Wire::ChannelUp => Command::ChannelUp,
            Wire::ChannelDown => Command::ChannelDown,
            Wire::CursorUp => Command::CursorUp,
            Wire::CursorDown => Command::CursorDown,
            Wire::CursorLeft => Command::CursorLeft,
            Wire::CursorRight => Command::CursorRight,
            Wire::CursorEnter => Command::CursorEnter,
            Wire::Digit_0 => Command::Digit(0),
            Wire::Digit_1 => Command::Digit(1),
            Wire::Digit_2 => Command::Digit(2),
            Wire::Digit_3 => Command::Digit(3),
            Wire::Digit_4 => Command::Digit(4),
            Wire::Digit_5 => Command::Digit(5),
            Wire::Digit_6 => Command::Digit(6),
            Wire::Digit_7 => Command::Digit(7),
            Wire::Digit_8 => Command::Digit(8),
            Wire::Digit_9 => Command::Digit(9),
            Wire::FunctionRed => Command::FunctionRed,
            Wire::FunctionGreen => Command::FunctionGreen,
            Wire::FunctionYellow => Command::FunctionYellow,
            Wire::FunctionBlue => Command::FunctionBlue,
            Wire::Home => Command::Home,
            Wire::Menu => Command::Menu,
            Wire::ContextMenu => Command::ContextMenu,
            Wire::Guide => Command::Guide,
            Wire::Info => Command::Info,
            Wire::Back => Command::Back,
            Wire::SelectSource => Command::SelectSource(params.required_text("source")?.to_owned()),
            Wire::SelectSoundMode => {
                Command::SelectSoundMode(params.required_text("mode")?.to_owned())
            }
            Wire::Record => Command::Record,
            Wire::MyRecordings => Command::MyRecordings,
            Wire::Live => Command::Live,
            Wire::Eject => Command::Eject,
            Wire::OpenClose => Command::OpenClose,
            Wire::AudioTrack => Command::AudioTrack,
            Wire::Subtitle => Command::Subtitle,
            Wire::Settings => Command::Settings,
            Wire::PlayMedia => Command::PlayMedia {
                media_id: params.required_text("media_id")?.to_owned(),
                media_type: params.text("media_type")?.map(str::to_owned),
                action: params.text("action")?.map(|action| match action {
                    "PLAY_NOW" => PlayAction::PlayNow,
                    "PLAY_NEXT" => PlayAction::PlayNext,
                    "ADD_TO_QUEUE" => PlayAction::AddToQueue,
                    other => PlayAction::Other(other.to_owned()),
                }),
            },
            Wire::ClearPlaylist => Command::ClearPlaylist,
            Wire::Join => Command::Join {
                members: params
                    .texts("group_members")?
                    .ok_or_else(|| missing("group_members"))?,
            },
            Wire::Unjoin => match params.texts("group_members")? {
                Some(members) => Command::UnjoinMembers { members },
                None => Command::Unjoin,
            },
            Wire::SetGroup => Command::SetGroup {
                members: params
                    .texts("group_members")?
                    .ok_or_else(|| missing("group_members"))?,
            },
            Wire::GroupVolume => Command::GroupVolume(params.required_integer("volume", 0..=100)?),
            Wire::GroupVolumeUp => Command::GroupVolumeUp,
            Wire::GroupVolumeDown => Command::GroupVolumeDown,
            Wire::GroupMuteToggle => Command::GroupMuteToggle,
            Wire::GroupMute => Command::GroupMute,
            Wire::GroupUnmute => Command::GroupUnmute,
            Wire::TransferPlayback => Command::TransferPlayback {
                source: params.text("source")?.map(str::to_owned),
            },
            // The engine answers it for a player with press-and-hold; others do not get it.
            Wire::StopSend => return Err(CommandError::unknown_command(cmd_id)),
        })
    }

    fn held(command: String, release: Option<ReleaseReason>) -> Option<Self::Command> {
        let command = Box::new(Self::parse_command(&command, Map::new()).ok()?);
        Some(match release {
            None => MediaPlayerCommand::Hold { command },
            Some(reason) => MediaPlayerCommand::Release { command, reason },
        })
    }

    fn attributes(update: Self::Update) -> Map<String, Value> {
        let mut attributes = update.attributes;
        if update.replace_media {
            clear_missing_media(&mut attributes);
        }
        attributes
    }
}

/// Clears the media information the attributes do not give, for
/// [`MediaPlayerUpdate::replace_media`].
fn clear_missing_media(attributes: &mut Map<String, Value>) {
    let name = |attribute: Attribute| attribute.as_ref().to_owned();
    for attribute in REPLACED_MEDIA {
        attributes.entry(name(attribute)).or_insert(Value::Null);
    }
    let updated_at = name(Attribute::MediaPositionUpdatedAt);
    let position = name(Attribute::MediaPosition);
    if attributes.get(&position).is_some_and(Value::is_number) {
        // The engine adds the time of a position without one.
        if attributes.get(&updated_at).is_some_and(Value::is_null) {
            attributes.remove(&updated_at);
        }
    } else {
        attributes.insert(position, Value::Null);
        attributes.insert(updated_at, Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::entity::params::tests::map;

    #[test]
    fn definition() {
        let entity = MediaPlayer::entity("mp-1", "Player");
        assert_eq!(
            serde_json::to_value(&entity.def).unwrap(),
            json!({
                "entity_id": "mp-1",
                "entity_type": "media_player",
                "name": { "en": "Player" },
                "features": []
            })
        );
        let entity = MediaPlayer::entity("mp-1", "Player")
            .with_features([
                MediaPlayerFeature::OnOff,
                MediaPlayerFeature::VolumeUpDown,
                MediaPlayerFeature::DPad,
                MediaPlayerFeature::MediaImageUrl,
                MediaPlayerFeature::BrowseMedia,
            ])
            .with_device_class(MediaPlayerDeviceClass::SetTopBox)
            .with_simple_commands(["ZONE2_ON"])
            .with_volume_steps(50)
            .with_stable_ids(StableIds::OnRequest, StableIds::Always);
        let def = serde_json::to_value(&entity.def).unwrap();
        assert_eq!(
            def["features"],
            json!([
                "on_off",
                "volume_up_down",
                "dpad",
                "media_image_url",
                "browse_media"
            ])
        );
        assert_eq!(def["device_class"], "set_top_box");
        assert_eq!(
            def["options"],
            json!({ "simple_commands": ["ZONE2_ON"], "volume_steps": 50, "stable_id_support": 6 })
        );

        for (class, name) in [
            (MediaPlayerDeviceClass::Receiver, "receiver"),
            (MediaPlayerDeviceClass::Speaker, "speaker"),
            (MediaPlayerDeviceClass::StreamingBox, "streaming_box"),
            (MediaPlayerDeviceClass::Tv, "tv"),
        ] {
            let def = MediaPlayer::entity("m", "M").with_device_class(class).def;
            assert_eq!(def.device_class.as_deref(), Some(name));
        }
    }

    #[test]
    fn press_and_hold() {
        use super::super::ReleaseReason;

        let def = MediaPlayer::entity("m", "M")
            .with_features([MediaPlayerFeature::DPad])
            .with_press_and_hold()
            .with_press_and_hold()
            .def;
        assert_eq!(def.features, ["dpad", "press_and_hold"]);

        for held in [
            "cursor_up",
            "volume_down",
            "digit_5",
            "context_menu",
            "ZOOM",
        ] {
            assert!(super::holds(held), "{held}");
        }
        for single in [
            "on",
            "off",
            "toggle",
            "stop_send",
            "volume",
            "seek",
            "select_source",
            "",
        ] {
            assert!(!super::holds(single), "{single}");
        }

        let up = || Box::new(MediaPlayerCommand::CursorUp);
        let hold = MediaPlayer::held("cursor_up".into(), None);
        assert_eq!(hold, Some(MediaPlayerCommand::Hold { command: up() }));
        let release = MediaPlayer::held("cursor_up".into(), Some(ReleaseReason::Released));
        let reason = ReleaseReason::Released;
        assert_eq!(
            release,
            Some(MediaPlayerCommand::Release {
                command: up(),
                reason
            })
        );
        let zoom = Box::new(MediaPlayerCommand::Simple("ZOOM".into()));
        assert_eq!(
            MediaPlayer::held("ZOOM".into(), None),
            Some(MediaPlayerCommand::Hold { command: zoom })
        );
        assert_eq!(
            MediaPlayerCommand::Hold { command: up() }.name(),
            "cursor_up"
        );
        assert_eq!(
            MediaPlayerCommand::Release {
                command: up(),
                reason
            }
            .name(),
            "stop_send"
        );
        // Only a player with the feature gets it, and then from the engine.
        assert!(matches!(
            MediaPlayerCommand::from_name("stop_send", Map::new()),
            Err(CommandError::NotImplemented(_))
        ));
    }

    #[test]
    fn every_feature_has_a_name_of_its_own() {
        let names: std::collections::BTreeSet<_> =
            MediaPlayerFeature::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names.len(), 51);
        assert!(names.contains("search_media_classes") && names.contains("color_buttons"));
    }

    #[test]
    fn replacing_media_clears_what_is_not_given() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        let cleared = json!({
            "media_duration": null, "media_title": null, "media_artist": null,
            "media_album": null, "media_playlist": null, "media_id": null, "media_type": null
        });
        let with = |extra: Value| {
            let mut expected = cleared.as_object().unwrap().clone();
            expected.extend(extra.as_object().unwrap().clone());
            Value::Object(expected)
        };

        // A position without its time: the time is left to the library, in any order.
        let next = MediaPlayerUpdate::from(MediaPlayerState::Playing)
            .title("B")
            .replace_media()
            .position(30);
        let expected =
            with(json!({ "state": "PLAYING", "media_title": "B", "media_position": 30 }));
        assert_eq!(attributes(next), expected);
        let first = MediaPlayerUpdate::from(MediaPlayerState::Playing)
            .replace_media()
            .title("B")
            .position(30);
        assert_eq!(attributes(first), expected);

        // Also after a clear that set the time to null.
        let after_clear = MediaPlayerUpdate::from(MediaPlayerState::Playing)
            .replace_media()
            .clear_media()
            .title("B")
            .position(30);
        let images = json!({
            "media_image_url": null, "media_image_url_small": null,
            "media_image_url_medium": null, "media_image_url_large": null
        });
        let mut expected = expected.as_object().unwrap().clone();
        expected.extend(images.as_object().unwrap().clone());
        assert_eq!(attributes(after_clear), Value::Object(expected));

        // A position with its time keeps both.
        let at = "2026-12-24T10:00:00.000Z";
        let timed = MediaPlayerUpdate::new()
            .replace_media()
            .position(30)
            .position_updated_at(at);
        assert_eq!(
            attributes(timed),
            with(json!({ "media_position": 30, "media_position_updated_at": at }))
        );

        // Without a position, both are cleared, also a time given alone.
        for update in [
            MediaPlayerUpdate::new().replace_media(),
            MediaPlayerUpdate::new()
                .replace_media()
                .position_updated_at(at),
        ] {
            assert_eq!(
                attributes(update),
                with(json!({ "media_position": null, "media_position_updated_at": null }))
            );
        }

        // What is given stays, the images and the rest of the player are not touched.
        let full = MediaPlayerUpdate::new()
            .volume(20)
            .image_url("http://image")
            .duration(300)
            .artist("A")
            .album("C")
            .playlist("P")
            .media_id("id")
            .media_type("MUSIC")
            .replace_media();
        assert_eq!(
            attributes(full),
            json!({
                "volume": 20, "media_image_url": "http://image", "media_duration": 300,
                "media_title": null, "media_artist": "A", "media_album": "C",
                "media_playlist": "P", "media_id": "id", "media_type": "MUSIC",
                "media_position": null, "media_position_updated_at": null
            })
        );

        // Without `replace_media` nothing is added.
        assert_eq!(
            attributes(MediaPlayerUpdate::new().title("B")),
            json!({ "media_title": "B" })
        );
    }

    #[test]
    fn clearing_media() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        assert_eq!(
            attributes(MediaPlayerUpdate::new().clear_position().clear_duration()),
            json!({
                "media_position": null, "media_position_updated_at": null, "media_duration": null
            })
        );
        // Clears what describes the media, keeps the rest, and a later value wins.
        let stopped = MediaPlayerUpdate::new()
            .title("old")
            .volume(20)
            .state(MediaPlayerState::On)
            .clear_media()
            .source("TV");
        assert_eq!(
            attributes(stopped),
            json!({
                "state": "ON", "volume": 20, "source": "TV",
                "media_position": null, "media_position_updated_at": null, "media_duration": null,
                "media_title": null, "media_artist": null, "media_album": null,
                "media_playlist": null, "media_id": null, "media_type": null,
                "media_image_url": null, "media_image_url_small": null,
                "media_image_url_medium": null, "media_image_url_large": null
            })
        );
        // A position set after `clear_media` keeps the time cleared, as before (#239).
        let cleared = MediaPlayerUpdate::new().clear_media().position(30);
        assert_eq!(
            attributes(cleared)["media_position_updated_at"],
            Value::Null
        );
        let withdrawn = MediaPlayerUpdate::new()
            .clear_volume()
            .clear_muted()
            .clear_repeat()
            .clear_shuffle()
            .clear_source()
            .clear_source_list()
            .clear_sound_mode()
            .clear_sound_mode_list();
        assert_eq!(
            attributes(withdrawn),
            json!({
                "volume": null, "muted": null, "repeat": null, "shuffle": null,
                "source": null, "source_list": null, "sound_mode": null, "sound_mode_list": null
            })
        );
    }

    #[test]
    fn updates() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        assert_eq!(attributes(MediaPlayerUpdate::new()), json!({}));
        // A position with its time as a `SystemTime`.
        let measured = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_765_447_200_250);
        assert_eq!(
            attributes(MediaPlayerUpdate::new().position_at(0, measured)),
            json!({ "media_position": 0, "media_position_updated_at": "2025-12-11T10:00:00.250Z" })
        );
        let all = MediaPlayerUpdate::new()
            .state(MediaPlayerState::Playing)
            .volume(130)
            .muted(false)
            .duration(562)
            .position(12)
            .position_updated_at("2026-12-11T10:00:00Z")
            .title("So What")
            .artist("Miles Davis")
            .album("Kind of Blue")
            .media_id("track-1")
            .media_type("music")
            .image_url("http://host/cover.jpg")
            .image_url_small("http://host/s.jpg")
            .image_url_medium("http://host/m.jpg")
            .image_url_large("http://host/l.jpg")
            .play_media_actions([PlayAction::PlayNow, PlayAction::AddToQueue])
            .search_media_classes(["album", "track"])
            .playlist("Jazz")
            .repeat(RepeatMode::All)
            .shuffle(true)
            .source("TV")
            .source_list(["TV", "Bluetooth"])
            .sound_mode("Stereo")
            .sound_mode_list(["Stereo", "Movie"]);
        assert_eq!(
            attributes(all),
            json!({
                "state": "PLAYING", "volume": 100, "muted": false,
                "media_duration": 562, "media_position": 12,
                "media_position_updated_at": "2026-12-11T10:00:00Z",
                "media_title": "So What", "media_artist": "Miles Davis", "media_album": "Kind of Blue",
                "media_id": "track-1", "media_type": "music", "media_image_url": "http://host/cover.jpg",
                "media_image_url_small": "http://host/s.jpg", "media_image_url_medium": "http://host/m.jpg",
                "media_image_url_large": "http://host/l.jpg",
                "play_media_action": ["PLAY_NOW", "ADD_TO_QUEUE"],
                "search_media_classes": ["album", "track"],
                "media_playlist": "Jazz", "repeat": "ALL", "shuffle": true,
                "source": "TV", "source_list": ["TV", "Bluetooth"],
                "sound_mode": "Stereo", "sound_mode_list": ["Stereo", "Movie"]
            })
        );
        for (state, name) in [
            (MediaPlayerState::On, "ON"),
            (MediaPlayerState::Off, "OFF"),
            (MediaPlayerState::Paused, "PAUSED"),
            (MediaPlayerState::Standby, "STANDBY"),
            (MediaPlayerState::Buffering, "BUFFERING"),
            (MediaPlayerState::Unavailable, "UNAVAILABLE"),
            (MediaPlayerState::Unknown, "UNKNOWN"),
        ] {
            assert_eq!(attributes(state.into()), json!({ "state": name }));
        }
        assert_eq!(
            attributes(MediaPlayerUpdate::new().repeat(RepeatMode::Off)),
            json!({ "repeat": "OFF" })
        );
        assert_eq!(
            attributes(MediaPlayerUpdate::new().repeat(RepeatMode::One)),
            json!({ "repeat": "ONE" })
        );
    }

    #[test]
    fn groups() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        let def = MediaPlayer::entity("m", "M")
            .with_features([MediaPlayerFeature::Grouping])
            .def;
        assert_eq!(def.features, vec!["grouping".to_owned()]);

        let update = MediaPlayerUpdate::new()
            .group_members([
                GroupMember::new("living_room").with_name("Living room"),
                GroupMember::new("kitchen"),
            ])
            .group_candidates([GroupMember::new("bedroom").with_name("Bedroom")]);
        assert_eq!(
            attributes(update),
            json!({
                "group_members": [
                    { "entity_id": "living_room", "name": "Living room" },
                    { "entity_id": "kitchen" }
                ],
                "group_candidates": [{ "entity_id": "bedroom", "name": "Bedroom" }]
            })
        );
        // Not grouped, and nothing to group with.
        let none = MediaPlayerUpdate::new()
            .group_members([])
            .group_candidates([]);
        assert_eq!(
            attributes(none),
            json!({ "group_members": [], "group_candidates": [] })
        );
        // A member that cannot be removed.
        let fixed = MediaPlayerUpdate::new().group_members([GroupMember::new("kitchen").fixed()]);
        assert_eq!(
            attributes(fixed),
            json!({ "group_members": [{ "entity_id": "kitchen", "fixed": true }] })
        );
    }

    #[test]
    fn the_volume_of_a_group() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        let def = MediaPlayer::entity("m", "M")
            .with_features([
                MediaPlayerFeature::GroupVolume,
                MediaPlayerFeature::GroupMute,
            ])
            .def;
        assert_eq!(def.features, vec!["group_volume", "group_mute"]);
        let update = MediaPlayerUpdate::new().group_volume(40).group_muted(false);
        assert_eq!(
            attributes(update),
            json!({ "group_volume": 40, "group_muted": false })
        );
        let update = MediaPlayerUpdate::new().group_volume(101);
        assert_eq!(attributes(update), json!({ "group_volume": 100 }));

        assert_eq!(
            parse("group_volume", json!({ "volume": 40 })),
            Ok(MediaPlayerCommand::GroupVolume(40))
        );
        for params in [json!({}), json!({ "volume": 101 })] {
            assert!(matches!(
                parse("group_volume", params),
                Err(CommandError::BadRequest(_))
            ));
        }
    }

    #[test]
    fn the_playback_transfer() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        let def = MediaPlayer::entity("m", "M")
            .with_features([MediaPlayerFeature::TransferPlayback])
            .def;
        assert_eq!(def.features, vec!["transfer_playback"]);
        let update = MediaPlayerUpdate::new()
            .transfer_sources([GroupMember::new("kitchen").with_name("Kitchen")]);
        assert_eq!(
            attributes(update),
            json!({ "transfer_sources": [{ "entity_id": "kitchen", "name": "Kitchen" }] })
        );

        let with_source = MediaPlayerCommand::TransferPlayback {
            source: Some("kitchen".to_owned()),
        };
        assert_eq!(with_source.name(), "transfer_playback");
        assert_eq!(
            parse("transfer_playback", json!({ "source": "kitchen" })),
            Ok(with_source)
        );
        assert_eq!(
            parse("transfer_playback", json!({})),
            Ok(MediaPlayerCommand::TransferPlayback { source: None })
        );
        assert_eq!(
            parse("transfer_playback", json!({ "source": ["kitchen"] })),
            Err(CommandError::BadRequest(
                "invalid parameter: source".to_owned()
            ))
        );
    }

    #[test]
    fn group_lists_as_given_and_names_within_the_limit() {
        let attributes = |update: MediaPlayerUpdate| Value::Object(MediaPlayer::attributes(update));
        let players = |count: usize| (0..count).map(|i| GroupMember::new(format!("p{i}")));

        // The number of players is not limited by the library.
        let update = MediaPlayerUpdate::new()
            .group_members(players(40))
            .group_candidates(players(70));
        let sent = attributes(update);
        let members = sent["group_members"].as_array().unwrap();
        assert_eq!(members.len(), 40);
        assert_eq!(members[0], json!({ "entity_id": "p0" }));
        assert_eq!(members[39], json!({ "entity_id": "p39" }));
        assert_eq!(sent["group_candidates"].as_array().unwrap().len(), 70);

        // A name is cut by characters; an empty name and a player without an id are not sent.
        let update = MediaPlayerUpdate::new().group_members([
            GroupMember::new("a").with_name("ä".repeat(100)),
            GroupMember::new("b").with_name("ä".repeat(64)),
            GroupMember::new("c").with_name(""),
            GroupMember::new("").with_name("No id"),
        ]);
        let sent = attributes(update);
        let members = sent["group_members"].as_array().unwrap();
        assert_eq!(members.len(), 3);
        assert_eq!(members[0]["name"], "ä".repeat(64));
        assert_eq!(members[1]["name"], "ä".repeat(64));
        assert_eq!(members[2], json!({ "entity_id": "c" }));
    }

    fn parse(cmd_id: &str, params: Value) -> Result<MediaPlayerCommand, CommandError> {
        MediaPlayer::parse_command(cmd_id, map(params))
    }

    #[test]
    fn group_commands() {
        assert_eq!(
            parse("join", json!({ "group_members": ["kitchen", "bedroom"] })),
            Ok(MediaPlayerCommand::Join {
                members: vec!["kitchen".into(), "bedroom".into()]
            })
        );
        assert_eq!(parse("unjoin", json!({})), Ok(MediaPlayerCommand::Unjoin));
        assert_eq!(
            parse("unjoin", json!({ "group_members": null })),
            Ok(MediaPlayerCommand::Unjoin)
        );
        assert_eq!(
            parse("unjoin", json!({ "group_members": ["bedroom"] })),
            Ok(MediaPlayerCommand::UnjoinMembers {
                members: vec!["bedroom".into()]
            })
        );
        // The number of players is not checked: the limits are the Remote's.
        let members: Vec<String> = (0..40).map(|i| format!("p{i}")).collect();
        assert_eq!(
            parse("join", json!({ "group_members": members })),
            Ok(MediaPlayerCommand::Join { members })
        );
        assert_eq!(
            parse("set_group", json!({ "group_members": ["kitchen"] })),
            Ok(MediaPlayerCommand::SetGroup {
                members: vec!["kitchen".into()]
            })
        );
        // Play alone.
        assert_eq!(
            parse("set_group", json!({ "group_members": [] })),
            Ok(MediaPlayerCommand::SetGroup { members: vec![] })
        );

        for (cmd_id, params, error) in [
            ("join", json!({}), "missing parameter: group_members"),
            ("set_group", json!({}), "missing parameter: group_members"),
            (
                "join",
                json!({ "group_members": "kitchen" }),
                "invalid parameter: group_members",
            ),
            (
                "join",
                json!({ "group_members": ["kitchen", 1] }),
                "invalid parameter: group_members",
            ),
            (
                "unjoin",
                json!({ "group_members": 1 }),
                "invalid parameter: group_members",
            ),
        ] {
            assert_eq!(
                parse(cmd_id, params),
                Err(CommandError::BadRequest(error.into())),
                "{cmd_id}"
            );
        }
    }

    #[test]
    fn commands_without_parameters() {
        use MediaPlayerCommand as C;
        let commands = [
            ("on", C::On),
            ("off", C::Off),
            ("toggle", C::Toggle),
            ("play_pause", C::PlayPause),
            ("stop", C::Stop),
            ("previous", C::Previous),
            ("next", C::Next),
            ("fast_forward", C::FastForward),
            ("rewind", C::Rewind),
            ("volume_up", C::VolumeUp),
            ("volume_down", C::VolumeDown),
            ("mute_toggle", C::MuteToggle),
            ("mute", C::Mute),
            ("unmute", C::Unmute),
            ("group_volume_up", C::GroupVolumeUp),
            ("group_volume_down", C::GroupVolumeDown),
            ("group_mute_toggle", C::GroupMuteToggle),
            ("group_mute", C::GroupMute),
            ("group_unmute", C::GroupUnmute),
            ("channel_up", C::ChannelUp),
            ("channel_down", C::ChannelDown),
            ("cursor_up", C::CursorUp),
            ("cursor_down", C::CursorDown),
            ("cursor_left", C::CursorLeft),
            ("cursor_right", C::CursorRight),
            ("cursor_enter", C::CursorEnter),
            ("digit_0", C::Digit(0)),
            ("digit_5", C::Digit(5)),
            ("digit_9", C::Digit(9)),
            ("function_red", C::FunctionRed),
            ("function_green", C::FunctionGreen),
            ("function_yellow", C::FunctionYellow),
            ("function_blue", C::FunctionBlue),
            ("home", C::Home),
            ("menu", C::Menu),
            ("context_menu", C::ContextMenu),
            ("guide", C::Guide),
            ("info", C::Info),
            ("back", C::Back),
            ("record", C::Record),
            ("my_recordings", C::MyRecordings),
            ("live", C::Live),
            ("eject", C::Eject),
            ("open_close", C::OpenClose),
            ("audio_track", C::AudioTrack),
            ("subtitle", C::Subtitle),
            ("settings", C::Settings),
            ("clear_playlist", C::ClearPlaylist),
        ];
        for (cmd_id, command) in commands {
            assert_eq!(parse(cmd_id, json!({})), Ok(command), "{cmd_id}");
        }
    }

    #[test]
    fn commands_with_parameters() {
        use MediaPlayerCommand as C;
        assert_eq!(
            parse("seek", json!({ "media_position": 90 })),
            Ok(C::Seek { position: 90 })
        );
        assert_eq!(parse("volume", json!({ "volume": 35 })), Ok(C::Volume(35)));
        assert_eq!(
            parse("repeat", json!({ "repeat": "ONE" })),
            Ok(C::Repeat(RepeatMode::One))
        );
        assert_eq!(
            parse("shuffle", json!({ "shuffle": true })),
            Ok(C::Shuffle(true))
        );
        assert_eq!(
            parse("select_source", json!({ "source": "HDMI 2" })),
            Ok(C::SelectSource("HDMI 2".into()))
        );
        assert_eq!(
            parse("select_sound_mode", json!({ "mode": "Movie" })),
            Ok(C::SelectSoundMode("Movie".into()))
        );
        assert_eq!(
            parse("play_media", json!({ "media_id": "album-7" })),
            Ok(C::PlayMedia {
                media_id: "album-7".into(),
                media_type: None,
                action: None
            })
        );
        for (name, action) in [
            ("PLAY_NOW", PlayAction::PlayNow),
            ("PLAY_NEXT", PlayAction::PlayNext),
            ("ADD_TO_QUEUE", PlayAction::AddToQueue),
            ("RADIO", PlayAction::Other("RADIO".into())),
        ] {
            let params = json!({ "media_id": "album-7", "media_type": "ALBUM", "action": name });
            assert_eq!(
                parse("play_media", params),
                Ok(C::PlayMedia {
                    media_id: "album-7".into(),
                    media_type: Some("ALBUM".into()),
                    action: Some(action)
                })
            );
        }
    }

    #[test]
    fn invalid_parameters_and_simple_commands() {
        for (cmd_id, params, error) in [
            ("seek", json!({}), "missing parameter: media_position"),
            (
                "seek",
                json!({ "media_position": -1 }),
                "invalid parameter: media_position",
            ),
            (
                "volume",
                json!({ "volume": 150 }),
                "invalid parameter: volume",
            ),
            ("volume", json!({}), "missing parameter: volume"),
            (
                "repeat",
                json!({ "repeat": "TWICE" }),
                "invalid parameter: repeat",
            ),
            ("shuffle", json!({}), "missing parameter: shuffle"),
            (
                "shuffle",
                json!({ "shuffle": "yes" }),
                "invalid parameter: shuffle",
            ),
            ("select_source", json!({}), "missing parameter: source"),
            (
                "select_sound_mode",
                json!({ "mode": 3 }),
                "invalid parameter: mode",
            ),
            ("play_media", json!({}), "missing parameter: media_id"),
        ] {
            assert_eq!(
                parse(cmd_id, params),
                Err(CommandError::BadRequest(error.into())),
                "{cmd_id}"
            );
        }
        assert_eq!(
            parse("ZONE2_ON", json!({})),
            Ok(MediaPlayerCommand::Simple("ZONE2_ON".into()))
        );
    }
}
