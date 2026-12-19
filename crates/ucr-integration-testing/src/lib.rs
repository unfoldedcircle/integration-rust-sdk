//! A scripted test client in the Remote's place, for testing integration drivers built with
//! `ucr-integration`.
//!
//! [`TestRemote`] connects to the driver over the
//! [Integration API](https://github.com/unfoldedcircle/core-api/tree/main/integration-api), sends
//! the requests and events a test tells it to, in the order and at the time the test chooses,
//! and returns what the driver sends. So a driver can be tested without a Remote and without a
//! device.
//!
//! It is not the Core Simulator, which runs the Remote's own software. It does not reproduce the
//! Remote's behaviour or timing: it has no UI, no keep-alive or repeat timing of its own, and it
//! waits for an answer only when the test does. A test shows what the driver does with the
//! messages the test sends, not what a Remote sends.
//!
//! Messages are [`serde_json::Value`]s in the form they have on the wire, for example
//! `{"kind": "resp", "req_id": 1, "msg": "driver_version", "code": 200, "msg_data": {…}}`.
//!
//! ```no_run
//! use ucr_integration_testing::TestRemote;
//!
//! # async fn example(addr: std::net::SocketAddr) -> Result<(), ucr_integration_testing::TestRemoteError> {
//! // `addr` is where the driver under test listens.
//! let mut remote = TestRemote::connect(addr).await?;
//!
//! let response = remote.request("get_driver_version", None).await?;
//! assert_eq!(response["code"], 200);
//!
//! remote.send_event("connect", None).await?;
//! let event = remote.expect_event("device_state").await?;
//! assert_eq!(event["msg_data"]["state"], "CONNECTED");
//! # Ok(())
//! # }
//! ```
//!
//! # Timeouts
//!
//! A test of a timeout, such as the time a Remote has to authenticate, skips the wait with
//! Tokio's paused clock. Pause it only around the wait: a paused clock jumps ahead whenever all
//! tasks wait, which would also end the handshake and the waits of the test client. The driver's
//! own timers jump with it, so pausing only the test client's clock would not help either.
//!
//! ```no_run
//! use std::time::Duration;
//!
//! # async fn example(addr: std::net::SocketAddr) -> Result<(), ucr_integration_testing::TestRemoteError> {
//! // The driver wants a token, and the test does not send it.
//! let mut remote = ucr_integration_testing::TestRemote::builder(addr)
//!     .manual_authentication()
//!     .connect()
//!     .await?;
//!
//! // Let the 10 seconds a Remote has to authenticate pass.
//! tokio::time::pause();
//! tokio::time::advance(Duration::from_secs(11)).await;
//! tokio::time::resume();
//!
//! assert_eq!(remote.expect_close().await?, Some(1008));
//! # Ok(())
//! # }
//! ```
//!
//! The test needs the feature `test-util` of `tokio`, and the default runtime of
//! `#[tokio::test]`, which runs on one thread: `tokio::time::pause` panics in a multi-thread
//! runtime.

mod setup;

use std::collections::VecDeque;
use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

pub use self::setup::{SetupPage, SetupResult, SetupSession, SetupStep};

/// The former name of [`TestRemote`].
#[deprecated(note = "renamed to `TestRemote`: it is a test client, not the Core Simulator")]
pub type RemoteSimulator = TestRemote;

/// The former name of [`TestRemoteBuilder`].
#[deprecated(note = "renamed to `TestRemoteBuilder`")]
pub type RemoteSimulatorBuilder = TestRemoteBuilder;

/// The former name of [`TestRemoteError`].
#[deprecated(note = "renamed to `TestRemoteError`")]
pub type SimulatorError = TestRemoteError;

/// Why a call of the test client failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TestRemoteError {
    /// The driver answered the connection request with this HTTP status instead of accepting it.
    Rejected(u16),
    /// The connection could not be established, or a message could not be sent.
    Connection(String),
    /// What the call waited for did not arrive in time. The text says what that was.
    Timeout(String),
    /// The driver closed the connection, with this WebSocket close code if it sent one.
    Closed(Option<u16>),
    /// The driver sent something else than the call expected. The text says what.
    Unexpected(String),
}

impl fmt::Display for TestRemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(status) => write!(f, "connection rejected with HTTP status {status}"),
            Self::Connection(error) => write!(f, "connection failed: {error}"),
            Self::Timeout(what) => write!(f, "timeout waiting for {what}"),
            Self::Closed(Some(code)) => write!(f, "connection closed by the driver, code {code}"),
            Self::Closed(None) => write!(f, "connection closed by the driver"),
            Self::Unexpected(what) => write!(f, "unexpected: {what}"),
        }
    }
}

