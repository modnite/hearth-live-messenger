//! The single `/ws` channel (docs/API.md section 5), one socket per device. Port of HearthRealtime.cs and
//! RealtimeEvent.cs.
//!
//! Three server behaviours drive the design:
//!  * the server sends protocol pings every 25 s. We also send `{"t":"ping"}` every 25 s; servers from 1.2.4
//!    answer `{"t":"pong"}`, and only once a pong has been seen does 75 s of silence count as a dead channel
//!    (with an older server a failed ping send ends the socket instead);
//!  * nothing is queued while disconnected: callers must backfill on [`RealtimeEvent::Reopened`]
//!    ([`crate::session::Session`] does);
//!  * close 4001 / "no longer the main" means this node was demoted: do not hammer it, report
//!    [`RealtimeEvent::Demoted`] and stop.
//!
//! Frames arrive as [`RealtimeFrame`] (the loose JSON object with typed accessors, like the C# class) and are
//! broadcast as the typed [`RealtimeEvent`] enum, together with connection notices.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use tokio::net::TcpStream;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{Error, Result};
use crate::models::{CallState, HearthUser, Message, Room};

/// The kind of a server frame, from its `t` field. Unknown types are never an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Unknown,
    Ready,
    Presence,
    Subscribed,
    Message,
    MessageUpdated,
    MessageDeleted,
    Pins,
    PinHistory,
    Read,
    Typing,
    Sending,
    Nudge,
    NudgeSurprise,
    RoomUpdated,
    RoomRemoved,
    RoomEvent,
    ContactsChanged,
    CallActive,
    CallRing,
    CallRingStop,
    CallAccepted,
    CallDeclined,
    CallEnd,
    CallKeyWant,
    StickersChanged,
}

impl FrameKind {
    pub fn from_type(t: &str) -> FrameKind {
        match t {
            "ready" => FrameKind::Ready,
            "presence" => FrameKind::Presence,
            "subscribed" => FrameKind::Subscribed,
            "message" => FrameKind::Message,
            "message.updated" => FrameKind::MessageUpdated,
            "message.deleted" => FrameKind::MessageDeleted,
            "pins" => FrameKind::Pins,
            "pinHistory" => FrameKind::PinHistory,
            "read" => FrameKind::Read,
            "typing" => FrameKind::Typing,
            "sending" => FrameKind::Sending,
            "nudge" => FrameKind::Nudge,
            "nudge.surprise" => FrameKind::NudgeSurprise,
            "room.updated" => FrameKind::RoomUpdated,
            "room.removed" => FrameKind::RoomRemoved,
            "room.event" => FrameKind::RoomEvent,
            "contacts.changed" => FrameKind::ContactsChanged,
            "call.active" => FrameKind::CallActive,
            "call.ring" => FrameKind::CallRing,
            "call.ring.stop" => FrameKind::CallRingStop,
            "call.accepted" => FrameKind::CallAccepted,
            "call.declined" => FrameKind::CallDeclined,
            "call.end" => FrameKind::CallEnd,
            "call.key.want" => FrameKind::CallKeyWant,
            "stickers.changed" => FrameKind::StickersChanged,
            _ => FrameKind::Unknown,
        }
    }
}

/// One server → client frame: the raw object plus typed accessors. A field of an unexpected type reads as
/// `None` instead of failing: newer servers may widen a field within apiVersion 1.
#[derive(Debug, Clone, PartialEq)]
pub struct RealtimeFrame {
    /// The `t` field ("" when missing or not a string).
    pub t: String,
    pub raw: Map<String, Value>,
}

impl RealtimeFrame {
    /// `None` for blank input or a document that is not a JSON object.
    pub fn parse(json: &str) -> Option<RealtimeFrame> {
        if json.trim().is_empty() {
            return None;
        }
        match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(raw)) => {
                let t = raw.get("t").and_then(Value::as_str).unwrap_or("").to_string();
                Some(RealtimeFrame { t, raw })
            }
            _ => None,
        }
    }

    pub fn kind(&self) -> FrameKind {
        FrameKind::from_type(&self.t)
    }

    /// A field as a model, or `None` when absent, null or of another shape.
    pub fn value<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        match self.raw.get(name) {
            None | Some(Value::Null) => None,
            Some(v) => serde_json::from_value(v.clone()).ok(),
        }
    }

    pub fn str(&self, name: &str) -> Option<String> {
        self.raw.get(name).and_then(Value::as_str).map(str::to_string)
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        self.raw.get(name).and_then(Value::as_bool)
    }

    pub fn long(&self, name: &str) -> Option<i64> {
        match self.raw.get(name)? {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            _ => None,
        }
    }

    pub fn room_id(&self) -> Option<String> {
        self.str("roomId")
    }
    pub fn user_id(&self) -> Option<String> {
        self.str("userId")
    }
    pub fn id(&self) -> Option<String> {
        self.str("id")
    }
    pub fn text(&self) -> Option<String> {
        self.str("text")
    }
    pub fn typing(&self) -> Option<bool> {
        self.bool("typing")
    }
    pub fn at(&self) -> Option<i64> {
        self.long("at")
    }
    pub fn message(&self) -> Option<Message> {
        self.value("message")
    }
    pub fn room(&self) -> Option<Room> {
        self.value("room")
    }
    pub fn user(&self) -> Option<HearthUser> {
        self.value("user")
    }
    pub fn pinned(&self) -> Option<Vec<Message>> {
        self.value("pinned")
    }
    pub fn online(&self) -> Option<Vec<HearthUser>> {
        self.value("online")
    }
    pub fn calls(&self) -> Option<Vec<CallState>> {
        self.value("calls")
    }
    pub fn me(&self) -> Option<HearthUser> {
        self.value("me")
    }
    /// call.ring sender details.
    pub fn from_user_id(&self) -> Option<String> {
        self.str("fromUserId")
    }
    pub fn from_name(&self) -> Option<String> {
        self.str("fromName")
    }
    pub fn started_by(&self) -> Option<String> {
        self.str("startedBy")
    }
    pub fn started_by_name(&self) -> Option<String> {
        self.str("startedByName")
    }
    pub fn ringing(&self) -> Option<bool> {
        self.bool("ringing")
    }
    pub fn participants(&self) -> Option<Vec<String>> {
        self.value("participants")
    }
    /// `call.active` carries its payload flat, not under "call".
    pub fn as_call_state(&self) -> Option<CallState> {
        serde_json::from_value(Value::Object(self.raw.clone())).ok()
    }
}

