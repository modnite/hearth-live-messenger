//! Ties the HTTP and realtime halves together (port of HearthSession.cs): session state, per-room transcripts,
//! event fan-out, end-to-end encryption of what is sent and received, and the reconnect/backfill rule.
//! The UI listens to [`Session::subscribe`] and never talks to the socket directly (though [`Session::realtime`]
//! is there for call signalling).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use tokio::sync::broadcast;

use crate::api::{ApiClient, UploadSource};
use crate::e2ee::{E2ee, E2eeKeyStore};
use crate::error::{Error, Result};
use crate::history;
use crate::message_store::MessageStore;
use crate::models::{presence, Attachment, CallState, CallToken, HearthUser, Message, ReadState, RememberedDevice, Room};
use crate::realtime::{ConnectionState, Realtime, RealtimeEvent, RealtimeOptions};
use crate::stickers::StickerService;

/// Shown instead of a message this device cannot open yet.
pub const LOCKED_TEXT: &str = "Encrypted message. This computer cannot read it yet.";

/// The encryption type a session uses.
pub type SessionE2ee = E2ee<ApiClient>;

/// What a session reports to the UI, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// The `ready` frame: who I am, who is online, which calls are in progress.
    Ready { me: Option<HearthUser>, online: Vec<HearthUser>, calls: Vec<CallState> },
    /// A message the transcript did not have (live, sent by me, or backfilled).
    MessageAdded(Message),
    MessageUpdated(Message),
    MessageRemoved { room_id: String, message_id: String },
    RoomChanged(Room),
    RoomRemoved { room_id: String },
    /// A plain-text system line for a chat ("Ann left the group").
    RoomEventLine { room_id: String, text: String },
    RoomsReloaded(Vec<Room>),
    ContactsChanged,
    PresenceChanged(HearthUser),
    TypingChanged { room_id: String, user_id: String, typing: bool },
    Nudged { room_id: String, from_user_id: String },
    PinsChanged { room_id: String, pinned: Vec<Message> },
    /// My pinned history changed: the chat's banner may have closed (an empty `room_id` = every chat).
    PinHistoryChanged { room_id: String },
    ReadChanged { room_id: String, user_id: String, at: i64 },
    ConnectionChanged(ConnectionState),
    /// The server node demoted this connection; sign in again (possibly to another address).
    Demoted(String),
    Faulted(String),
    /// After a reconnect: how many missed messages were merged into the open chats.
    Resynced(usize),
    /// A call's state changed (also when it ends: empty participants).
    CallStateChanged(CallState),
    /// Someone is calling: ring.
    IncomingCall { room_id: String, from_user_id: String, from_name: String },
    /// Stop ringing for this chat (answered elsewhere, or given up).
    RingStopped { room_id: String },
    CallAccepted { room_id: String, user_id: String },
    CallDeclined { room_id: String, user_id: String },
    CallEnded { room_id: String },
    /// This account's stickers changed on the server (the session's [`StickerService`] refreshes itself).
    StickersChanged,
}

#[derive(Default)]
struct State {
    stores: HashMap<String, MessageStore>,
    open_rooms: HashSet<String>,
    history_loaded: HashSet<String>,
    rooms: Vec<Room>,
    me: Option<HearthUser>,
    online: Vec<HearthUser>,
    active_calls: Vec<CallState>,
}

struct Inner {
    api: ApiClient,
    device_id: String,
    e2ee: RwLock<Option<Arc<SessionE2ee>>>,
    stickers: Arc<StickerService>,
    state: Mutex<State>,
    realtime: Mutex<Option<Realtime>>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    events: broadcast::Sender<SessionEvent>,
    resyncing: AtomicBool,
    realtime_options: RealtimeOptions,
}

/// A signed-in session. Cheap to clone.
#[derive(Clone)]
pub struct Session {
    inner: Arc<Inner>,
}

fn opt(s: &Option<String>) -> String {
    s.clone().unwrap_or_default()
}

impl Session {
    /// A session over `api`, naming this device `device_id` for the socket and for call tokens (≤ 64 characters).
    pub fn new(api: ApiClient, device_id: &str) -> Session {
        Self::with_options(api, device_id, RealtimeOptions::default())
    }

    pub fn with_options(api: ApiClient, device_id: &str, realtime_options: RealtimeOptions) -> Session {
        let (events, _) = broadcast::channel(1024);
        let device: String = if device_id.is_empty() { "wlm".to_string() } else { device_id.chars().take(64).collect() };
        Session {
            inner: Arc::new(Inner {
                stickers: StickerService::new(api.clone()),
                api,
                device_id: device,
                e2ee: RwLock::new(None),
                state: Mutex::new(State::default()),
                realtime: Mutex::new(None),
                pump: Mutex::new(None),
                events,
                resyncing: AtomicBool::new(false),
                realtime_options,
            }),
        }
    }