impl std::error::Error for TestRemoteError {}

/// Configures a [`TestRemote`]. Created by [`TestRemote::builder`].
#[derive(Debug, Clone)]
pub struct TestRemoteBuilder {
    addr: SocketAddr,
    header_token: Option<String>,
    await_authentication: bool,
    answer_requests: bool,
    api_version: String,
    core_version: String,
    os_version: String,
    timeout: Duration,
}

impl TestRemoteBuilder {
    /// Sends this token in the `auth-token` header of the connection request.
    #[must_use]
    pub fn header_token(mut self, token: impl Into<String>) -> Self {
        self.header_token = Some(token.into());
        self
    }

    /// Does not wait for the `authentication` message after connecting.
    ///
    /// Use it to test authentication itself: the first message of the driver, `auth_required` or
    /// `authentication`, is then returned by [`TestRemote::next_message`].
    #[must_use]
    pub fn manual_authentication(mut self) -> Self {
        self.await_authentication = false;
        self
    }

    /// Does not answer the requests of the driver.
    ///
    /// By default the test client answers `get_version`, `get_supported_entity_types` and
    /// `get_localization_cfg` as a Remote 3 would, and the test does not see them. With this
    /// setting they are returned like every other message.
    #[must_use]
    pub fn manual_answers(mut self) -> Self {
        self.answer_requests = false;
        self
    }

    /// Sets the version of the Integration API the test client reports when the driver asks for
    /// its version. The default is `0.20.0`. See
    /// [`connect`](Self::connect) for when the driver learns it.
    ///
    /// A driver behaves differently towards a Remote with an older version, for example in a
    /// setup: use this to test that.
    #[must_use]
    pub fn api_version(mut self, version: impl Into<String>) -> Self {
        self.api_version = version.into();
        self
    }

    /// Sets the version of the core app the test client reports when the driver asks for its
    /// version. The default is `0.88.2`. See
    /// [`connect`](Self::connect) for when the driver learns it.
    #[must_use]
    pub fn core_version(mut self, version: impl Into<String>) -> Self {
        self.core_version = version.into();
        self
    }

    /// Sets the version of the firmware the test client reports when the driver asks for its
    /// version. The default is `2.15.0`. See
    /// [`connect`](Self::connect) for when the driver learns it.
    #[must_use]
    pub fn os_version(mut self, version: impl Into<String>) -> Self {
        self.os_version = version.into();
        self
    }

    /// Sets how long a call waits for a message of the driver. The default is 2 seconds.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Connects to the driver.
    ///
    /// The driver asks the Remote for its version and more after the authentication; the
    /// test client answers these requests while a later call waits, not here. A test whose
    /// driver depends on what the Remote reports, such as the versions, sends two requests
    /// first, for example `get_driver_version` twice: the test client answers the driver while it
    /// waits for the first response, and the driver reads these answers before the second
    /// request. Until then, the driver treats the Remote as one that reported nothing.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Rejected`] if the driver refuses the connection, for example with
    /// status 401 for a wrong token. Unless [`manual_authentication`](Self::manual_authentication)
    /// is set, also every error of waiting for the `authentication` message.
    pub async fn connect(self) -> Result<TestRemote, TestRemoteError> {
        let connection = |error: &dyn fmt::Display| TestRemoteError::Connection(error.to_string());

        let mut request = format!("ws://{}/ws", self.addr)
            .into_client_request()
            .map_err(|e| connection(&e))?;
        if let Some(token) = &self.header_token {
            let token = HeaderValue::from_str(token).map_err(|e| connection(&e))?;
            request.headers_mut().insert("auth-token", token);
        }
        let (ws, _) = match connect_async(request).await {
            Ok(connected) => connected,
            Err(tungstenite::Error::Http(response)) => {
                return Err(TestRemoteError::Rejected(response.status().as_u16()));
            }
            Err(error) => return Err(connection(&error)),
        };

        let mut remote = TestRemote {
            ws,
            last_id: 0,
            timeout: self.timeout,
            answer_requests: self.answer_requests,
            versions: Versions {
                api: self.api_version,
                core: self.core_version,
                os: self.os_version,
            },
            inbox: VecDeque::new(),
        };
        if self.await_authentication {
            let message = remote.next_message().await?;
            if message["msg"] != "authentication" || message["code"] != 200 {
                return Err(TestRemoteError::Unexpected(format!(
                    "first message is not a successful authentication: {message}"
                )));
            }
        }
        Ok(remote)
    }
}