impl std::fmt::Display for RealtimeFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.room_id() {
            Some(r) => write!(f, "{} room={r}", self.t),
            None => f.write_str(&self.t),
        }
    }
}

/// The state of the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    #[default]
    Idle,
    Connecting,
    Open,
    Reconnecting,
    Closed,
}

impl ConnectionState {
    fn to_u8(self) -> u8 {
        self as u8
    }
    fn from_u8(v: u8) -> Self {
        match v {
            1 => ConnectionState::Connecting,
            2 => ConnectionState::Open,
            3 => ConnectionState::Reconnecting,
            4 => ConnectionState::Closed,
            _ => ConnectionState::Idle,
        }
    }
}

/// Everything the channel reports, in order, on one broadcast channel: connection notices and server frames.
#[derive(Debug, Clone, PartialEq)]
pub enum RealtimeEvent {
    /// The connection state changed.
    StateChanged(ConnectionState),
    /// Every successful connect, including reconnects.
    Opened,
    /// A reconnect after a drop; `attempts` failed attempts came before it. Nothing was queued meanwhile:
    /// re-fetch what was missed ([`crate::session::Session`] does this itself and then sends `Resynced`).
    Reopened { attempts: u32 },
    /// The node demoted us (close 4001). Reconnecting to the same host will not help; the channel has stopped.
    Demoted { reason: String },
    /// The server refused the session (401). The channel has stopped; signing in again is the way back.
    SignedOut,
    /// A connection attempt or an open channel failed (the channel retries on its own unless stopped).
    Faulted { error: String },

    Ready { me: Option<HearthUser>, online: Vec<HearthUser>, calls: Vec<CallState> },
    Presence { user: Option<HearthUser> },
    Subscribed { room_id: Option<String> },
    Message(Option<Message>),
    MessageUpdated(Option<Message>),
    MessageDeleted { room_id: Option<String>, id: Option<String> },
    Pins { room_id: Option<String>, pinned: Vec<Message> },
    /// My pinned history changed (on this or another device of mine): a chat's closed pins, or every chat emptied (`room_id` None).
    PinHistory { room_id: Option<String>, closed: Vec<String> },
    Read { room_id: Option<String>, user_id: Option<String>, at: Option<i64> },
    /// `typing` is `None` when the frame left the flag out (it must not read as true).
    Typing { room_id: Option<String>, user_id: Option<String>, typing: Option<bool> },
    /// Someone is sending (or recording) something; `what` is `None` when it is over.
    Sending { room_id: Option<String>, user_id: Option<String>, what: Option<String> },
    /// `count`: how many nudges the frame stands for (a fast sender's come together).
    Nudge { room_id: Option<String>, user_id: Option<String>, count: u32 },
    /// Words to show large to the person who just sent a long run of nudges.
    NudgeSurprise { text: Option<String> },
    RoomUpdated(Option<Room>),
    RoomRemoved { room_id: Option<String> },
    /// A plain-text line for a chat ("Ann left the group").
    RoomEvent { room_id: Option<String>, text: Option<String> },
    ContactsChanged,
    /// A call's state (flat payload). Empty participants means it is over.
    CallActive(Option<CallState>),
    CallRing { room_id: Option<String>, from_user_id: Option<String>, from_name: Option<String>, started_at: Option<i64> },
    CallRingStop { room_id: Option<String> },
    CallAccepted { room_id: Option<String>, user_id: Option<String> },
    CallDeclined { room_id: Option<String>, user_id: Option<String> },
    CallEnd { room_id: Option<String> },
    /// A device that is joining this computer's call has no key for it yet.
    CallKeyWant { room_id: Option<String>, key_id: Option<String>, device: Option<String>, public_key: Option<String> },
    StickersChanged { rev: Option<i64> },
    /// A frame type this version does not know (kept whole).
    Unknown(RealtimeFrame),
}