    pub fn api(&self) -> &ApiClient {
        &self.inner.api
    }

    /// This device's id: the `?device=` of the socket and the `device` of every call token.
    pub fn device_id(&self) -> &str {
        &self.inner.device_id
    }

    pub fn stickers(&self) -> &Arc<StickerService> {
        &self.inner.stickers
    }

    /// Listen to everything the session reports.
    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.inner.events.subscribe()
    }

    fn emit(&self, ev: SessionEvent) {
        let _ = self.inner.events.send(ev);
    }

    // ---------------------------------------------------------------- encryption

    /// End-to-end encryption for this device, once set. `None` means no encryption support.
    pub fn e2ee(&self) -> Option<Arc<SessionE2ee>> {
        self.inner.e2ee.read().clone()
    }

    /// Turn on encryption with a key store. Call [`E2ee::init`] on the result (the account does this).
    pub fn enable_e2ee(&self, store: Arc<dyn E2eeKeyStore>) -> Arc<SessionE2ee> {
        let e = Arc::new(E2ee::new(self.inner.api.clone(), store));
        *self.inner.e2ee.write() = Some(e.clone());
        e
    }

    pub fn set_e2ee(&self, e2ee: Option<Arc<SessionE2ee>>) {
        *self.inner.e2ee.write() = e2ee;
    }

    /// Turns an encrypted body into readable text in place. A message this device cannot open yet says so
    /// instead of showing ciphertext, and is marked `locked`.
    pub fn unseal(&self, message: &mut Message) {
        let Some(e) = self.e2ee() else { return };
        let room = opt(&message.room_id);
        if let Some(reply) = message.reply_to.as_mut() {
            if SessionE2ee::is_encrypted(reply.body.as_deref()) {
                reply.body = Some(e.decrypt_text(&room, reply.body.as_deref().unwrap_or("")).unwrap_or_else(|| LOCKED_TEXT.to_string()));
            }
        }
        if !SessionE2ee::is_encrypted(message.body.as_deref()) {
            return;
        }
        let text = e.decrypt_text(&room, message.body.as_deref().unwrap_or(""));
        message.locked = text.is_none();
        message.body = Some(text.unwrap_or_else(|| LOCKED_TEXT.to_string()));
    }

    /// The words of a message body: decrypted when it is encrypted and this computer has the key, else the
    /// stored text (or the locked notice).
    pub fn readable(&self, room_id: &str, body: Option<&str>) -> Option<String> {
        let Some(e) = self.e2ee() else { return body.map(str::to_string) };
        if !SessionE2ee::is_encrypted(body) {
            return body.map(str::to_string);
        }
        Some(e.decrypt_text(room_id, body.unwrap_or("")).unwrap_or_else(|| LOCKED_TEXT.to_string()))
    }

    fn find_room(&self, room_id: &str) -> Option<Room> {
        self.inner.state.lock().rooms.iter().find(|r| r.id.as_deref() == Some(room_id)).cloned()
    }

    fn not_ready() -> Error {
        Error::InvalidOperation("This chat is end-to-end encrypted and this computer does not have the key yet.".into())
    }

    // ---------------------------------------------------------------- state

    pub fn me(&self) -> Option<HearthUser> {
        self.inner.state.lock().me.clone().or_else(|| self.inner.api.me())
    }

    /// Pins whose banner I closed in this chat (my pinned history).
    pub fn pins_closed(&self, room_id: &str) -> Vec<String> {
        let st = self.inner.state.lock();
        st.rooms.iter().find(|r| r.id.as_deref() == Some(room_id)).and_then(|r| r.pins_closed.clone()).unwrap_or_default()
    }

    pub fn set_pins_closed(&self, room_id: &str, closed: Vec<String>) {
        let mut st = self.inner.state.lock();
        if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id)) {
            r.pins_closed = Some(closed);
        }
    }

    /// Close a chat's pinned banner: closed here at once, then kept by the server for my other devices.
    pub async fn close_pin(&self, room_id: &str, message_id: &str) -> Result<()> {
        let mut closed = self.pins_closed(room_id);
        if !closed.iter().any(|c| c == message_id) {
            closed.push(message_id.to_string());
        }
        self.set_pins_closed(room_id, closed);
        self.api().close_pin(room_id, message_id).await
    }

    /// Everything the server returned, including archived chats.
    pub fn rooms(&self) -> Vec<Room> {
        self.inner.state.lock().rooms.clone()
    }

    /// Keep a chat's list line current: its newest message, and one more unread when it came from someone else.
    fn note_last_message(&self, m: &Message) {
        let mut st = self.inner.state.lock();
        let me = st.me.as_ref().and_then(|u| u.id.clone()).or_else(|| self.inner.api.me().and_then(|u| u.id));
        let room = m.room_id.clone().unwrap_or_default();
        if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room.as_str())) {
            let newer = r.last_message.as_ref().map(|lm| lm.created_at <= m.created_at).unwrap_or(true);
            if newer {
                let fresh = r.last_message.as_ref().and_then(|lm| lm.id.clone()) != m.id;
                r.last_message = Some(Box::new(m.clone()));
                if fresh && m.user_id.is_some() && m.user_id != me {
                    r.unread += 1;
                }
            }
        }
    }

    /// This person has read the chat (it is open and in front): no unread count in the list.
    pub fn note_read(&self, room_id: &str) {
        if let Some(r) = self.inner.state.lock().rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id)) {
            r.unread = 0;
        }
    }

    pub fn visible_rooms(&self) -> Vec<Room> {
        self.rooms().into_iter().filter(|r| !r.archived).collect()
    }

    pub fn room(&self, room_id: &str) -> Option<Room> {
        self.find_room(room_id)
    }

    /// Connected people, from the last `ready` frame.
    pub fn online(&self) -> Vec<HearthUser> {
        self.inner.state.lock().online.clone()
    }

    /// Calls in progress.
    pub fn active_calls(&self) -> Vec<CallState> {
        self.inner.state.lock().active_calls.clone()
    }

    pub fn realtime(&self) -> Option<Realtime> {
        self.inner.realtime.lock().clone()
    }

    pub fn connection_state(&self) -> ConnectionState {
        self.realtime().map(|r| r.state()).unwrap_or(ConnectionState::Idle)
    }

    /// The transcript of a chat as this session holds it, oldest first.
    pub fn messages(&self, room_id: &str) -> Vec<Message> {
        self.inner.state.lock().stores.get(room_id).map(|s| s.messages().to_vec()).unwrap_or_default()
    }

    /// Run something against a chat's transcript (made empty if new).
    pub fn with_store<R>(&self, room_id: &str, f: impl FnOnce(&mut MessageStore) -> R) -> R {
        let mut st = self.inner.state.lock();
        f(st.stores.entry(room_id.to_string()).or_default())
    }

    // ---------------------------------------------------------------- lifecycle

    /// Sign in over HTTP, then open the socket and wait for it.
    pub async fn sign_in(&self, username: &str, password: &str, code: Option<&str>) -> Result<HearthUser> {
        let user = self.inner.api.login(username, password, code).await?;
        self.inner.state.lock().me = Some(user.clone());
        self.start().await?;
        Ok(user)
    }

    /// Signs in with a stored device token and returns the rotated replacement.
    pub async fn remember_sign_in(&self, id: &str, token: &str) -> Result<RememberedDevice> {
        let result = self.inner.api.remember_login(id, token).await?;
        self.inner.state.lock().me = result.user.clone();
        let rotated = RememberedDevice { id: Some(id.to_string()), token: result.token.clone() };
        self.start().await?;
        Ok(rotated)
    }

    pub async fn remember_device(&self, label: Option<&str>) -> Result<RememberedDevice> {
        self.inner.api.remember_device(label).await
    }

    /// Open the realtime channel (if not open yet) and wait for the first connect.
    pub async fn start(&self) -> Result<()> {
        let rt = {
            let mut slot = self.inner.realtime.lock();
            if slot.is_some() {
                return Ok(());
            }
            let api = self.inner.api.clone();
            let base = api.base_url().clone();
            let rt = Realtime::new(&base, Arc::new(move || api.session_cookie_value()), &self.inner.device_id, self.inner.realtime_options.clone());
            *slot = Some(rt.clone());
            rt
        };
        let mut rx = rt.subscribe();
        let me = self.clone();
        let pump = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => me.on_realtime_event(ev).await,
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        log::warn!("session fell {n} realtime events behind; resyncing");
                        me.spawn_resync();
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        *self.inner.pump.lock() = Some(pump);
        rt.connect().await
    }

    /// Close the realtime channel.
    pub async fn stop(&self) {
        let rt = self.inner.realtime.lock().take();
        if let Some(rt) = rt {
            rt.stop().await;
        }
        if let Some(p) = self.inner.pump.lock().take() {
            p.abort();
        }
        self.emit(SessionEvent::ConnectionChanged(ConnectionState::Closed));
    }

    /// Forget everything held in memory (after sign-out).
    pub fn clear(&self) {
        *self.inner.state.lock() = State::default();
        if let Some(e) = self.e2ee() {
            e.clear();
        }
    }

    // ---------------------------------------------------------------- rooms and history

    pub async fn refresh_rooms(&self) -> Result<Vec<Room>> {
        let rooms = self.inner.api.rooms().await?;
        self.inner.state.lock().rooms = rooms.clone();
        self.emit(SessionEvent::RoomsReloaded(rooms.clone()));
        Ok(rooms)
    }

    /// Opens a chat for the UI: subscribes, loads the newest page if the transcript has no history yet,
    /// otherwise backfills anything newer, and marks it read. Returns the transcript.
    pub async fn open_room(&self, room_id: &str) -> Result<Vec<Message>> {
        let (has_history, newest) = {
            let mut st = self.inner.state.lock();
            st.open_rooms.insert(room_id.to_string());
            let loaded = st.history_loaded.contains(room_id);
            let store = st.stores.entry(room_id.to_string()).or_default();
            (loaded && !store.is_empty(), store.newest_at())
        };
        if let Some(rt) = self.realtime().filter(|r| r.is_open()) {
            let _ = rt.subscribe_room(room_id).await;
        }
        // A message that arrived live for a chat nobody had opened lands in its store too; loading only what is
        // newer than it would show it alone, so the first open always loads the newest page.
        if has_history {
            self.load_into(room_id, newest, 20, false).await?;
        } else {
            self.load_into(room_id, None, 1, false).await?;
        }
        self.inner.state.lock().history_loaded.insert(room_id.to_string());
        let _ = self.inner.api.mark_read(room_id).await;
        Ok(self.messages(room_id))
    }

    pub fn close_room(&self, room_id: &str) {
        self.inner.state.lock().open_rooms.remove(room_id);
    }

    /// One page older than what the transcript holds (scroll-up paging). Returns that page.
    pub async fn load_older(&self, room_id: &str, page_size: usize) -> Result<Vec<Message>> {
        let oldest = self.with_store(room_id, |s| s.oldest_at());
        let mut page = self.inner.api.messages(room_id, oldest, page_size).await?;
        for m in page.iter_mut() {
            self.unseal(m);
        }
        self.with_store(room_id, |s| {
            for m in &page {
                s.add_or_update(m.clone());
            }
        });
        Ok(page)
    }

    /// Reads the messages of a chat again that could not be opened when they came in, now that there may be a key for them.
    /// Returns whether there were any.
    pub async fn reopen_locked(&self, room_id: &str) -> Result<bool> {
        let oldest = self.messages(room_id).iter().filter(|m| m.locked).map(|m| m.created_at).min();
        let Some(oldest) = oldest else { return Ok(false) };
        self.load_into(room_id, Some(oldest - 1), 200, false).await?;
        Ok(true)
    }

    /// `arrived`: these are messages that came in while the connection was down, so they are announced as new. The
    /// history of a chat being opened isn't: its window reads the store once this is done.
    async fn load_into(&self, room_id: &str, stop_after_exclusive: Option<i64>, max_pages: usize, arrived: bool) -> Result<usize> {
        let api = self.inner.api.clone();
        let rid = room_id.to_string();
        let messages = history::load(
            |before, limit| {
                let api = api.clone();
                let rid = rid.clone();
                async move { api.messages(&rid, before, limit).await }
            },
            stop_after_exclusive,
            50,
            max_pages,
            None,
        )
        .await?;
        let mut added = 0;
        for mut m in messages {
            self.unseal(&mut m);
            let is_new = self.with_store(room_id, |s| s.add_or_update(m.clone()));
            if is_new {
                added += 1;
                if arrived {
                    self.emit(SessionEvent::MessageAdded(m));
                }
            }
        }
        Ok(added)
    }

    /// Nothing is queued while the socket is down, so a reconnect re-reads the chat list and pulls every
    /// message newer than the newest one held, for each open chat. Returns how many were merged.
    pub async fn resync(&self) -> Result<usize> {
        self.refresh_rooms().await?;
        let open: Vec<String> = self.inner.state.lock().open_rooms.iter().cloned().collect();
        let mut merged = 0;
        for room_id in open {
            let newest = self.with_store(&room_id, |s| s.newest_at());
            merged += self.load_into(&room_id, newest, 200, newest.is_some()).await?;
            if let Some(rt) = self.realtime().filter(|r| r.is_open()) {
                let _ = rt.subscribe_room(&room_id).await;
            }
        }
        Ok(merged)
    }

    fn spawn_resync(&self) {
        if self.inner.resyncing.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            match me.resync().await {
                Ok(n) => me.emit(SessionEvent::Resynced(n)),
                Err(e) => me.emit(SessionEvent::Faulted(e.to_string())),
            }
            me.inner.resyncing.store(false, Ordering::SeqCst);
        });
    }

    // ---------------------------------------------------------------- sending

    /// Send a message. In an encrypted chat the text is sealed first; without the key this fails rather than
    /// sending plain text.
    pub async fn send_message(&self, room_id: &str, body: &str, reply_to: Option<&str>) -> Result<Message> {
        let room = self.find_room(room_id);
        let encrypted = room.as_ref().map(|r| r.encrypted).unwrap_or(false);
        let wire = if encrypted {
            match self.e2ee().filter(|e| e.ready()) {
                Some(e) => e.encrypt_text(room_id, body)?,
                None => return Err(Self::not_ready()),
            }
        } else {
            body.to_string()
        };
        let mut message = self.inner.api.send_message(room_id, &wire, reply_to).await?;
        self.unseal(&mut message);
        if self.with_store(room_id, |s| s.add_or_update(message.clone())) {
            self.emit(SessionEvent::MessageAdded(message.clone()));
        }
        Ok(message)
    }

    /// Edit one of my messages, sealing the new text in an encrypted chat.
    pub async fn edit_message(&self, room_id: &str, message_id: &str, body: &str) -> Result<Message> {
        let encrypted = self.find_room(room_id).map(|r| r.encrypted).unwrap_or(false);
        let wire = if encrypted {
            match self.e2ee().filter(|e| e.ready()) {
                Some(e) => e.encrypt_text(room_id, body)?,
                None => return Err(Self::not_ready()),
            }
        } else {
            body.to_string()
        };
        let mut message = self.inner.api.edit_message(message_id, &wire).await?;
        self.unseal(&mut message);
        self.with_store(room_id, |s| s.add_or_update(message.clone()));
        Ok(message)
    }

    /// Sends a file. In an encrypted chat the bytes are sealed first, so the server only stores ciphertext.
    pub async fn send_file(&self, room_id: &str, content: impl Into<UploadSource>, file_name: &str, mime: &str, caption: Option<&str>) -> Result<Message> {
        let room = self.find_room(room_id);
        let mut message = if !room.map(|r| r.encrypted).unwrap_or(false) {
            self.inner.api.upload_attachment(room_id, content, file_name, mime, caption, false, None).await?
        } else {
            let e = self.e2ee().filter(|e| e.ready()).ok_or_else(Self::not_ready)?;
            let data = content.into().read_all().await?;
            let (sealed, envelope) = e.seal_file(room_id, &data, Some(mime).filter(|m| !m.is_empty()))?;
            // A caption in an encrypted chat is sealed like any message text.
            let caption = match caption {
                Some(c) => Some(e.encrypt_text(room_id, c)?),
                None => None,
            };
            self.inner
                .api
                .upload_attachment(room_id, sealed, file_name, "application/octet-stream", caption.as_deref(), true, Some(&envelope))
                .await?
        };
        self.unseal(&mut message);
        if self.with_store(room_id, |s| s.add_or_update(message.clone())) {
            self.emit(SessionEvent::MessageAdded(message.clone()));
        }
        Ok(message)
    }

    /// Downloads an attachment and, when it is encrypted, opens it. `Ok(None)` when this computer has no key.
    pub async fn download_attachment(&self, room_id: &str, attachment: &Attachment) -> Result<Option<Vec<u8>>> {
        self.download_attachment_with(room_id, attachment, |_, _| {}).await
    }

    /// The same, telling `progress` how many bytes have arrived and how many there will be (when known).
    pub async fn download_attachment_with(&self, room_id: &str, attachment: &Attachment, progress: impl FnMut(u64, Option<u64>)) -> Result<Option<Vec<u8>>> {
        let bytes = self.inner.api.download_attachment_with(attachment.id.as_deref().unwrap_or(""), progress).await?;
        if !attachment.is_encrypted() {
            return Ok(Some(bytes));
        }
        Ok(self.e2ee().and_then(|e| e.open_file(room_id, attachment.envelope.as_deref().unwrap_or(""), &bytes)))
    }

    /// Set my status (online, away, busy or invisible) over the socket.
    pub async fn set_presence(&self, status: &str, status_message: Option<&str>) -> Result<()> {
        if !presence::is_settable(Some(status)) {
            return Err(Error::InvalidArgument("status must be online, away, busy or invisible".into()));
        }
        let rt = self.realtime().ok_or_else(|| Error::InvalidOperation("realtime channel is not started".into()))?;
        rt.set_presence(status, status_message).await
    }

    /// Tell the server whether nobody has used this computer for a while (automatic Away).
    pub async fn set_idle(&self, idle: bool) -> Result<()> {
        self.require_realtime()?.set_idle(idle).await
    }

    pub async fn set_typing(&self, room_id: &str, typing: bool) -> Result<()> {
        self.require_realtime()?.set_typing(room_id, typing).await
    }

    fn require_realtime(&self) -> Result<Realtime> {
        self.realtime().ok_or_else(|| Error::InvalidOperation("realtime channel is not started".into()))
    }

    // ---------------------------------------------------------------- calls

    /// LiveKit credentials for a chat's call, for this device. The device is the socket's `?device=`, as the
    /// server requires.
    pub async fn call_token(&self, room_id: &str) -> Result<CallToken> {
        self.inner.api.call_token(room_id, &self.inner.device_id).await
    }

    /// The LiveKit end-to-end media key for a chat, when it is encrypted and this device has the key.
    pub fn call_media_key(&self, room_id: &str) -> Option<[u8; 32]> {
        if !self.find_room(room_id).map(|r| r.encrypted).unwrap_or(false) {
            return None;
        }
        self.e2ee()?.media_key(room_id)
    }

    pub async fn call_start(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_start(room_id).await
    }
    pub async fn call_accept(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_accept(room_id).await
    }
    pub async fn call_decline(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_decline(room_id).await
    }
    pub async fn call_join(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_join(room_id).await
    }
    pub async fn call_leave(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_leave(room_id).await
    }
    pub async fn call_end(&self, room_id: &str) -> Result<()> {
        self.require_realtime()?.call_end(room_id).await
    }
    /// Report mic/camera; send on every change and every 10 s while in a call.
    pub async fn call_state(&self, room_id: &str, mic: bool, cam: bool) -> Result<()> {
        self.require_realtime()?.call_state(room_id, mic, cam).await
    }

    // ---------------------------------------------------------------- realtime handling

    /// Apply one realtime event (the session's pump calls this; public so tests and tools can feed frames).
    pub async fn on_realtime_event(&self, ev: RealtimeEvent) {
        match ev {
            RealtimeEvent::StateChanged(s) => self.emit(SessionEvent::ConnectionChanged(s)),
            RealtimeEvent::Opened => {}
            RealtimeEvent::Reopened { .. } => self.spawn_resync(),
            RealtimeEvent::Demoted { reason } => self.emit(SessionEvent::Demoted(reason)),
            RealtimeEvent::Faulted { error } => self.emit(SessionEvent::Faulted(error)),
            RealtimeEvent::Ready { me, online, calls } => {
                {
                    let mut st = self.inner.state.lock();
                    if me.is_some() {
                        st.me = me;
                    }
                    st.online = online.clone();
                    st.active_calls = calls.clone();
                }
                self.emit(SessionEvent::Ready { me: self.me(), online, calls });
            }
            RealtimeEvent::Message(Some(mut m)) => {
                self.unseal(&mut m);
                let room = opt(&m.room_id);
                if self.with_store(&room, |s| s.add_or_update(m.clone())) {
                    self.note_last_message(&m);
                    self.emit(SessionEvent::MessageAdded(m));
                }
            }
            RealtimeEvent::MessageUpdated(Some(mut m)) => {
                self.unseal(&mut m);
                let room = opt(&m.room_id);
                self.with_store(&room, |s| s.add_or_update(m.clone()));
                self.emit(SessionEvent::MessageUpdated(m));
            }
            RealtimeEvent::MessageDeleted { room_id: Some(room_id), id: Some(id) } if !room_id.is_empty() && !id.is_empty() => {
                // Deleted messages stay in the transcript as "This message was deleted." (as on Android).
                let now = chrono::Utc::now().timestamp_millis();
                let kept = self.with_store(&room_id, |s| {
                    s.find_mut(&id).map(|m| {
                        m.deleted_at = Some(now);
                        m.body = None;
                        m.attachments = None;
                        m.reactions = None;
                        m.clone()
                    })
                });
                {
                    let mut st = self.inner.state.lock();
                    if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id.as_str())) {
                        if let Some(lm) = r.last_message.as_mut().filter(|lm| lm.id.as_deref() == Some(id.as_str())) {
                            lm.deleted_at = Some(now);
                            lm.body = None;
                            lm.attachments = None;
                        }
                    }
                }
                match kept {
                    Some(m) => self.emit(SessionEvent::MessageUpdated(m)),
                    None => self.emit(SessionEvent::MessageRemoved { room_id, message_id: id }),
                }
            }
            RealtimeEvent::Pins { room_id, pinned } => {
                let room_id = opt(&room_id);
                {
                    // A message pinned anew opens its banner again (the server forgets that I had closed it).
                    let mut st = self.inner.state.lock();
                    if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id.as_str())) {
                        let before: Vec<Option<String>> = r.pinned.iter().flatten().map(|m| m.id.clone()).collect();
                        let fresh: Vec<String> = pinned.iter().filter(|m| !before.contains(&m.id)).filter_map(|m| m.id.clone()).collect();
                        if let Some(c) = r.pins_closed.as_mut() {
                            c.retain(|id| !fresh.contains(id));
                        }
                        r.pinned = Some(pinned.clone());
                    }
                }
                self.emit(SessionEvent::PinsChanged { room_id, pinned })
            }
            RealtimeEvent::PinHistory { room_id, closed } => {
                let room_id = opt(&room_id);
                if !room_id.is_empty() {
                    self.set_pins_closed(&room_id, closed);
                }
                self.emit(SessionEvent::PinHistoryChanged { room_id })
            }
            RealtimeEvent::Read { room_id, user_id, at } => {
                let (room_id, user_id, at) = (opt(&room_id), opt(&user_id), at.unwrap_or(0));
                {
                    // keep the room's read marks current, so ✓✓ shows without a reload
                    let mut st = self.inner.state.lock();
                    if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id.as_str())) {
                        let reads = r.reads.get_or_insert_with(Vec::new);
                        match reads.iter_mut().find(|x| x.user_id.as_deref() == Some(user_id.as_str())) {
                            Some(x) => x.last_read_at = x.last_read_at.max(at),
                            None => reads.push(ReadState { user_id: Some(user_id.clone()), last_read_at: at }),
                        }
                    }
                }
                self.emit(SessionEvent::ReadChanged { room_id, user_id, at })
            }
            RealtimeEvent::Typing { room_id, user_id, typing } => {
                self.emit(SessionEvent::TypingChanged { room_id: opt(&room_id), user_id: opt(&user_id), typing: typing.unwrap_or(false) })
            }
            RealtimeEvent::Nudge { room_id, user_id } => self.emit(SessionEvent::Nudged { room_id: opt(&room_id), from_user_id: opt(&user_id) }),
            RealtimeEvent::RoomUpdated(Some(room)) => {
                {
                    let mut st = self.inner.state.lock();
                    match st.rooms.iter_mut().find(|r| r.id == room.id) {
                        Some(slot) => *slot = room.clone(),
                        None => st.rooms.push(room.clone()),
                    }
                }
                self.emit(SessionEvent::RoomChanged(room));
            }
            RealtimeEvent::RoomRemoved { room_id: Some(room_id) } if !room_id.is_empty() => {
                {
                    let mut st = self.inner.state.lock();
                    st.rooms.retain(|r| r.id.as_deref() != Some(room_id.as_str()));
                    st.stores.remove(&room_id);
                    st.open_rooms.remove(&room_id);
                    st.history_loaded.remove(&room_id);
                }
                self.emit(SessionEvent::RoomRemoved { room_id });
            }
            RealtimeEvent::RoomEvent { room_id, text } => self.emit(SessionEvent::RoomEventLine { room_id: opt(&room_id), text: opt(&text) }),
            RealtimeEvent::ContactsChanged => self.emit(SessionEvent::ContactsChanged),
            RealtimeEvent::StickersChanged { rev } => {
                // Another device changed this account's stickers: every open picker follows.
                let stickers = self.inner.stickers.clone();
                tokio::spawn(async move { stickers.on_server_changed(rev).await });
                self.emit(SessionEvent::StickersChanged);
            }
            RealtimeEvent::Presence { user: Some(user) } => {
                {
                    let mut st = self.inner.state.lock();
                    for room in st.rooms.iter_mut() {
                        for m in room.members.iter_mut().flatten() {
                            if m.id.is_some() && m.id == user.id {
                                m.status = user.status.clone();
                                m.status_message = user.status_message.clone();
                                m.display_name = user.display_name.clone();
                                m.avatar = user.avatar.clone();
                                m.wallpaper = user.wallpaper.clone();
                            }
                        }
                    }
                }
                self.emit(SessionEvent::PresenceChanged(user));
            }
            RealtimeEvent::CallActive(Some(call)) => {
                {
                    // Keep the list of calls in progress current, for "in a call · join" lines.
                    let mut st = self.inner.state.lock();
                    st.active_calls.retain(|c| c.room_id != call.room_id);
                    if call.participants.as_ref().map(|p| !p.is_empty()).unwrap_or(false) {
                        st.active_calls.push(call.clone());
                    }
                }
                self.emit(SessionEvent::CallStateChanged(call));
            }
            RealtimeEvent::CallRing { room_id: Some(room_id), from_user_id, from_name, .. } if !room_id.is_empty() => {
                self.emit(SessionEvent::IncomingCall { room_id, from_user_id: opt(&from_user_id), from_name: opt(&from_name) })
            }
            RealtimeEvent::CallRingStop { room_id: Some(room_id) } if !room_id.is_empty() => self.emit(SessionEvent::RingStopped { room_id }),
            RealtimeEvent::CallAccepted { room_id: Some(room_id), user_id } if !room_id.is_empty() => {
                self.emit(SessionEvent::CallAccepted { room_id, user_id: opt(&user_id) })
            }
            RealtimeEvent::CallDeclined { room_id: Some(room_id), user_id } if !room_id.is_empty() => {
                self.emit(SessionEvent::CallDeclined { room_id, user_id: opt(&user_id) })
            }
            RealtimeEvent::CallEnd { room_id: Some(room_id) } if !room_id.is_empty() => {
                self.inner.state.lock().active_calls.retain(|c| c.room_id.as_deref() != Some(room_id.as_str()));
                self.emit(SessionEvent::CallEnded { room_id });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::e2ee::MemoryKeyStore;
    use crate::realtime::RealtimeFrame;

    fn session() -> Session {
        Session::new(ApiClient::new("https://example.invalid").unwrap(), "pc-test")
    }

    fn frame(json: &str) -> RealtimeEvent {
        RealtimeEvent::from_frame(RealtimeFrame::parse(json).unwrap())
    }

    #[tokio::test]
    async fn live_messages_land_in_their_store_once() {
        let s = session();
        let mut rx = s.subscribe();
        let json = r#"{"t":"message","message":{"id":"m1","roomId":"r1","userId":"u1","body":"hi","createdAt":5}}"#;
        s.on_realtime_event(frame(json)).await;
        s.on_realtime_event(frame(json)).await;
        assert_eq!(s.messages("r1").len(), 1);
        assert!(matches!(rx.try_recv().unwrap(), SessionEvent::MessageAdded(_)));
        assert!(rx.try_recv().is_err(), "a repeat is not a new message");
        s.on_realtime_event(frame(r#"{"t":"message.deleted","roomId":"r1","id":"m1"}"#)).await;
        // It stays in the transcript as "This message was deleted.", without its text.
        let kept = s.messages("r1");
        assert_eq!(kept.len(), 1);
        assert!(kept[0].deleted_at.is_some() && kept[0].body.is_none());
    }

    #[tokio::test]
    async fn calls_in_progress_are_tracked() {
        let s = session();
        s.on_realtime_event(frame(r#"{"t":"call.active","roomId":"r1","participants":["u1"],"states":{}}"#)).await;
        assert_eq!(s.active_calls().len(), 1);
        s.on_realtime_event(frame(r#"{"t":"call.active","roomId":"r1","participants":[]}"#)).await;
        assert!(s.active_calls().is_empty());
        s.on_realtime_event(frame(r#"{"t":"call.active","roomId":"r2","participants":["u1"]}"#)).await;
        let mut rx = s.subscribe();
        s.on_realtime_event(frame(r#"{"t":"call.end","roomId":"r2"}"#)).await;
        assert!(s.active_calls().is_empty());
        assert_eq!(rx.try_recv().unwrap(), SessionEvent::CallEnded { room_id: "r2".into() });
        s.on_realtime_event(frame(r#"{"t":"call.ring","roomId":"r3","fromUserId":"u9","fromName":"Ann"}"#)).await;
        assert_eq!(rx.try_recv().unwrap(), SessionEvent::IncomingCall { room_id: "r3".into(), from_user_id: "u9".into(), from_name: "Ann".into() });
    }

    #[tokio::test]
    async fn the_call_device_is_the_socket_device() {
        let s = Session::new(ApiClient::new("https://example.invalid").unwrap(), &"d".repeat(100));
        assert_eq!(s.device_id().len(), 64);
        let rt = Realtime::new(s.api().base_url(), Arc::new(|| None), s.device_id(), RealtimeOptions::default());
        assert!(rt.endpoint().as_str().ends_with(&format!("device={}", s.device_id())));
    }

    #[tokio::test]
    async fn an_encrypted_message_this_device_cannot_open_says_so() {
        let s = session();
        s.enable_e2ee(Arc::new(MemoryKeyStore::new("pc")));
        let json = r#"{"t":"message","message":{"id":"m1","roomId":"r1","body":"enc:v2:abc:AAAA:BBBB","createdAt":5}}"#;
        s.on_realtime_event(frame(json)).await;
        let m = &s.messages("r1")[0];
        assert!(m.locked);
        assert_eq!(m.body.as_deref(), Some(LOCKED_TEXT));
        assert_eq!(s.readable("r1", Some("plain")).as_deref(), Some("plain"));
    }

    #[tokio::test]
    async fn presence_updates_members_and_room_removal_forgets_the_chat() {
        let s = session();
        s.on_realtime_event(frame(r#"{"t":"room.updated","room":{"id":"r1","kind":"dm","members":[{"id":"u1","status":"offline"}]}}"#)).await;
        s.on_realtime_event(frame(r#"{"t":"presence","user":{"id":"u1","status":"online","displayName":"Ann"}}"#)).await;
        let room = s.room("r1").unwrap();
        assert_eq!(room.members.as_ref().unwrap()[0].status.as_deref(), Some("online"));
        s.on_realtime_event(frame(r#"{"t":"room.removed","roomId":"r1"}"#)).await;
        assert!(s.room("r1").is_none());
    }
}