/// A scripted test client in the Remote's place, connected to a driver.
#[derive(Debug)]
pub struct TestRemote {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    last_id: u32,
    timeout: Duration,
    answer_requests: bool,
    versions: Versions,
    /// Messages that were received while a call waited for another one.
    inbox: VecDeque<Value>,
}

impl TestRemote {
    /// Connects to the driver at `addr` and waits for its `authentication` message, as a Remote
    /// does with a driver that needs no token.
    ///
    /// # Errors
    ///
    /// See [`TestRemoteBuilder::connect`].
    pub async fn connect(addr: SocketAddr) -> Result<Self, TestRemoteError> {
        Self::builder(addr).connect().await
    }

    /// Starts to configure a test client for the driver at `addr`.
    pub fn builder(addr: SocketAddr) -> TestRemoteBuilder {
        TestRemoteBuilder {
            addr,
            header_token: None,
            await_authentication: true,
            answer_requests: true,
            api_version: "0.20.0".to_owned(),
            core_version: "0.88.2".to_owned(),
            os_version: "2.15.0".to_owned(),
            timeout: Duration::from_secs(2),
        }
    }

    /// Sends a request and returns the response of the driver to it.
    ///
    /// Other messages that arrive before the response are kept for the following calls.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if no response arrives in time, [`TestRemoteError::Closed`] if
    /// the driver closes the connection instead.
    pub async fn request(
        &mut self,
        msg: &str,
        msg_data: Option<Value>,
    ) -> Result<Value, TestRemoteError> {
        let id = self.send_request(msg, msg_data).await?;
        self.expect_response(id).await
    }

    /// Returns the response to the request with the given id, as
    /// [`send_request`](Self::send_request) returned it.
    ///
    /// Other messages that arrive before it are kept for the following calls.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if the response does not arrive in time,
    /// [`TestRemoteError::Closed`] if the driver closes the connection instead.
    pub async fn expect_response(&mut self, id: u32) -> Result<Value, TestRemoteError> {
        self.expect(&format!("the response to request {id}"), |message| {
            message["kind"] == "resp" && message["req_id"] == id
        })
        .await
    }

    /// Sends a request without waiting for the response, and returns its id.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the request cannot be sent.
    pub async fn send_request(
        &mut self,
        msg: &str,
        msg_data: Option<Value>,
    ) -> Result<u32, TestRemoteError> {
        self.last_id += 1;
        let mut request = json!({ "kind": "req", "id": self.last_id, "msg": msg });
        if let Some(msg_data) = msg_data {
            request["msg_data"] = msg_data;
        }
        self.send_text(&request.to_string()).await?;
        Ok(self.last_id)
    }

    /// Sends an event.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the event cannot be sent.
    pub async fn send_event(
        &mut self,
        msg: &str,
        msg_data: Option<Value>,
    ) -> Result<(), TestRemoteError> {
        let mut event = json!({ "kind": "event", "msg": msg });
        if let Some(msg_data) = msg_data {
            event["msg_data"] = msg_data;
        }
        self.send_text(&event.to_string()).await
    }

    /// Sends a text message as it is, for example a malformed one.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the text cannot be sent.
    pub async fn send_text(&mut self, text: &str) -> Result<(), TestRemoteError> {
        self.ws
            .send(Message::text(text))
            .await
            .map_err(|error| TestRemoteError::Connection(error.to_string()))
    }