impl RealtimeEvent {
    /// The typed event for a frame.
    pub fn from_frame(f: RealtimeFrame) -> RealtimeEvent {
        match f.kind() {
            FrameKind::Ready => RealtimeEvent::Ready { me: f.me(), online: f.online().unwrap_or_default(), calls: f.calls().unwrap_or_default() },
            FrameKind::Presence => RealtimeEvent::Presence { user: f.user() },
            FrameKind::Subscribed => RealtimeEvent::Subscribed { room_id: f.room_id() },
            FrameKind::Message => RealtimeEvent::Message(f.message()),
            FrameKind::MessageUpdated => RealtimeEvent::MessageUpdated(f.message()),
            FrameKind::MessageDeleted => RealtimeEvent::MessageDeleted { room_id: f.room_id(), id: f.id() },
            FrameKind::Pins => RealtimeEvent::Pins { room_id: f.room_id(), pinned: f.pinned().unwrap_or_default() },
            FrameKind::PinHistory => RealtimeEvent::PinHistory { room_id: f.room_id(), closed: f.value("closed").unwrap_or_default() },
            FrameKind::Read => RealtimeEvent::Read { room_id: f.room_id(), user_id: f.user_id(), at: f.at() },
            FrameKind::Sending => RealtimeEvent::Sending { room_id: f.room_id(), user_id: f.user_id(), what: f.str("what") },
            FrameKind::Typing => RealtimeEvent::Typing { room_id: f.room_id(), user_id: f.user_id(), typing: f.typing() },
            FrameKind::Nudge => RealtimeEvent::Nudge { room_id: f.room_id(), user_id: f.user_id(), count: f.long("count").unwrap_or(1).clamp(1, 1_000_000) as u32 },
            FrameKind::NudgeSurprise => RealtimeEvent::NudgeSurprise { text: f.text() },
            FrameKind::RoomUpdated => RealtimeEvent::RoomUpdated(f.room()),
            FrameKind::RoomRemoved => RealtimeEvent::RoomRemoved { room_id: f.room_id() },
            FrameKind::RoomEvent => RealtimeEvent::RoomEvent { room_id: f.room_id(), text: f.text() },
            FrameKind::ContactsChanged => RealtimeEvent::ContactsChanged,
            FrameKind::CallActive => RealtimeEvent::CallActive(f.as_call_state()),
            FrameKind::CallRing => RealtimeEvent::CallRing {
                room_id: f.room_id(),
                from_user_id: f.from_user_id(),
                from_name: f.from_name(),
                started_at: f.long("startedAt"),
            },
            FrameKind::CallRingStop => RealtimeEvent::CallRingStop { room_id: f.room_id() },
            FrameKind::CallAccepted => RealtimeEvent::CallAccepted { room_id: f.room_id(), user_id: f.user_id() },
            FrameKind::CallDeclined => RealtimeEvent::CallDeclined { room_id: f.room_id(), user_id: f.user_id() },
            FrameKind::CallEnd => RealtimeEvent::CallEnd { room_id: f.room_id() },
            FrameKind::CallKeyWant => RealtimeEvent::CallKeyWant {
                room_id: f.room_id(),
                key_id: f.str("keyId"),
                device: f.str("device"),
                public_key: f.str("publicKey"),
            },
            FrameKind::StickersChanged => RealtimeEvent::StickersChanged { rev: f.long("rev") },
            FrameKind::Unknown => RealtimeEvent::Unknown(f),
        }
    }

    /// Parse a text frame straight into an event (`None` for something that is not a JSON object).
    pub fn parse(json: &str) -> Option<RealtimeEvent> {
        RealtimeFrame::parse(json).map(RealtimeEvent::from_frame)
    }
}

/// Timings of the channel.
#[derive(Debug, Clone)]
pub struct RealtimeOptions {
    /// Silence after which the channel counts as dead (only once the server has answered a ping).
    pub idle_timeout: Duration,
    pub ping_interval: Duration,
    pub connect_timeout: Duration,
    pub min_backoff: Duration,
    pub max_backoff: Duration,
    pub auto_reconnect: bool,
    pub user_agent: String,
}

