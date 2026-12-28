//! Capability `entity-kinds`: press-and-hold of a remote entity and of a media player.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::Driver;
use serde_json::{Value, json};
use ucr_integration::IntegrationBuilder;
use ucr_integration::entity::{
    CommandError, CommandHandler, EntityHandle, MediaPlayer, MediaPlayerCommand,
    MediaPlayerFeature, Remote, RemoteCommand,
};
use ucr_integration_testing::TestRemote;

/// A remote entity and a media player that record their commands.
#[derive(Clone, Default)]
struct Tv {
    log: Arc<Mutex<Vec<String>>>,
}

impl Tv {
    /// Waits until the handler got `count` commands, and returns them.
    async fn commands(&self, count: usize) -> Vec<String> {
        let wait = async {
            loop {
                let log = self.log.lock().unwrap().clone();
                if log.len() >= count {
                    return log;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("the commands arrive")
    }
}

impl CommandHandler<Remote> for Tv {
    async fn command(
        &self,
        _: &EntityHandle<Remote>,
        command: RemoteCommand,
    ) -> Result<(), CommandError> {
        let line = match command {
            RemoteCommand::Hold { command, .. } => format!("hold {command}"),
            RemoteCommand::Release {
                command, reason, ..
            } => format!("release {command} {reason:?}"),
            RemoteCommand::Stop { command, .. } => format!("stop {command:?}"),
            RemoteCommand::Send { command, .. } => format!("send {command}"),
            other => format!("{other:?}"),
        };
        self.log.lock().unwrap().push(line);
        Ok(())
    }
}

impl CommandHandler<MediaPlayer> for Tv {
    async fn command(
        &self,
        _: &EntityHandle<MediaPlayer>,
        command: MediaPlayerCommand,
    ) -> Result<(), CommandError> {
        let line = match command {
            MediaPlayerCommand::Hold { command, .. } => format!("hold {command:?}"),
            MediaPlayerCommand::Release {
                command, reason, ..
            } => format!("release {command:?} {reason:?}"),
            other => format!("{other:?}"),
        };
        self.log.lock().unwrap().push(line);
        Ok(())
    }
}

async fn start() -> (Driver, Tv, TestRemote) {
    start_with(|builder| builder).await
}

/// Starts the driver with further settings.
async fn start_with(
    configure: impl FnOnce(IntegrationBuilder) -> IntegrationBuilder,
) -> (Driver, Tv, TestRemote) {
    let driver = Driver::start_with(configure).await;
    let tv = Tv::default();
    let entity = Remote::entity("remote.tv", "TV")
        .with_simple_commands(["VOLUME_UP", "MUTE"])
        .with_press_and_hold();
    driver.handle.add_entity(entity, tv.clone()).await.unwrap();
    let player = MediaPlayer::entity("media_player.tv", "TV")
        .with_features([MediaPlayerFeature::DPad, MediaPlayerFeature::Volume])
        .with_simple_commands(["ZOOM"])
        .with_press_and_hold();
    driver.handle.add_entity(player, tv.clone()).await.unwrap();
    let remote = TestRemote::connect(driver.addr).await.unwrap();
    (driver, tv, remote)
}

fn send(key: &str, press: bool) -> Option<Value> {
    let mut params = json!({ "command": key, "repeat": 4 });
    if press {
        params["press"] = json!(true);
    }
    Some(
        json!({ "entity_type": "remote", "entity_id": "remote.tv", "cmd_id": "send_cmd", "params": params }),
    )
}

fn stop_send(key: Option<&str>) -> Option<Value> {
    let mut data =
        json!({ "entity_type": "remote", "entity_id": "remote.tv", "cmd_id": "stop_send" });
    if let Some(key) = key {
        data["params"] = json!({ "command": key });
    }
    Some(data)
}

/// A command for the media player.
fn player(cmd_id: &str, params: Value) -> Option<Value> {
    Some(json!({
        "entity_type": "media_player", "entity_id": "media_player.tv", "cmd_id": cmd_id,
        "params": params
    }))
}

async fn ok(remote: &mut TestRemote, data: Option<Value>) {
    let response = remote.request("entity_command", data).await.unwrap();
    assert_eq!(response["code"], 200, "{response}");
}

#[tokio::test]
async fn the_entities_have_the_feature_press_and_hold() {
    let (_driver, _tv, mut remote) = start().await;
    let response = remote
        .request("get_available_entities", None)
        .await
        .unwrap();
    let features = |id: &str| {
        let entities = response["msg_data"]["available_entities"].as_array();
        let entity = entities.unwrap().iter().find(|e| e["entity_id"] == id);
        entity.unwrap()["features"].clone()
    };
    assert_eq!(features("remote.tv"), json!(["send_cmd", "press_and_hold"]));
    assert_eq!(
        features("media_player.tv"),
        json!(["dpad", "volume", "press_and_hold"])
    );
}

#[tokio::test]
async fn a_held_button_is_a_hold_and_a_release() {
    let (_driver, tv, mut remote) = start().await;
    // The auto-repeats with `press`, then the release. No tap before them.
    for _ in 0..4 {
        ok(&mut remote, send("VOLUME_UP", true)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ok(&mut remote, stop_send(Some("VOLUME_UP"))).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold VOLUME_UP", "release VOLUME_UP Released"]
    );
    // Nothing held: a stop for the driver.
    ok(&mut remote, stop_send(Some("VOLUME_UP"))).await;
    assert_eq!(tv.commands(3).await[2], "stop Some(\"VOLUME_UP\")");
    // A release without the command, as older Remotes send it.
    ok(&mut remote, send("MUTE", true)).await;
    ok(&mut remote, stop_send(None)).await;
    assert_eq!(
        tv.commands(5).await[3..],
        ["hold MUTE", "release MUTE Released"]
    );
}

#[tokio::test]
async fn a_held_button_of_a_media_player_is_a_hold_and_a_release() {
    let (_driver, tv, mut remote) = start().await;
    let press = || json!({ "press": true });
    for _ in 0..3 {
        ok(&mut remote, player("cursor_down", press())).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let held = json!({ "command": "cursor_down" });
    ok(&mut remote, player("stop_send", held.clone())).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold CursorDown", "release CursorDown Released"]
    );
    // Nothing held: answered by the library.
    ok(&mut remote, player("stop_send", held)).await;
    // A simple command, and one that is not held.
    ok(&mut remote, player("ZOOM", press())).await;
    ok(
        &mut remote,
        player("volume", json!({ "press": true, "volume": 20 })),
    )
    .await;
    assert_eq!(
        tv.commands(5).await[2..],
        [
            "hold Simple(\"ZOOM\")",
            "release Simple(\"ZOOM\") Replaced",
            "Volume(20)"
        ]
    );
    // A lost release.
    ok(&mut remote, player("volume_up", press())).await;
    assert_eq!(
        tv.commands(7).await[5..],
        ["hold VolumeUp", "release VolumeUp KeepAliveTimeout"]
    );
}

#[tokio::test]
async fn a_lost_release_ends_the_hold_after_the_keep_alive_limit() {
    let (_driver, tv, mut remote) = start().await;
    let sent = Instant::now();
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold VOLUME_UP", "release VOLUME_UP KeepAliveTimeout"]
    );
    // The default hold timeout.
    assert!(sent.elapsed() >= Duration::from_millis(500));
}

#[tokio::test]
async fn the_hold_timeout_can_be_set() {
    let timeout = Duration::from_secs(1);
    let (_driver, tv, mut remote) = start_with(|builder| builder.hold_timeout(timeout)).await;
    let sent = Instant::now();
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold VOLUME_UP", "release VOLUME_UP KeepAliveTimeout"]
    );
    assert!(sent.elapsed() >= timeout);
}

#[tokio::test]
async fn requests_within_the_hold_timeout_keep_one_hold() {
    let timeout = Duration::from_millis(1500);
    let (_driver, tv, mut remote) = start_with(|builder| builder.hold_timeout(timeout)).await;
    // Requests at different intervals below the timeout, some longer than the default.
    for pause in [100, 500, 1000, 700] {
        ok(&mut remote, send("VOLUME_UP", true)).await;
        tokio::time::sleep(Duration::from_millis(pause)).await;
    }
    ok(&mut remote, stop_send(Some("VOLUME_UP"))).await;
    assert_eq!(
        tv.commands(2).await,
        ["hold VOLUME_UP", "release VOLUME_UP Released"]
    );
}

#[tokio::test]
async fn a_hold_ends_when_the_remote_disconnects() {
    let (_driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(tv.commands(1).await, ["hold VOLUME_UP"]);
    drop(remote);
    assert_eq!(tv.commands(2).await[1], "release VOLUME_UP RemoteGone");
}

#[tokio::test]
async fn another_command_releases_the_hold_first() {
    let (_driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    ok(&mut remote, send("MUTE", false)).await;
    assert_eq!(
        tv.commands(3).await,
        ["hold VOLUME_UP", "release VOLUME_UP Replaced", "send MUTE"]
    );
}

#[tokio::test]
async fn a_hold_is_released_when_the_driver_stops() {
    let (driver, tv, mut remote) = start().await;
    ok(&mut remote, send("VOLUME_UP", true)).await;
    assert_eq!(tv.commands(1).await, ["hold VOLUME_UP"]);
    // Keep the hold alive, so that only the stop ends it.
    let keep_alive = tokio::spawn(async move {
        loop {
            if remote
                .request("entity_command", send("VOLUME_UP", true))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    driver.shutdown().await.unwrap();
    assert_eq!(tv.commands(2).await[1], "release VOLUME_UP Shutdown");
    keep_alive.abort();
}