    /// Sends a binary message as it is.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the message cannot be sent.
    pub async fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), TestRemoteError> {
        self.ws
            .send(Message::binary(bytes))
            .await
            .map_err(|error| TestRemoteError::Connection(error.to_string()))
    }

    /// Announces the audio of a voice session, as a Remote does before it sends audio:
    /// uncompressed PCM with the given number of channels, sample rate and sample format. The
    /// sample format is the name of the Integration API, for example `I16`.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Unexpected`] if there is no sample format with that name,
    /// [`TestRemoteError::Connection`] if the message cannot be sent.
    pub async fn voice_begin(
        &mut self,
        session_id: u32,
        channels: u32,
        sample_rate: u32,
        sample_format: &str,
    ) -> Result<(), TestRemoteError> {
        let formats = ["", "I8", "I16", "I32", "U8", "U16", "U32", "F32"];
        let Some(format) = formats.iter().position(|name| *name == sample_format) else {
            let unknown = format!("no sample format is named {sample_format}");
            return Err(TestRemoteError::Unexpected(unknown));
        };
        let mut configuration = Vec::new();
        proto::varint_field(&mut configuration, 1, u64::from(channels));
        proto::varint_field(&mut configuration, 2, u64::from(sample_rate));
        proto::varint_field(&mut configuration, 3, format as u64);
        // The audio format: PCM.
        proto::varint_field(&mut configuration, 4, 1);

        let mut begin = Vec::new();
        proto::varint_field(&mut begin, 1, u64::from(session_id));
        proto::bytes_field(&mut begin, 2, &configuration);
        self.send_voice(1, &begin).await
    }

    /// Sends audio samples of a voice session.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the message cannot be sent.
    pub async fn voice_data(
        &mut self,
        session_id: u32,
        samples: &[u8],
    ) -> Result<(), TestRemoteError> {
        let mut data = Vec::new();
        proto::varint_field(&mut data, 1, u64::from(session_id));
        proto::bytes_field(&mut data, 2, samples);
        self.send_voice(2, &data).await
    }

    /// Ends the audio of a voice session, as a Remote does when the user releases the voice
    /// button.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Connection`] if the message cannot be sent.
    pub async fn voice_end(&mut self, session_id: u32) -> Result<(), TestRemoteError> {
        let mut end = Vec::new();
        proto::varint_field(&mut end, 1, u64::from(session_id));
        self.send_voice(3, &end).await
    }

    /// Sends a voice message: the field of the `IntegrationMessage` with the given number.
    async fn send_voice(&mut self, field: u32, message: &[u8]) -> Result<(), TestRemoteError> {
        let mut frame = Vec::new();
        proto::bytes_field(&mut frame, field, message);
        self.send_binary(frame).await
    }

    /// Returns the next message of the driver.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if none arrives in time, [`TestRemoteError::Closed`] if the
    /// driver closes the connection instead.
    pub async fn next_message(&mut self) -> Result<Value, TestRemoteError> {
        self.expect("a message", |_| true).await
    }

    /// Returns the next event with the given message name.
    ///
    /// Other messages that arrive before it are kept for the following calls.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if no such event arrives in time, [`TestRemoteError::Closed`]
    /// if the driver closes the connection instead.
    pub async fn expect_event(&mut self, msg: &str) -> Result<Value, TestRemoteError> {
        self.expect(&format!("the event `{msg}`"), |message| {
            message["kind"] == "event" && message["msg"] == msg
        })
        .await
    }

    /// Checks that the driver sends nothing for the given time. Pings are answered meanwhile.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Unexpected`] with the message if one arrives or was kept by an earlier
    /// call, [`TestRemoteError::Closed`] if the driver closes the connection.
    pub async fn expect_silence(&mut self, duration: Duration) -> Result<(), TestRemoteError> {
        let message = match self.inbox.pop_front() {
            Some(message) => message,
            None => match self.receive(Instant::now() + duration, "").await {
                Err(TestRemoteError::Timeout(_)) => return Ok(()),
                Err(error) => return Err(error),
                Ok(message) => message,
            },
        };
        Err(TestRemoteError::Unexpected(message.to_string()))
    }

    /// Waits until the driver closes the connection and returns the WebSocket close code, if
    /// the driver sent one. Messages that arrive before are dropped.
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if the driver does not close the connection in time.
    pub async fn expect_close(&mut self) -> Result<Option<u16>, TestRemoteError> {
        let deadline = Instant::now() + self.timeout;
        loop {
            match self
                .receive(deadline, "the driver to close the connection")
                .await
            {
                Ok(_) => {}
                Err(TestRemoteError::Closed(code)) => return Ok(code),
                Err(error) => return Err(error),
            }
        }
    }

    /// Closes the connection.
    pub async fn close(mut self) {
        // An error means the connection is closed already.
        let _ = self.ws.close(None).await;
    }

    /// Returns the first message that matches, from the kept ones or from the connection.
    /// `what` names the message in the error of a timeout.
    ///
    /// Other messages that arrive before it are kept for the following calls.
    ///
    /// ```no_run
    /// # async fn example(remote: &mut ucr_integration_testing::TestRemote) {
    /// let response = remote
    ///     .expect("a response", |message| message["kind"] == "resp")
    ///     .await
    ///     .unwrap();
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`TestRemoteError::Timeout`] if no such message arrives in time,
    /// [`TestRemoteError::Closed`] if the driver closes the connection instead.
    pub async fn expect(
        &mut self,
        what: &str,
        matches: impl Fn(&Value) -> bool,
    ) -> Result<Value, TestRemoteError> {
        if let Some(index) = self.inbox.iter().position(&matches) {
            return Ok(self.inbox.remove(index).expect("the index was just found"));
        }
        let deadline = Instant::now() + self.timeout;
        loop {
            let message = self.receive(deadline, what).await?;
            if matches(&message) {
                return Ok(message);
            }
            self.inbox.push_back(message);
        }
    }

    /// Reads the next message for the test from the connection. Requests of the driver are
    /// answered on the way, if configured.
    async fn receive(&mut self, deadline: Instant, what: &str) -> Result<Value, TestRemoteError> {
        loop {
            let frame = match timeout_at(deadline, self.ws.next()).await {
                Err(_) => return Err(TestRemoteError::Timeout(what.to_owned())),
                Ok(None | Some(Err(_))) => return Err(TestRemoteError::Closed(None)),
                Ok(Some(Ok(frame))) => frame,
            };
            let text = match frame {
                Message::Text(text) => text,
                Message::Close(frame) => {
                    // Sends the answer to the close frame. An error means the driver is gone.
                    let _ = self.ws.flush().await;
                    return Err(TestRemoteError::Closed(frame.map(|f| f.code.into())));
                }
                // Pings are answered by the WebSocket layer.
                _ => continue,
            };
            let message: Value = serde_json::from_str(&text).map_err(|_| {
                TestRemoteError::Unexpected(format!(
                    "the driver sent text that is not JSON: {text}"
                ))
            })?;
            if self.answer_requests
                && message["kind"] == "req"
                && let Some(answer) = answer(&message, &self.versions)
            {
                // An error means the driver is closing; what it sent before is still read.
                let _ = self.send_text(&answer.to_string()).await;
                continue;
            }
            return Ok(message);
        }
    }
}