impl Default for RealtimeOptions {
    fn default() -> Self {
        RealtimeOptions {
            idle_timeout: Duration::from_secs(75),
            ping_interval: Duration::from_secs(25),
            connect_timeout: Duration::from_secs(15),
            min_backoff: crate::backoff::DEFAULT_MIN,
            max_backoff: crate::backoff::DEFAULT_MAX,
            auto_reconnect: true,
            user_agent: crate::api::default_user_agent(),
        }
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Writer = SplitSink<Socket, WsMessage>;
type Reader = SplitStream<Socket>;

/// Supplies the `hearth_session` cookie at each (re)connect.
pub type CookieProvider = Arc<dyn Fn() -> Option<String> + Send + Sync>;

struct Inner {
    endpoint: Url,
    cookie: CookieProvider,
    options: RealtimeOptions,
    auto_reconnect: AtomicBool,
    state: AtomicU8,
    writer: tokio::sync::Mutex<Option<Writer>>,
    events: broadcast::Sender<RealtimeEvent>,
    lifetime: Mutex<Option<CancellationToken>>,
    supervisor: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// The realtime client. Cheap to clone; clones share the socket.
#[derive(Clone)]
pub struct Realtime {
    inner: Arc<Inner>,
}

const DEMOTION_TEXT: &str = "no longer the main";

fn demotion_in(text: &str) -> Option<String> {
    if text.to_ascii_lowercase().contains(DEMOTION_TEXT) {
        Some(text.to_string())
    } else {
        None
    }
}

/// `{"t":"pong"}`, allowing spaces.
fn is_pong(json: &str) -> bool {
    json.len() <= 64 && json.replace(' ', "") == "{\"t\":\"pong\"}"
}

/// The `/ws` address for a server: `ws(s)://host[:port]/ws?device=<id>&callKeys=1` (the id cut to 64 characters; the rest says this
/// app knows call keys, see [`crate::call_key`]).
pub fn endpoint_for(base: &Url, device_id: &str) -> Url {
    let mut u = base.clone();
    let scheme = if base.scheme() == "https" { "wss" } else { "ws" };
    let _ = u.set_scheme(scheme);
    u.set_path("/ws");
    let device: String = device_id.chars().take(64).collect();
    u.set_query(Some(&format!("device={}&callKeys=1", crate::api::escape(&device))));
    u.set_fragment(None);
    u
}

enum Ended {
    /// Close frame or end of stream; `Some` when it was a demotion.
    Closed(Option<String>),
    Failed(String),
}

impl Realtime {
    /// A channel for the server at `base` (the API base URL), naming this device `device_id`. The device id
    /// must be the one used for call tokens ([`crate::api::ApiClient::call_token`]).
    pub fn new(base: &Url, cookie: CookieProvider, device_id: &str, options: RealtimeOptions) -> Realtime {
        let (events, _) = broadcast::channel(1024);
        let device = if device_id.is_empty() { "wlm" } else { device_id };
        Realtime {
            inner: Arc::new(Inner {
                endpoint: endpoint_for(base, device),
                cookie,
                auto_reconnect: AtomicBool::new(options.auto_reconnect),
                options,
                state: AtomicU8::new(ConnectionState::Idle.to_u8()),
                writer: tokio::sync::Mutex::new(None),
                events,
                lifetime: Mutex::new(None),
                supervisor: Mutex::new(None),
            }),
        }
    }

    pub fn endpoint(&self) -> &Url {
        &self.inner.endpoint
    }

    pub fn state(&self) -> ConnectionState {
        ConnectionState::from_u8(self.inner.state.load(Ordering::SeqCst))
    }

    pub fn is_open(&self) -> bool {
        self.state() == ConnectionState::Open
    }

    pub fn auto_reconnect(&self) -> bool {
        self.inner.auto_reconnect.load(Ordering::SeqCst)
    }

    pub fn set_auto_reconnect(&self, on: bool) {
        self.inner.auto_reconnect.store(on, Ordering::SeqCst);
    }

    /// Listen to everything the channel reports. Subscribe before [`Realtime::start`] to see the first events.
    pub fn subscribe(&self) -> broadcast::Receiver<RealtimeEvent> {
        self.inner.events.subscribe()
    }

    fn emit(&self, ev: RealtimeEvent) {
        let _ = self.inner.events.send(ev);
    }

    fn set_state(&self, s: ConnectionState) {
        let old = self.inner.state.swap(s.to_u8(), Ordering::SeqCst);
        if old != s.to_u8() {
            self.emit(RealtimeEvent::StateChanged(s));
        }
    }

    /// Start the socket and its reconnect supervisor, returning at once. Needs a tokio runtime.
    pub fn start(&self) {
        let mut sup = self.inner.supervisor.lock();
        if sup.is_some() {
            return;
        }
        let token = CancellationToken::new();
        *self.inner.lifetime.lock() = Some(token.clone());
        let me = self.clone();
        *sup = Some(tokio::spawn(async move { me.supervise(token).await }));
    }

    /// Start and wait for the first successful connect (or fail after the connect timeout plus 5 s).
    pub async fn connect(&self) -> Result<()> {
        let mut rx = self.subscribe();
        if self.is_open() {
            return Ok(());
        }
        self.start();
        let wait = self.inner.options.connect_timeout + Duration::from_secs(5);
        let opened = async {
            loop {
                match rx.recv().await {
                    Ok(RealtimeEvent::Opened) => return Ok(()),
                    Ok(RealtimeEvent::SignedOut) => return Err(Error::SignedOut),
                    Ok(RealtimeEvent::StateChanged(ConnectionState::Closed)) => return Err(Error::WebSocket("the realtime channel closed".into())),
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if self.is_open() {
                            return Ok(());
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => return Err(Error::WebSocket("the realtime channel closed".into())),
                }
            }
        };
        match tokio::time::timeout(wait, opened).await {
            Ok(r) => r,
            Err(_) => Err(Error::Timeout("the realtime channel did not open in time".into())),
        }
    }

    /// Close the socket and stop reconnecting. Waits up to 3 s for the supervisor to finish.
    pub async fn stop(&self) {
        if let Some(t) = self.inner.lifetime.lock().take() {
            t.cancel();
        }
        self.close_current().await;
        let handle = self.inner.supervisor.lock().take();
        if let Some(h) = handle {
            let _ = tokio::time::timeout(Duration::from_secs(3), h).await;
        }
        self.set_state(ConnectionState::Closed);
    }

    // ---------------------------------------------------------------- outbound frames

    pub async fn subscribe_room(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "subscribe", "roomId": room_id })).await
    }

    /// What I am sending in a chat, `None` when it is over.
    pub async fn set_sending(&self, room_id: &str, what: Option<&str>) -> Result<()> {
        self.send(&json!({ "t": "sending", "roomId": room_id, "what": what })).await
    }

    pub async fn set_typing(&self, room_id: &str, typing: bool) -> Result<()> {
        self.send(&json!({ "t": "typing", "roomId": room_id, "typing": typing })).await
    }

    pub async fn send_nudge(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "nudge", "roomId": room_id })).await
    }

    /// Status is online, away, busy or invisible.
    pub async fn set_presence(&self, status: &str, status_message: Option<&str>) -> Result<()> {
        self.send(&json!({ "t": "presence.set", "status": status, "statusMessage": status_message.unwrap_or("") })).await
    }

    /// Whether this device is on screen (the server only pushes notifications when no device is).
    pub async fn set_visible(&self, visible: bool) -> Result<()> {
        self.send(&json!({ "t": "presence.visibility", "visible": visible })).await
    }

    /// Whether nobody has used this computer for a while; the server shows an Available person as Away while every device is idle.
    pub async fn set_idle(&self, idle: bool) -> Result<()> {
        self.send(&json!({ "t": "presence.idle", "idle": idle })).await
    }

    /// Ring the other members of a chat.
    pub async fn call_start(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.start", "roomId": room_id })).await
    }

    pub async fn call_join(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.join", "roomId": room_id })).await
    }

    pub async fn call_leave(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.leave", "roomId": room_id })).await
    }

    pub async fn call_accept(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.accept", "roomId": room_id })).await
    }

    pub async fn call_decline(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.decline", "roomId": room_id })).await
    }

    /// Report this device's microphone and camera in a call. Send it on every change and every 10 s while in a
    /// call: the server also uses it to seat this device again after a dropped socket or a server restart.
    pub async fn call_state(&self, room_id: &str, mic: bool, cam: bool) -> Result<()> {
        self.send(&json!({ "t": "call.state", "roomId": room_id, "mic": mic, "cam": cam, "screen": false })).await
    }

    /// End the call for everyone (closes the media room).
    pub async fn call_end(&self, room_id: &str) -> Result<()> {
        self.send(&json!({ "t": "call.end", "roomId": room_id })).await
    }

    pub async fn send(&self, frame: &Value) -> Result<()> {
        self.send_raw(&frame.to_string()).await
    }

    /// Send a text frame. Fails when the channel is not open (nothing is queued).
    pub async fn send_raw(&self, json: &str) -> Result<()> {
        if json.is_empty() {
            return Err(Error::InvalidArgument("an empty frame".into()));
        }
        if !self.is_open() {
            return Err(Error::InvalidOperation("realtime channel is not open".into()));
        }
        let mut w = self.inner.writer.lock().await;
        match w.as_mut() {
            Some(sink) => sink.send(WsMessage::text(json.to_string())).await.map_err(|e| Error::WebSocket(e.to_string())),
            None => Err(Error::InvalidOperation("realtime channel is not open".into())),
        }
    }

    // ---------------------------------------------------------------- supervisor

    async fn supervise(self, lifetime: CancellationToken) {
        let mut attempt: u32 = 0;
        loop {
            if lifetime.is_cancelled() {
                break;
            }
            self.set_state(if attempt == 0 { ConnectionState::Connecting } else { ConnectionState::Reconnecting });

            let mut failure: Option<String> = None;
            let mut demotion: Option<String> = None;
            let connected = tokio::select! {
                _ = lifetime.cancelled() => break,
                r = tokio::time::timeout(self.inner.options.connect_timeout, self.connect_once()) => r,
            };
            match connected {
                Err(_) => failure = Some("realtime connect timed out".into()),
                Ok(Err(Error::SignedOut)) => {
                    self.close_current().await;
                    self.emit(RealtimeEvent::SignedOut);
                    self.set_state(ConnectionState::Closed);
                    return;
                }
                Ok(Err(e)) => {
                    let text = e.to_string();
                    demotion = demotion_in(&text);
                    failure = Some(text);
                }
                Ok(Ok(reader)) => {
                    let before = attempt;
                    attempt = 0;
                    self.set_state(ConnectionState::Open);
                    self.emit(RealtimeEvent::Opened);
                    if before > 0 {
                        self.emit(RealtimeEvent::Reopened { attempts: before });
                    }
                    let ping_stop = lifetime.child_token();
                    let ping_failed = CancellationToken::new();
                    let pinger = tokio::spawn(self.clone().ping_loop(ping_stop.clone(), ping_failed.clone()));
                    let ended = self.receive_until_failure(reader, &lifetime, &ping_failed).await;
                    ping_stop.cancel();
                    let _ = pinger.await;
                    match ended {
                        Ended::Closed(Some(d)) => demotion = Some(d),
                        Ended::Closed(None) => failure = Some("realtime channel closed by peer".into()),
                        Ended::Failed(e) => {
                            demotion = demotion_in(&e);
                            failure = Some(e);
                        }
                    }
                }
            }
            self.close_current().await;
            if lifetime.is_cancelled() {
                break;
            }
            // The sign-in stays good: this server, or the one that took over, lets the client back in.
            if let Some(reason) = demotion {
                self.emit(RealtimeEvent::Demoted { reason });
            }
            if let Some(error) = failure {
                log::debug!("realtime: {error}");
                self.emit(RealtimeEvent::Faulted { error });
            }
            if !self.auto_reconnect() {
                self.set_state(ConnectionState::Closed);
                return;
            }
            let delay = crate::backoff::delay(
                attempt as i64,
                self.inner.options.min_backoff,
                self.inner.options.max_backoff,
                0.2,
                Some(&mut rand::thread_rng()),
            );
            attempt += 1;
            tokio::select! {
                _ = lifetime.cancelled() => break,
                _ = tokio::time::sleep(delay) => {}
            }
        }
        self.set_state(ConnectionState::Closed);
    }

    async fn connect_once(&self) -> Result<Reader> {
        let Some(cookie) = (self.inner.cookie)().filter(|c| !c.is_empty()) else {
            self.set_auto_reconnect(false);
            return Err(Error::InvalidOperation("no hearth_session cookie available for the realtime channel".into()));
        };
        let mut request = self.inner.endpoint.as_str().into_client_request().map_err(|e| Error::WebSocket(e.to_string()))?;
        let headers = request.headers_mut();
        headers.insert("Cookie", HeaderValue::from_str(&format!("hearth_session={cookie}")).map_err(|e| Error::WebSocket(e.to_string()))?);
        if let Ok(ua) = HeaderValue::from_str(&self.inner.options.user_agent) {
            headers.insert("User-Agent", ua);
        }
        let connector = tokio_tungstenite::Connector::Rustls(crate::tls::client_config());
        let (socket, _response) = tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector))
            .await
            .map_err(|e| match &e {
                tokio_tungstenite::tungstenite::Error::Http(r) if r.status().as_u16() == 401 => Error::SignedOut,
                _ => Error::WebSocket(e.to_string()),
            })?;
        let (writer, reader) = socket.split();
        *self.inner.writer.lock().await = Some(writer);
        Ok(reader)
    }

    /// Sends `{"t":"ping"}` now and every ping interval; a failed send means the connection is gone.
    async fn ping_loop(self, stop: CancellationToken, failed: CancellationToken) {
        loop {
            if stop.is_cancelled() {
                return;
            }
            if self.send_raw("{\"t\":\"ping\"}").await.is_err() {
                if !stop.is_cancelled() {
                    // The socket can no longer send: make the receive loop fail now instead of hanging.
                    failed.cancel();
                }
                return;
            }
            // In short steps, by the clock on the wall: a step that took far longer means the computer slept, and the server or a
            // router has most likely dropped the connection meanwhile. Waiting for silence would take over a minute.
            let mut left = self.inner.options.ping_interval;
            while !left.is_zero() {
                let step = left.min(SLEEP_CHECK);
                let before = std::time::SystemTime::now();
                tokio::select! {
                    _ = stop.cancelled() => return,
                    _ = tokio::time::sleep(step) => {}
                }
                if slept(before, std::time::SystemTime::now(), step) {
                    log::info!("the computer slept: connecting again");
                    failed.cancel();
                    return;
                }
                left -= step;
            }
        }
    }

    async fn receive_until_failure(&self, mut reader: Reader, lifetime: &CancellationToken, ping_failed: &CancellationToken) -> Ended {
        // Silence only counts once this server has shown it answers our pings.
        let mut pong_seen = false;
        loop {
            let next = async {
                if pong_seen {
                    tokio::time::timeout(self.inner.options.idle_timeout, reader.next()).await.ok()
                } else {
                    Some(reader.next().await)
                }
            };
            let item = tokio::select! {
                _ = lifetime.cancelled() => return Ended::Failed("stopped".into()),
                _ = ping_failed.cancelled() => return Ended::Failed("realtime channel can no longer send".into()),
                n = next => n,
            };
            let msg = match item {
                None => {
                    return Ended::Failed(format!(
                        "realtime channel went silent (no frame within {} s)",
                        self.inner.options.idle_timeout.as_secs()
                    ))
                }
                Some(None) => return Ended::Closed(None),
                Some(Some(Err(e))) => return Ended::Failed(e.to_string()),
                Some(Some(Ok(m))) => m,
            };
            match msg {
                WsMessage::Text(t) => {
                    let text: &str = t.as_ref();
                    if is_pong(text) {
                        pong_seen = true;
                        continue;
                    }
                    if let Some(frame) = RealtimeFrame::parse(text) {
                        self.emit(RealtimeEvent::from_frame(frame));
                    }
                }
                WsMessage::Close(frame) => return Ended::Closed(Self::demotion_from_close(frame.as_ref())),
                // Protocol pings are answered by tungstenite itself; binary frames are not part of the protocol.
                _ => {}
            }
        }
    }

    fn demotion_from_close(frame: Option<&CloseFrame>) -> Option<String> {
        let f = frame?;
        let reason: &str = f.reason.as_ref();
        if let Some(d) = demotion_in(reason) {
            return Some(d);
        }
        if f.code == CloseCode::from(4001) {
            return Some(if reason.is_empty() { "this server is no longer the main one".to_string() } else { reason.to_string() });
        }
        None
    }

    async fn close_current(&self) {
        let writer = self.inner.writer.lock().await.take();
        if let Some(mut w) = writer {
            let _ = tokio::time::timeout(Duration::from_millis(1500), async {
                let _ = w.send(WsMessage::Close(Some(CloseFrame { code: CloseCode::Normal, reason: "bye".into() }))).await;
                let _ = w.close().await;
            })
            .await;
        }
    }
}

const SLEEP_CHECK: Duration = Duration::from_secs(5);

/// Whether the computer slept during a pause of `step`.
fn slept(before: std::time::SystemTime, after: std::time::SystemTime, step: Duration) -> bool {
    after.duration_since(before).is_ok_and(|d| d > step + Duration::from_secs(30))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_pause_means_the_computer_slept() {
        let t = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let step = Duration::from_secs(5);
        assert!(!slept(t, t + step, step) && !slept(t, t + Duration::from_secs(20), step));
        assert!(slept(t, t + Duration::from_secs(600), step));
        assert!(!slept(t, t - Duration::from_secs(600), step), "the clock was set back");
    }

    use super::*;
    use crate::models::tests::{message_json, room_json, USER_JSON};

    fn parse(json: &str) -> RealtimeFrame {
        RealtimeFrame::parse(json).expect(json)
    }

    #[test]
    fn every_documented_server_frame_maps_to_a_kind() {
        let cases = [
            ("ready", FrameKind::Ready),
            ("presence", FrameKind::Presence),
            ("subscribed", FrameKind::Subscribed),
            ("message", FrameKind::Message),
            ("message.updated", FrameKind::MessageUpdated),
            ("message.deleted", FrameKind::MessageDeleted),
            ("pins", FrameKind::Pins),
            ("pinHistory", FrameKind::PinHistory),
            ("read", FrameKind::Read),
            ("sending", FrameKind::Sending),
            ("typing", FrameKind::Typing),
            ("nudge", FrameKind::Nudge),
            ("nudge.surprise", FrameKind::NudgeSurprise),
            ("room.updated", FrameKind::RoomUpdated),
            ("room.removed", FrameKind::RoomRemoved),
            ("room.event", FrameKind::RoomEvent),
            ("contacts.changed", FrameKind::ContactsChanged),
            ("call.active", FrameKind::CallActive),
            ("call.ring", FrameKind::CallRing),
            ("call.ring.stop", FrameKind::CallRingStop),
            ("call.accepted", FrameKind::CallAccepted),
            ("call.declined", FrameKind::CallDeclined),
            ("call.end", FrameKind::CallEnd),
            ("call.key.want", FrameKind::CallKeyWant),
            ("stickers.changed", FrameKind::StickersChanged),
        ];
        for (t, kind) in cases {
            assert_eq!(parse(&format!("{{ \"t\": \"{t}\" }}")).kind(), kind, "{t}");
        }
    }

    #[test]
    fn ready_carries_me_online_and_calls() {
        let json = format!(
            r#"{{ "t": "ready", "me": {USER_JSON}, "online": [ {USER_JSON} ],
                "calls": [ {{ "roomId": "r1", "ringing": true, "startedBy": "u1", "startedAt": 1730000000000, "participants": [ "u1" ], "states": {{}} }} ] }}"#
        );
        let ev = parse(&json);
        assert_eq!(ev.kind(), FrameKind::Ready);
        assert_eq!(ev.me().unwrap().username.as_deref(), Some("b"));
        assert_eq!(ev.online().unwrap().len(), 1);
        let calls = ev.calls().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].ringing);
        match RealtimeEvent::from_frame(ev) {
            RealtimeEvent::Ready { me, online, calls } => {
                assert!(me.is_some());
                assert_eq!(online.len(), 1);
                assert_eq!(calls.len(), 1);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn message_frame_unwraps_full_message() {
        let ev = parse(&format!("{{ \"t\": \"message\", \"message\": {} }}", message_json()));
        assert_eq!(ev.kind(), FrameKind::Message);
        let m = ev.message().unwrap();
        assert_eq!(m.body.as_deref(), Some("hello"));
        assert_eq!(m.room_id.as_deref(), Some("room_1"));
    }

    #[test]
    fn typing_frame_carries_flag() {
        let on = parse(r#"{ "t": "typing", "roomId": "r1", "userId": "u2", "typing": true }"#);
        assert_eq!(on.typing(), Some(true));
        assert_eq!(on.room_id().as_deref(), Some("r1"));
        assert_eq!(on.user_id().as_deref(), Some("u2"));
        assert_eq!(parse(r#"{ "t": "typing", "roomId": "r1", "userId": "u2", "typing": false }"#).typing(), Some(false));
        let missing = parse(r#"{ "t": "typing", "roomId": "r1" }"#);
        assert_eq!(missing.typing(), None, "absent flag must not silently read as true");
        assert_eq!(RealtimeEvent::from_frame(missing), RealtimeEvent::Typing { room_id: Some("r1".into()), user_id: None, typing: None });
    }

    #[test]
    fn deleted_frame_has_room_and_id() {
        let ev = parse(r#"{ "t": "message.deleted", "roomId": "r1", "id": "m1" }"#);
        assert_eq!(ev.kind(), FrameKind::MessageDeleted);
        assert_eq!(ev.room_id().as_deref(), Some("r1"));
        assert_eq!(ev.id().as_deref(), Some("m1"));
    }

    #[test]
    fn read_frame_carries_timestamp() {
        assert_eq!(parse(r#"{ "t": "read", "roomId": "r1", "userId": "u1", "at": 1730000000123 }"#).at(), Some(1730000000123));
    }

    #[test]
    fn room_updated_unwraps_room() {
        let ev = parse(&format!("{{ \"t\": \"room.updated\", \"room\": {} }}", room_json()));
        assert_eq!(ev.kind(), FrameKind::RoomUpdated);
        assert_eq!(ev.room().unwrap().name.as_deref(), Some("somewhere"));
    }

    #[test]
    fn room_event_carries_system_text() {
        let ev = parse(r#"{ "t": "room.event", "roomId": "r1", "text": "Ann left the group" }"#);
        assert_eq!(ev.kind(), FrameKind::RoomEvent);
        assert_eq!(ev.text().as_deref(), Some("Ann left the group"));
    }

    #[test]
    fn contacts_changed_has_no_payload() {
        let ev = parse(r#"{ "t": "contacts.changed" }"#);
        assert_eq!(ev.kind(), FrameKind::ContactsChanged);
        assert!(ev.room_id().is_none());
        assert!(ev.message().is_none());
        assert_eq!(RealtimeEvent::from_frame(ev), RealtimeEvent::ContactsChanged);
    }

    #[test]
    fn call_active_payload_is_flat() {
        let json = r#"{ "t": "call.active", "roomId": "r1", "ringing": false,
            "startedBy": "u1", "startedByName": "Ann", "startedAt": 1730000000000,
            "participants": [ "u1", "u2" ],
            "states": { "u1:win7": { "mic": true, "cam": false, "screen": false, "reportAt": 1730000000500 } } }"#;
        let ev = parse(json);
        let call = ev.as_call_state().unwrap();
        assert_eq!(ev.kind(), FrameKind::CallActive);
        assert_eq!(call.room_id.as_deref(), Some("r1"));
        assert_eq!(call.started_by_name.as_deref(), Some("Ann"));
        assert_eq!(call.participants.as_ref().unwrap().len(), 2);
        let st = &call.states.as_ref().unwrap()["u1:win7"];
        assert!(st.mic);
        assert_eq!(st.report_at, Some(1730000000500));
    }

    #[test]
    fn call_ring_carries_caller() {
        let ev = parse(r#"{ "t": "call.ring", "roomId": "r1", "fromUserId": "u1", "fromName": "Ann", "startedAt": 1730000000000 }"#);
        assert_eq!(ev.kind(), FrameKind::CallRing);
        assert_eq!(ev.from_user_id().as_deref(), Some("u1"));
        assert_eq!(ev.from_name().as_deref(), Some("Ann"));
        assert_eq!(
            RealtimeEvent::from_frame(ev),
            RealtimeEvent::CallRing { room_id: Some("r1".into()), from_user_id: Some("u1".into()), from_name: Some("Ann".into()), started_at: Some(1730000000000) }
        );
    }

    #[test]
    fn unknown_type_is_not_an_error() {
        let ev = parse(r#"{ "t": "something.new", "payload": { "a": 1 } }"#);
        assert_eq!(ev.kind(), FrameKind::Unknown);
        assert_eq!(ev.t, "something.new");
        assert!(ev.raw.get("payload").is_some());
        assert!(matches!(RealtimeEvent::from_frame(ev), RealtimeEvent::Unknown(_)));
    }

    #[test]
    fn malformed_input_returns_none() {
        for bad in ["", "   ", "{ not json", "[1,2,3]", "42"] {
            assert!(RealtimeFrame::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn wrong_field_type_degrades_instead_of_failing() {
        let ev = parse(r#"{ "t": "read", "roomId": "r1", "at": "not-a-number" }"#);
        assert_eq!(ev.kind(), FrameKind::Read);
        assert_eq!(ev.at(), None);
        assert_eq!(ev.room_id().as_deref(), Some("r1"));
    }

    #[test]
    fn missing_type_becomes_unknown() {
        let ev = parse(r#"{ "roomId": "r1" }"#);
        assert_eq!(ev.kind(), FrameKind::Unknown);
        assert_eq!(ev.t, "");
    }

    #[test]
    fn parses_the_stickers_changed_frame() {
        assert_eq!(RealtimeEvent::parse(r#"{"t":"stickers.changed","rev":12}"#), Some(RealtimeEvent::StickersChanged { rev: Some(12) }));
    }

    #[test]
    fn pong_is_recognised_with_or_without_spaces() {
        assert!(is_pong(r#"{"t":"pong"}"#));
        assert!(is_pong(r#"{ "t": "pong" }"#));
        assert!(!is_pong(r#"{"t":"ping"}"#));
    }

    #[test]
    fn the_socket_address_names_the_device() {
        let base = Url::parse("https://chat.example.org/sub/").unwrap();
        assert_eq!(endpoint_for(&base, "pc-1 2").as_str(), "wss://chat.example.org/ws?device=pc-1%202&callKeys=1");
        let plain = Url::parse("http://localhost:8080/").unwrap();
        let long = "x".repeat(80);
        let u = endpoint_for(&plain, &long);
        assert_eq!(u.scheme(), "ws");
        assert_eq!(u.query().unwrap().len(), "device=&callKeys=1".len() + 64);
    }

    #[test]
    fn a_demotion_is_recognised_by_code_or_text() {
        let by_text = CloseFrame { code: CloseCode::Normal, reason: "this node is no longer the main".into() };
        assert!(Realtime::demotion_from_close(Some(&by_text)).is_some());
        let by_code = CloseFrame { code: CloseCode::from(4001), reason: "".into() };
        assert!(Realtime::demotion_from_close(Some(&by_code)).is_some());
        let normal = CloseFrame { code: CloseCode::Normal, reason: "bye".into() };
        assert!(Realtime::demotion_from_close(Some(&normal)).is_none());
    }

    #[tokio::test]
    async fn sending_while_closed_fails_and_no_cookie_stops_reconnecting() {
        let rt = Realtime::new(&Url::parse("http://127.0.0.1:9/").unwrap(), Arc::new(|| None), "test", RealtimeOptions::default());
        assert!(rt.call_state("r1", true, false).await.is_err());
        let mut rx = rt.subscribe();
        rt.start();
        let mut saw_fault = false;
        loop {
            match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap() {
                RealtimeEvent::Faulted { .. } => saw_fault = true,
                RealtimeEvent::StateChanged(ConnectionState::Closed) => break,
                _ => {}
            }
        }
        assert!(saw_fault);
        assert!(!rt.auto_reconnect());
    }

    /// A server that answers every socket with `replies` in turn (the last one again after that).
    async fn answering(replies: &'static [&'static str]) -> (Url, Arc<std::sync::atomic::AtomicUsize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let i = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let _ = sock.write_all(replies[i.min(replies.len() - 1)].as_bytes()).await;
            }
        });
        (url, asked)
    }

    #[tokio::test]
    async fn a_refused_session_ends_the_channel_but_a_standby_server_does_not() {
        let options = RealtimeOptions { min_backoff: Duration::from_millis(10), max_backoff: Duration::from_millis(20), ..Default::default() };
        let (url, asked) = answering(&["HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n", "HTTP/1.1 401 Unauthorized\r\n\r\n"]).await;
        let rt = Realtime::new(&url, Arc::new(|| Some("c".into())), "test", options);
        assert!(matches!(rt.connect().await, Err(Error::SignedOut)));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2, "503 is tried again, 401 is not");
    }
}