/// The versions the test client reports.
#[derive(Debug)]
struct Versions {
    api: String,
    core: String,
    os: String,
}

/// The answer of a Remote 3 to a request of the driver, for the requests the test client knows.
fn answer(request: &Value, versions: &Versions) -> Option<Value> {
    let (msg, msg_data) = match request["msg"].as_str()? {
        "get_version" => (
            "version",
            json!({
                "model": "UCR3",
                "device_name": "Test Remote",
                "hostname": "test-remote",
                "address": "02:00:00:00:00:01",
                "api": versions.api,
                "core": versions.core,
                "ui": "2.9.0",
                "os": versions.os
            }),
        ),
        "get_supported_entity_types" => (
            "supported_entity_types",
            json!([
                "button",
                "switch",
                "climate",
                "cover",
                "light",
                "media_player",
                "remote",
                "sensor",
                "ir_emitter",
                "select",
                "number",
                "voice_assistant",
                "webview"
            ]),
        ),
        "get_localization_cfg" => (
            "localization_cfg",
            json!({
                "language_code": "en_US",
                "country_code": "US",
                "time_zone": "Europe/Zurich",
                "time_format_24h": true,
                "measurement_unit": "METRIC"
            }),
        ),
        _ => return None,
    };
    Some(json!({
        "kind": "resp",
        "req_id": request["id"],
        "msg": msg,
        "code": 200,
        "msg_data": msg_data
    }))
}

/// The protocol buffer encoding of the voice messages
/// (`integration-api/ucr_integration_voice.proto`), written out by hand: the test client does not
/// share an encoder with the library it tests.
mod proto {
    /// A number in the variable-length encoding: 7 bits per byte, the lowest first, and the
    /// top bit set on every byte but the last.
    fn varint(out: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            out.push((value & 0x7f) as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    /// A field with a number as value (wire type 0).
    pub(super) fn varint_field(out: &mut Vec<u8>, field: u32, value: u64) {
        varint(out, u64::from(field) << 3);
        varint(out, value);
    }

    /// A field with bytes or a nested message as value (wire type 2).
    pub(super) fn bytes_field(out: &mut Vec<u8>, field: u32, value: &[u8]) {
        varint(out, u64::from(field) << 3 | 2);
        varint(out, value.len() as u64);
        out.extend_from_slice(value);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn encoding() {
            let mut out = Vec::new();
            varint_field(&mut out, 1, 8);
            varint_field(&mut out, 2, 8000);
            bytes_field(&mut out, 2, &[1, 2, 3]);
            assert_eq!(out, [0x08, 0x08, 0x10, 0xc0, 0x3e, 0x12, 0x03, 1, 2, 3]);

            let mut out = Vec::new();
            varint_field(&mut out, 1, u64::from(u32::MAX));
            assert_eq!(out, [0x08, 0xff, 0xff, 0xff, 0xff, 0x0f]);
        }
    }
}
