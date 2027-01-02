//! Ties the HTTP and realtime halves together (port of HearthSession.cs): session state, per-room transcripts,
//! event fan-out, end-to-end encryption of what is sent and received, and the reconnect/backfill rule.
//! The UI listens to [`Session::subscribe`] and never talks to the socket directly (though [`Session::realtime`]
//! is there for call signalling).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use tokio::sync::{broadcast, mpsc};

use crate::api::{ApiClient, UploadSource};
use crate::e2ee::{E2ee, E2eeKeyStore};
use crate::error::{Error, Result};
use crate::history;
use crate::message_store::MessageStore;
use crate::reading::{self, MessagePage, PageAt, Reading};
use crate::models::{presence, Attachment, CallState, HearthUser, Message, ReadState, RememberedDevice, Room};
use crate::realtime::{ConnectionState, Realtime, RealtimeEvent, RealtimeOptions};
use crate::sending::{Busy, Change, SendingNotice};
use crate::stickers::StickerService;

/// Shown instead of a message this device cannot open yet.
pub const LOCKED_TEXT: &str = "Encrypted message. This computer cannot read it yet.";

/// The encryption type a session uses.
pub type SessionE2ee = E2ee<ApiClient>;

/// How long to wait before each new try when catching up after a reconnect fails.
const RESYNC_RETRY: [Duration; 4] = [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(60)];

/// What a session reports to the UI, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// The `ready` frame: who I am, who is online, which calls are in progress.
    Ready { me: Option<HearthUser>, online: Vec<HearthUser>, calls: Vec<CallState> },
    /// A message the transcript did not have, as it happens: live or sent by me. Messages read from the
    /// server's history never come this way, see `HistoryLoaded`.
    MessageAdded(Message),
    /// After a dropped connection: this chat's transcript was brought up to date, with `added` messages that
    /// were missed (0 when only edits or deletions could have been). Read it with [`Session::messages`].
    HistoryLoaded { room_id: String, added: usize },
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
    /// Someone is sending or recording something ([`crate::sending::doing`] has the words); `None` when it is over.
    SendingChanged { room_id: String, user_id: String, what: Option<String> },
    Nudged { room_id: String, from_user_id: String, count: u32 },
    /// The server has something to say after a long run of nudges sent from here.
    NudgeSurprise { text: String },
    PinsChanged { room_id: String, pinned: Vec<Message> },
    /// My pinned history changed: the chat's banner may have closed (an empty `room_id` = every chat).
    PinHistoryChanged { room_id: String },
    ReadChanged { room_id: String, user_id: String, at: i64 },
    ConnectionChanged(ConnectionState),
    /// The server handed over to another one. The client reconnects by itself.
    Demoted(String),
    /// The server no longer accepts this session: sign in again.
    SignedOut,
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
    held: Reading,
    open_rooms: HashSet<String>,
    history_loaded: HashSet<String>,
    /// Per chat: nothing sent up to this time is missing from its store. Only the socket and the history move
    /// it on. A message I sent over HTTP does not, because others may have written before it unseen.
    complete_to: HashMap<String, i64>,
    /// Chats that may have missed something since the connection last dropped.
    stale: HashSet<String>,
    /// Counts the drops, so a catch-up that another drop overtook does not count as complete.
    drops: u64,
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
    resync_wanted: AtomicBool,
    realtime_options: RealtimeOptions,
    /// The keys of the calls this computer is in, by chat. Never on disk.
    call_keys: Mutex<HashMap<String, crate::call_key::CallKey>>,
    /// What I am sending, on its way to the server (see [`Session::sending`]).
    sending: OnceLock<mpsc::UnboundedSender<Change>>,
}

/// What it takes to join a call.
#[derive(Clone, Default)]
pub struct CallAccess {
    pub url: String,
    pub token: String,
    /// `None`: this call isn't encrypted.
    pub secret: Option<String>,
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
                resync_wanted: AtomicBool::new(false),
                realtime_options,
                call_keys: Mutex::new(HashMap::new()),
                sending: OnceLock::new(),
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
        self.inner.state.lock().held.shown(room_id).to_vec()
    }

    /// Run something against a chat's transcript (made empty if new).
    pub fn with_store<R>(&self, room_id: &str, f: impl FnOnce(&mut MessageStore) -> R) -> R {
        let mut st = self.inner.state.lock();
        f(st.held.newest(room_id))
    }

    // ---------------------------------------------------------------- lifecycle

    /// Sign in over HTTP, then open the socket and wait for it.
    pub async fn sign_in(&self, username: &str, password: &str, code: Option<&str>) -> Result<HearthUser> {
        let user = self.inner.api.login(username, password, code).await?;
        self.inner.state.lock().me = Some(user.clone());
        self.start_or_keep_trying().await?;
        Ok(user)
    }

    /// Signs in with a stored device token and returns the rotated replacement. The old token is worthless from
    /// here on, so the caller saves the new one before it goes on to [`Session::start_or_keep_trying`].
    pub async fn remember_sign_in(&self, id: &str, token: &str) -> Result<RememberedDevice> {
        let result = self.inner.api.remember_login(id, token).await?;
        self.inner.state.lock().me = result.user.clone();
        Ok(RememberedDevice { id: Some(id.to_string()), token: result.token.clone() })
    }

    /// Opens the realtime channel. One that is slow to open does not undo a sign-in the server accepted: the
    /// channel goes on trying by itself.
    pub async fn start_or_keep_trying(&self) -> Result<()> {
        match self.start().await {
            Err(Error::SignedOut) => Err(Error::SignedOut),
            Err(e) => {
                log::warn!("signed in, but the realtime channel is not open yet: {e}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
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
                        me.connection_dropped();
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

    /// What can be shown of a chat before the server has answered: the messages held here, and the newest one the
    /// chat list knows (the one a notification was about).
    pub fn held(&self, room_id: &str) -> Vec<Message> {
        let mut held = self.messages(room_id);
        if let Some(last) = self.find_room(room_id).and_then(|r| r.last_message) {
            if last.id.is_some() && !held.iter().any(|m| m.id == last.id) {
                held.push(*last);
                held.sort_by_key(|m| m.created_at);
            }
        }
        held
    }

    /// Opens a chat for the UI: subscribes and brings the transcript up to date (the newest page the first time).
    /// Returns the transcript. Marking it read is up to the caller, who knows whether anyone is looking.
    pub async fn open_room(&self, room_id: &str) -> Result<Vec<Message>> {
        self.inner.state.lock().open_rooms.insert(room_id.to_string());
        let subscribe = async {
            if let Some(rt) = self.realtime().filter(|r| r.is_open()) {
                let _ = rt.subscribe_room(room_id).await;
            }
        };
        // someone who was away for long wants the newest messages, not everything in between
        let (_, caught_up) = tokio::join!(subscribe, self.catch_up(room_id, 2));
        caught_up?;
        self.to_newest(room_id);
        Ok(self.messages(room_id))
    }

    pub fn close_room(&self, room_id: &str) {
        let mut st = self.inner.state.lock();
        st.open_rooms.remove(room_id);
        st.held.closed(room_id);
    }

    /// The reader is further back than the newest messages: live ones are kept, but not among those on screen.
    pub fn in_past(&self, room_id: &str) -> bool {
        self.inner.state.lock().held.in_past(room_id)
    }

    /// What is on screen goes back to the first message of the chat.
    pub fn from_start(&self, room_id: &str) -> bool {
        self.inner.state.lock().held.from_start(room_id)
    }

    /// Back to the newest messages, which are held all along.
    pub fn to_newest(&self, room_id: &str) {
        self.inner.state.lock().held.to_newest(room_id);
    }

    /// The reader is at the newest message: what piled up above goes.
    pub fn trim(&self, room_id: &str) {
        self.inner.state.lock().held.trim(room_id, reading::KEEP);
    }

    /// One more than a page: the message it is read from comes along again.
    async fn page(&self, room_id: &str, at: PageAt<'_>) -> Result<MessagePage> {
        let mut page = self.inner.api.message_page(room_id, at, reading::CHUNK + 1).await?;
        for m in page.messages.iter_mut() {
            self.unseal(m);
        }
        Ok(page)
    }

    /// One page older than what is on screen. The newest ones on screen go when there are too many.
    pub async fn load_older(&self, room_id: &str) -> Result<()> {
        let (oldest, from_start) = {
            let st = self.inner.state.lock();
            (st.held.shown(room_id).first().map(|m| m.created_at), st.held.from_start(room_id))
        };
        let Some(oldest) = oldest.filter(|_| !from_start) else { return Ok(()) };
        // times can collide, so the oldest millisecond is asked for again, unless it fills a whole page
        let mut page = self.page(room_id, PageAt::Before(oldest + 1)).await?;
        if page.messages.len() > reading::CHUNK && page.messages.iter().all(|m| m.created_at >= oldest) {
            page = self.page(room_id, PageAt::Before(oldest)).await?;
        }
        let mut st = self.inner.state.lock();
        // the reader went elsewhere meanwhile
        if st.held.shown(room_id).first().map(|m| m.created_at) == Some(oldest) {
            let more = page.older.unwrap_or(page.messages.len() > reading::CHUNK);
            st.held.add_older(room_id, page.messages, more);
        }
        Ok(())
    }

    /// One page newer than what is on screen, when the reader comes back down from the past.
    pub async fn load_newer(&self, room_id: &str) -> Result<()> {
        let newest = {
            let st = self.inner.state.lock();
            st.held.in_past(room_id).then(|| st.held.shown(room_id).last().map(|m| m.created_at)).flatten()
        };
        let Some(newest) = newest else { return Ok(()) };
        let mut page = self.page(room_id, PageAt::After(newest - 1)).await?;
        if page.newer == Some(true) && page.messages.iter().all(|m| m.created_at <= newest) {
            page = self.page(room_id, PageAt::After(newest)).await?;
        }
        let mut st = self.inner.state.lock();
        if st.held.in_past(room_id) && st.held.shown(room_id).last().map(|m| m.created_at) == Some(newest) {
            match page.newer {
                Some(more) => st.held.add_newer(room_id, page.messages, more),
                // an older server can't read forwards: on to the newest messages
                None => st.held.to_newest(room_id),
            }
        }
        Ok(())
    }

    /// Brings the part of the chat around a message on screen. Returns whether it is there now.
    pub async fn go_to(&self, room_id: &str, message_id: &str) -> Result<bool> {
        let here = |s: &Self| s.inner.state.lock().held.shown(room_id).iter().any(|m| m.id_str() == message_id);
        if here(self) {
            return Ok(true);
        }
        if self.with_store(room_id, |s| s.contains(message_id)) {
            self.to_newest(room_id);
            return Ok(true);
        }
        let page = match self.page(room_id, PageAt::Around(message_id)).await {
            Ok(page) => page,
            Err(e) if e.api().is_some_and(|a| a.status == 404) => return Ok(false),
            Err(e) => return Err(e),
        };
        if let (Some(older), Some(newer)) = (page.older, page.newer) {
            self.inner.state.lock().held.go_to(room_id, page.messages, older, newer);
            return Ok(here(self));
        }
        // an older server: back page by page
        for _ in 0..60 {
            if self.from_start(room_id) {
                break;
            }
            self.load_older(room_id).await?;
            if here(self) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Looks through the chat from the newest message back, also where it is not held. `matches` gets each message with its text
    /// readable. Stops at `most` hits or after 10,000 messages.
    pub async fn search(&self, room_id: &str, most: usize, matches: impl Fn(&Message) -> bool) -> Result<Vec<Message>> {
        let mut hits: Vec<Message> = vec![];
        let mut before = None;
        for _ in 0..50 {
            let page = self.inner.api.messages(room_id, before, history::SERVER_PAGE_CAP).await?;
            let short = page.len() < history::SERVER_PAGE_CAP;
            let oldest = page.first().map(|m| m.created_at);
            for mut m in page.into_iter().rev() {
                self.unseal(&mut m);
                if matches(&m) && !hits.iter().any(|h| h.id == m.id) {
                    hits.push(m);
                    if hits.len() >= most {
                        return Ok(hits);
                    }
                }
            }
            if short || oldest == before {
                break;
            }
            before = oldest.map(|o| if before == Some(o + 1) { o } else { o + 1 });
        }
        Ok(hits)
    }

    /// Reads the messages of a chat again that could not be opened when they came in, now that there may be a key for them.
    /// Returns whether there were any.
    pub async fn reopen_locked(&self, room_id: &str) -> Result<bool> {
        let mut locked: Vec<i64> = self.with_store(room_id, |s| s.messages().iter().filter(|m| m.locked).map(|m| m.created_at).collect());
        locked.extend(self.messages(room_id).iter().filter(|m| m.locked).map(|m| m.created_at));
        let (Some(oldest), Some(newest)) = (locked.iter().min().copied(), locked.iter().max().copied()) else { return Ok(false) };
        let from = newest + 1;
        let got = history::catch_up(|before, limit| self.inner.api.messages(room_id, before.or(Some(from)), limit), Some(oldest - 1), 50, 200).await?;
        for mut m in got.messages {
            self.unseal(&mut m);
            // only the ones still locked: anything else here may be newer than what was just fetched
            self.inner.state.lock().held.change(room_id, m.id_str(), |held| {
                if held.locked {
                    *held = m.clone();
                }
            });
        }
        Ok(true)
    }

    /// The connection dropped, or events were lost: every chat may miss messages from here on.
    fn connection_dropped(&self) {
        let mut st = self.inner.state.lock();
        st.drops += 1;
        st.stale = st.history_loaded.clone();
    }

    /// Reads the server's history back to the point where nothing was missing, and merges it. Returns how many
    /// messages were new here.
    async fn catch_up(&self, room_id: &str, pages: usize) -> Result<usize> {
        let (known, drops) = {
            let st = self.inner.state.lock();
            let known = st.history_loaded.contains(room_id).then(|| st.complete_to.get(room_id).copied()).flatten();
            (known, st.drops)
        };
        let got = history::catch_up(|before, limit| self.inner.api.messages(room_id, before, limit), known, reading::CHUNK, pages).await?;
        let mut messages = got.messages;
        for m in messages.iter_mut() {
            self.unseal(m);
        }
        let mut st = self.inner.state.lock();
        if !got.joined {
            // What is held is older than these pages, with a possible hole in between. Scrolling up reads on
            // from the oldest message held, so keeping the older ones would hide the hole for good.
            if let Some(first) = messages.first().map(|m| m.created_at) {
                let on_screen = known.is_some() && st.open_rooms.contains(room_id);
                st.held.broke_off(room_id, first, on_screen);
            }
        }
        let store = st.held.newest(room_id);
        let newest = messages.last().map(|m| m.created_at);
        let mut added = 0;
        for m in messages {
            // an edit or a deletion that came over the socket while this page was on its way is newer
            let outdated = store.find(m.id_str()).is_some_and(|held| {
                (held.deleted_at.is_some() && m.deleted_at.is_none()) || held.edited_at.unwrap_or(0) > m.edited_at.unwrap_or(0)
            });
            if !outdated && store.add_or_update(m) {
                added += 1;
            }
        }
        st.history_loaded.insert(room_id.to_string());
        if st.drops == drops {
            st.stale.remove(room_id);
            let at = st.complete_to.entry(room_id.to_string()).or_insert(0);
            *at = (*at).max(newest.unwrap_or(0));
        }
        Ok(added)
    }

    /// Nothing is queued while the socket is down, so a reconnect re-reads the chat list and brings each open
    /// chat up to date. The other chats follow when they are opened. One chat that fails does not hold up the
    /// rest; the first failure is returned at the end. Returns how many messages were merged.
    pub async fn resync(&self) -> Result<usize> {
        // side by side: the chat someone is looking at must not wait for the list or for the other chats
        let open: Vec<String> = self.inner.state.lock().open_rooms.iter().cloned().collect();
        let chats = futures::future::join_all(open.iter().map(|room_id| async move {
            let caught_up = self.catch_up(room_id, 5).await;
            match &caught_up {
                Ok(added) => self.emit(SessionEvent::HistoryLoaded { room_id: room_id.clone(), added: *added }),
                Err(_) => return caught_up,
            }
            if let Some(rt) = self.realtime().filter(|r| r.is_open()) {
                let _ = rt.subscribe_room(room_id).await;
            }
            caught_up
        }));
        let (list, chats) = tokio::join!(self.refresh_rooms(), chats);
        let mut merged = 0;
        let mut failed = list.err();
        for caught_up in chats {
            match caught_up {
                Ok(added) => merged += added,
                // I was removed from this chat, or it is gone: nothing to fetch, now or later.
                Err(e) if e.api().is_some_and(|a| matches!(a.status, 403 | 404)) => log::info!("resync: a chat is no longer readable: {e}"),
                Err(e) => {
                    failed.get_or_insert(e);
                }
            }
        }
        match failed {
            Some(e) => Err(e),
            None => Ok(merged),
        }
    }

    /// Resyncs in the background, again when the connection drops meanwhile, and a few times more when it fails.
    fn spawn_resync(&self) {
        // Keys handed out while this computer was away are fetched, and devices waiting for one are let in.
        if let Some(e) = self.e2ee() {
            tokio::spawn(async move {
                if let Err(err) = e.init(false).await {
                    log::warn!("encryption check-in failed: {err}");
                }
            });
        }
        self.inner.resync_wanted.store(true, Ordering::SeqCst);
        if self.inner.resyncing.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let mut failures = 0;
            loop {
                while me.inner.resync_wanted.swap(false, Ordering::SeqCst) {
                    match me.resync().await {
                        Ok(n) => {
                            failures = 0;
                            me.emit(SessionEvent::Resynced(n));
                        }
                        Err(e) => {
                            me.emit(SessionEvent::Faulted(e.to_string()));
                            // while the socket is down the next reconnect asks again
                            if let Some(wait) = RESYNC_RETRY.get(failures).filter(|_| me.realtime().is_some_and(|r| r.is_open())) {
                                failures += 1;
                                tokio::time::sleep(*wait).await;
                                me.inner.resync_wanted.store(true, Ordering::SeqCst);
                            }
                        }
                    }
                }
                me.inner.resyncing.store(false, Ordering::SeqCst);
                // asked for between the last look and letting go
                if !me.inner.resync_wanted.load(Ordering::SeqCst) || me.inner.resyncing.swap(true, Ordering::SeqCst) {
                    break;
                }
            }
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
            self.note_last_message(&message);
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
        self.inner.state.lock().held.change(room_id, message_id, |held| *held = message.clone());
        Ok(message)
    }

    /// Sends a file. In an encrypted chat the bytes are sealed first, so the server only stores ciphertext.
    pub async fn send_file(&self, room_id: &str, content: impl Into<UploadSource>, file_name: &str, mime: &str, caption: Option<&str>) -> Result<Message> {
        self.send_file_with(room_id, content, file_name, mime, caption, &|_, _| {}).await
    }

    /// The same, telling `progress` how far a big file has come.
    pub async fn send_file_with(
        &self,
        room_id: &str,
        content: impl Into<UploadSource>,
        file_name: &str,
        mime: &str,
        caption: Option<&str>,
        progress: crate::uploads::Progress<'_>,
    ) -> Result<Message> {
        let room = self.find_room(room_id);
        let mut message = if !room.map(|r| r.encrypted).unwrap_or(false) {
            self.inner.api.upload_attachment(room_id, content, file_name, mime, caption, false, None, progress).await?
        } else {
            let e = self.e2ee().filter(|e| e.ready()).ok_or_else(Self::not_ready)?;
            let content = content.into();
            if content.size().await? > crate::uploads::SEALED_MAX {
                return Err(Error::InvalidOperation("files in an encrypted chat can be up to 200 MB".into()));
            }
            let data = content.read_all().await?;
            let (sealed, envelope) = e.seal_file(room_id, &data, Some(mime).filter(|m| !m.is_empty()))?;
            // A caption in an encrypted chat is sealed like any message text.
            let caption = match caption {
                Some(c) => Some(e.encrypt_text(room_id, c)?),
                None => None,
            };
            self.inner
                .api
                .upload_attachment(room_id, sealed, file_name, "application/octet-stream", caption.as_deref(), true, Some(&envelope), progress)
                .await?
        };
        self.unseal(&mut message);
        if self.with_store(room_id, |s| s.add_or_update(message.clone())) {
            self.note_last_message(&message);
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

    /// Tells the others in a chat what is on its way to them ([`crate::sending::kind_of`]), until the answer is dropped.
    pub fn sending(&self, room_id: &str, what: &'static str) -> SendingNotice {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let tell = self.inner.sending.get_or_init(|| {
            let (tx, rx) = mpsc::unbounded_channel();
            tokio::spawn(Self::say_sending(Arc::downgrade(&self.inner), rx));
            tx
        });
        let notice = SendingNotice { room: room_id.into(), id: NEXT.fetch_add(1, Ordering::Relaxed), tell: tell.clone() };
        let _ = tell.send(Change::Start(notice.room.clone(), notice.id, what));
        notice
    }

    /// One after the other, so the end of one file never overtakes the start of the next.
    async fn say_sending(inner: std::sync::Weak<Inner>, mut changes: mpsc::UnboundedReceiver<Change>) {
        let mut busy = Busy::default();
        loop {
            let all = busy.all();
            let say: Vec<(String, Option<&str>)> = tokio::select! {
                change = changes.recv() => match change {
                    Some(Change::Start(room, id, what)) => {
                        busy.start(&room, id, what);
                        vec![(room, Some(what))]
                    }
                    Some(Change::End(room, id)) => {
                        let left = busy.end(&room, id);
                        vec![(room, left)]
                    }
                    None => return,
                },
                _ = tokio::time::sleep(crate::sending::REPEAT), if !all.is_empty() => all.into_iter().map(|(room, what)| (room, Some(what))).collect(),
            };
            let Some(rt) = inner.upgrade().and_then(|i| i.realtime.lock().clone()) else { continue };
            for (room, what) in say {
                let _ = rt.set_sending(&room, what).await;
            }
        }
    }

    /// Over the open channel, so any number a second costs next to nothing; the ordinary request only while the channel is down.
    pub async fn nudge(&self, room_id: &str) -> Result<()> {
        if let Some(rt) = self.realtime() {
            if rt.send_nudge(room_id).await.is_ok() {
                return Ok(());
            }
        }
        self.api().nudge(room_id).await
    }

    fn require_realtime(&self) -> Result<Realtime> {
        self.realtime().ok_or_else(|| Error::InvalidOperation("realtime channel is not started".into()))
    }
    /// Everything needed to join a chat's call: where, with what token, and the secret its media is sealed with. The
    /// server says how the call is encrypted; without a key it asks for, this computer stays out rather than send in
    /// the clear.
    pub async fn call_access(&self, room_id: &str) -> Result<CallAccess> {
        let e2ee = self.e2ee();
        let mine = match &e2ee {
            Some(e) => Some((e.device_id(), crate::e2ee::b64(&e.public_key()?))),
            None => None,
        };
        let t = self.inner.api.call_token(room_id, &self.inner.device_id, mine.as_ref().map(|(d, k)| (d.as_str(), k.as_str()))).await?;
        // Without a word (a server from before call keys) only encrypted chats have encrypted calls. Those stay encrypted
        // whatever the server says.
        let sealed_chat = self.find_room(room_id).map(|r| r.encrypted).unwrap_or(false);
        let mode = match t.encryption.as_ref().map(|e| e.mode.as_str()).unwrap_or("none") {
            "none" if sealed_chat => "chat",
            m => m,
        };
        let secret = match mode {
            "none" => None,
            "chat" => Some(self.chat_call_secret(room_id)?),
            "call" => {
                let e2ee = e2ee.ok_or_else(|| Error::Crypto("This call is encrypted, and this computer has no key yet.".into()))?;
                let held = self.inner.call_keys.lock().get(room_id).cloned();
                let key = crate::call_key::obtain(&self.inner.api, &e2ee, room_id, t.encryption.clone().unwrap_or_default(), held).await?;
                let secret = key.secret();
                self.inner.call_keys.lock().insert(room_id.to_string(), key);
                Some(secret)
            }
            other => return Err(Error::Crypto(format!("This call is encrypted in a way this version doesn't know ({other}). Update Hearth to join."))),
        };
        Ok(CallAccess { url: t.url.unwrap_or_default(), token: t.token.unwrap_or_default(), secret })
    }

    /// The secret made from the chat's own key. All clients use it in base64 text, so their frame keys come out the same.
    fn chat_call_secret(&self, room_id: &str) -> Result<String> {
        match self.e2ee().and_then(|e| e.media_key(room_id)) {
            Some(k) => Ok(crate::e2ee::b64(&k)),
            None => Err(Error::Crypto("This call is end-to-end encrypted, and this device does not have the chat's key yet.".into())),
        }
    }

    /// Someone joining a call this computer is in needs its key.
    fn hand_call_key(&self, room_id: String, key_id: String, to: crate::call_key::KeyDevice) {
        let Some(key) = self.inner.call_keys.lock().get(&room_id).filter(|k| k.id == key_id).cloned() else { return };
        let Some(e2ee) = self.e2ee() else { return };
        let api = self.inner.api.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::call_key::hand_over(&api, &e2ee.device_id(), &room_id, &key, &to).await {
                log::warn!("call: could not hand over the call's key: {e}");
            }
        });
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
        self.inner.call_keys.lock().remove(room_id);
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
            RealtimeEvent::StateChanged(s) => {
                if s != ConnectionState::Open {
                    self.connection_dropped();
                }
                self.emit(SessionEvent::ConnectionChanged(s))
            }
            RealtimeEvent::Opened => {}
            RealtimeEvent::Reopened { .. } => self.spawn_resync(),
            RealtimeEvent::Demoted { reason } => self.emit(SessionEvent::Demoted(reason)),
            RealtimeEvent::SignedOut => self.emit(SessionEvent::SignedOut),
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
                {
                    let mut st = self.inner.state.lock();
                    if !st.stale.contains(&room) {
                        if let Some(at) = st.complete_to.get_mut(&room) {
                            *at = (*at).max(m.created_at);
                        }
                    }
                }
                let added = {
                    let mut st = self.inner.state.lock();
                    let added = st.held.newest(&room).add_or_update(m.clone());
                    // a chat nobody has open does not pile up
                    if !st.open_rooms.contains(&room) {
                        st.held.trim(&room, reading::CHUNK);
                    }
                    added
                };
                if added {
                    self.note_last_message(&m);
                    self.emit(SessionEvent::MessageAdded(m));
                }
            }
            RealtimeEvent::MessageUpdated(Some(mut m)) => {
                self.unseal(&mut m);
                let room = opt(&m.room_id);
                // one that is not held is not added: it would sit alone, with a hole between it and the rest
                self.inner.state.lock().held.change(&room, m.id_str(), |held| *held = m.clone());
                {
                    // the chat list shows the newest message: an edit changes that line too
                    let mut st = self.inner.state.lock();
                    if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room.as_str())) {
                        if r.last_message.as_ref().is_some_and(|lm| lm.id == m.id) {
                            r.last_message = Some(Box::new(m.clone()));
                        }
                    }
                }
                self.emit(SessionEvent::MessageUpdated(m));
            }
            RealtimeEvent::MessageDeleted { room_id: Some(room_id), id: Some(id) } if !room_id.is_empty() && !id.is_empty() => {
                // Deleted messages stay in the transcript as "This message was deleted." (as on Android).
                let now = chrono::Utc::now().timestamp_millis();
                let kept = self.inner.state.lock().held.change(&room_id, &id, |m| {
                    m.deleted_at = Some(now);
                    m.body = None;
                    m.attachments = None;
                    m.reactions = None;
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
                    let mine = st.me.as_ref().is_some_and(|m| m.id.as_deref() == Some(user_id.as_str()));
                    if let Some(r) = st.rooms.iter_mut().find(|r| r.id.as_deref() == Some(room_id.as_str())) {
                        let reads = r.reads.get_or_insert_with(Vec::new);
                        match reads.iter_mut().find(|x| x.user_id.as_deref() == Some(user_id.as_str())) {
                            Some(x) => x.last_read_at = x.last_read_at.max(at),
                            None => reads.push(ReadState { user_id: Some(user_id.clone()), last_read_at: at }),
                        }
                        // read on another device: nothing waits here either, unless something came since
                        if mine && r.last_message.as_ref().is_none_or(|m| m.created_at <= at) {
                            r.unread = 0;
                        }
                    }
                }
                self.emit(SessionEvent::ReadChanged { room_id, user_id, at })
            }
            RealtimeEvent::Typing { room_id, user_id, typing } => {
                self.emit(SessionEvent::TypingChanged { room_id: opt(&room_id), user_id: opt(&user_id), typing: typing.unwrap_or(false) })
            }
            RealtimeEvent::Sending { room_id, user_id, what } => self.emit(SessionEvent::SendingChanged { room_id: opt(&room_id), user_id: opt(&user_id), what }),
            RealtimeEvent::Nudge { room_id, user_id, count } => self.emit(SessionEvent::Nudged { room_id: opt(&room_id), from_user_id: opt(&user_id), count }),
            RealtimeEvent::NudgeSurprise { text } => {
                if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
                    self.emit(SessionEvent::NudgeSurprise { text: text.chars().take(300).collect() });
                }
            }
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
                    st.held.forget(&room_id);
                    st.open_rooms.remove(&room_id);
                    st.history_loaded.remove(&room_id);
                    st.complete_to.remove(&room_id);
                    st.stale.remove(&room_id);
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
                    st.online.retain(|u| u.id != user.id);
                    if user.status.as_deref().is_some_and(|s| s != presence::OFFLINE) {
                        st.online.push(user.clone());
                    }
                    for room in st.rooms.iter_mut() {
                        for m in room.members.iter_mut().flatten() {
                            if m.id.is_some() && m.id == user.id {
                                m.status = user.status.clone();
                                m.status_message = user.status_message.clone();
                                m.display_name = user.display_name.clone();
                                m.avatar = user.avatar.clone();
                                m.wallpaper = user.wallpaper.clone();
                                m.voice_notes_off_since = user.voice_notes_off_since;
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
            RealtimeEvent::CallKeyWant { room_id: Some(room_id), key_id: Some(key_id), device: Some(id), public_key: Some(public_key) } => {
                self.hand_call_key(room_id, key_id, crate::call_key::KeyDevice { id, public_key });
            }
            RealtimeEvent::CallEnd { room_id: Some(room_id) } if !room_id.is_empty() => {
                self.inner.state.lock().active_calls.retain(|c| c.room_id.as_deref() != Some(room_id.as_str()));
                self.inner.call_keys.lock().remove(&room_id);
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
        assert!(rt.endpoint().as_str().ends_with(&format!("device={}&callKeys=1", s.device_id())));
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
        assert_eq!(s.online().len(), 1);
        s.on_realtime_event(frame(r#"{"t":"presence","user":{"id":"u1","status":"busy"}}"#)).await;
        assert_eq!(s.online().iter().map(|u| u.status.as_deref()).collect::<Vec<_>>(), [Some("busy")]);
        s.on_realtime_event(frame(r#"{"t":"presence","user":{"id":"u1","status":"offline"}}"#)).await;
        assert!(s.online().is_empty());
        s.on_realtime_event(frame(r#"{"t":"room.removed","roomId":"r1"}"#)).await;
        assert!(s.room("r1").is_none());
    }

    #[tokio::test]
    async fn reading_on_another_device_clears_the_count() {
        let s = session();
        s.on_realtime_event(frame(r#"{"t":"ready","me":{"id":"me"},"online":[],"calls":[]}"#)).await;
        s.on_realtime_event(frame(r#"{"t":"room.updated","room":{"id":"r1","kind":"dm","members":[]}}"#)).await;
        s.on_realtime_event(frame(r#"{"t":"message","message":{"id":"m1","roomId":"r1","userId":"ann","body":"hi","createdAt":50}}"#)).await;
        assert_eq!(s.room("r1").unwrap().unread, 1);
        s.on_realtime_event(frame(r#"{"t":"read","roomId":"r1","userId":"ann","at":60}"#)).await;
        s.on_realtime_event(frame(r#"{"t":"read","roomId":"r1","userId":"me","at":40}"#)).await;
        assert_eq!(s.room("r1").unwrap().unread, 1, "someone else's mark, and one from before the message");
        s.on_realtime_event(frame(r#"{"t":"read","roomId":"r1","userId":"me","at":60}"#)).await;
        assert_eq!(s.room("r1").unwrap().unread, 0);
    }

    /// A server that answers the chat list and one chat's history, with as many messages as `total` says.
    /// Message n is sent at time n * 10. `gone` is a chat I am not in.
    async fn history_server(total: Arc<std::sync::atomic::AtomicI64>) -> Session {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let total = total.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
                    let query = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).and_then(|v| v.parse::<i64>().ok());
                    let (status, body) = if path.contains("/rooms/gone/messages") {
                        ("403 Forbidden", r#"{"error":"not a member"}"#.to_string())
                    } else if path.contains("/messages") {
                        let (all, limit) = (total.load(Ordering::SeqCst), query("limit").unwrap_or(50));
                        let around = path.split("around=m").nth(1).and_then(|v| v.parse::<i64>().ok());
                        let (first, last) = if let Some(a) = query("after") {
                            (a / 10 + 1, (a / 10 + limit).min(all))
                        } else if let Some(m) = around {
                            ((m - 24).max(1), (m + 25).min(all))
                        } else {
                            let last = all.min(query("before").map_or(i64::MAX, |b| (b - 1) / 10));
                            ((last - limit + 1).max(1), last)
                        };
                        // an older server only knows the way back
                        let sides = if query("after").is_some() || around.is_some() { format!(r#","older":{},"newer":{}"#, first > 1, last < all) } else { String::new() };
                        let list: Vec<String> = (first..=last).map(|i| format!(r#"{{"id":"m{i}","roomId":"r1","userId":"u1","body":"{i}","createdAt":{}}}"#, i * 10)).collect();
                        ("200 OK", format!(r#"{{"messages":[{}]{sides}}}"#, list.join(",")))
                    } else {
                        ("200 OK", r#"{"rooms":[]}"#.to_string())
                    };
                    let _ = sock.write_all(format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                });
            }
        });
        Session::new(ApiClient::new(&format!("http://127.0.0.1:{port}")).unwrap(), "pc-test")
    }

    fn live(n: i64) -> RealtimeEvent {
        frame(&format!(r#"{{"t":"message","message":{{"id":"m{n}","roomId":"r1","userId":"u1","body":"{n}","createdAt":{}}}}}"#, n * 10))
    }

    fn numbers(s: &Session) -> Vec<i64> {
        s.messages("r1").iter().map(|m| m.created_at / 10).collect()
    }

    #[tokio::test]
    async fn a_new_message_after_an_outage_does_not_hide_the_missed_ones() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(60));
        let s = history_server(total.clone()).await;
        let mut rx = s.subscribe();
        s.open_room("r1").await.unwrap();
        assert_eq!(numbers(&s), (11..=60).collect::<Vec<_>>());
        assert!(!std::iter::from_fn(|| rx.try_recv().ok()).any(|e| matches!(e, SessionEvent::MessageAdded(_))), "history is not news");

        s.on_realtime_event(live(61)).await;
        s.on_realtime_event(RealtimeEvent::StateChanged(ConnectionState::Reconnecting)).await;
        // 62 to 199 are missed, then 200 arrives live before the catch-up
        total.store(200, Ordering::SeqCst);
        s.on_realtime_event(live(200)).await;
        assert_eq!(s.resync().await.unwrap(), 138);
        assert_eq!(numbers(&s), (11..=200).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn my_own_message_sent_while_offline_does_not_hide_the_missed_ones() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(60));
        let s = history_server(total.clone()).await;
        s.open_room("r1").await.unwrap();
        // sent over HTTP on a socket that is already dead, before anyone noticed
        s.with_store("r1", |st| st.add_or_update(Message { id: Some("m90".into()), room_id: Some("r1".into()), created_at: 900, ..Default::default() }));
        s.on_realtime_event(RealtimeEvent::StateChanged(ConnectionState::Reconnecting)).await;
        total.store(95, Ordering::SeqCst);
        s.resync().await.unwrap();
        assert_eq!(numbers(&s), (11..=95).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn a_closed_chat_catches_up_when_it_is_opened_again() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(60));
        let s = history_server(total.clone()).await;
        s.open_room("r1").await.unwrap();
        s.close_room("r1");
        s.on_realtime_event(RealtimeEvent::StateChanged(ConnectionState::Reconnecting)).await;
        total.store(150, Ordering::SeqCst);
        s.on_realtime_event(live(150)).await;
        s.resync().await.unwrap();
        s.open_room("r1").await.unwrap();
        // 11 went when 150 came: a closed chat keeps its newest few
        assert_eq!(numbers(&s), (12..=150).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn a_live_message_before_the_first_open_leaves_no_hole() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(5));
        let s = history_server(total.clone()).await;
        s.on_realtime_event(live(5)).await;
        total.store(100, Ordering::SeqCst);
        s.open_room("r1").await.unwrap();
        assert_eq!(numbers(&s), (51..=100).collect::<Vec<_>>());
        s.load_older("r1").await.unwrap();
        assert_eq!(numbers(&s), (1..=100).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn a_long_chat_is_held_in_part_and_read_in_both_directions() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(1000));
        let s = history_server(total.clone()).await;
        s.open_room("r1").await.unwrap();
        for _ in 0..30 {
            s.load_older("r1").await.unwrap();
            assert!(s.messages("r1").len() <= reading::KEEP);
        }
        assert_eq!(numbers(&s), (1..=200).collect::<Vec<_>>());
        assert!(s.in_past("r1") && s.from_start("r1"));
        // one that comes now waits at the end
        total.store(1001, Ordering::SeqCst);
        s.on_realtime_event(live(1001)).await;
        assert_eq!(numbers(&s), (1..=200).collect::<Vec<_>>());
        for _ in 0..30 {
            s.load_newer("r1").await.unwrap();
        }
        assert!(!s.in_past("r1"));
        assert_eq!(numbers(&s), (802..=1001).collect::<Vec<_>>());

        assert!(s.go_to("r1", "m300").await.unwrap());
        assert_eq!(numbers(&s), (276..=325).collect::<Vec<_>>());
        s.to_newest("r1");
        assert_eq!(numbers(&s).last(), Some(&1001));
        assert!(s.go_to("r1", "m300").await.unwrap());
        s.close_room("r1");
        assert_eq!(numbers(&s), (952..=1001).collect::<Vec<_>>());

        let hits = s.search("r1", 100, |m| m.body.as_deref().is_some_and(|b| b.ends_with("77"))).await.unwrap();
        assert_eq!(hits.iter().map(|m| m.created_at / 10).collect::<Vec<_>>(), [977, 877, 777, 677, 577, 477, 377, 277, 177, 77]);
    }

    #[tokio::test]
    async fn a_reaction_to_an_old_message_leaves_no_hole() {
        let s = history_server(Arc::new(std::sync::atomic::AtomicI64::new(1000))).await;
        s.open_room("r1").await.unwrap();
        s.on_realtime_event(frame(r#"{"t":"message.updated","message":{"id":"m3","roomId":"r1","userId":"u1","body":"3","createdAt":30}}"#)).await;
        assert_eq!(numbers(&s), (951..=1000).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn a_chat_shows_the_notified_message_before_the_server_answers() {
        let s = history_server(Arc::new(std::sync::atomic::AtomicI64::new(5))).await;
        let held = |s: &Session| s.held("r1").iter().map(|m| m.created_at / 10).collect::<Vec<_>>();
        assert!(held(&s).is_empty());
        // only the chat list knows it
        let last = Message { id: Some("m5".into()), created_at: 50, ..Default::default() };
        s.inner.state.lock().rooms = vec![Room { id: Some("r1".into()), last_message: Some(Box::new(last)), ..Default::default() }];
        assert_eq!(held(&s), [5]);
        // and once it came in live it is not there twice
        s.on_realtime_event(live(4)).await;
        s.on_realtime_event(live(5)).await;
        assert_eq!(held(&s), [4, 5]);
    }

    #[tokio::test]
    async fn a_chat_i_was_removed_from_does_not_stop_the_others() {
        let total = Arc::new(std::sync::atomic::AtomicI64::new(60));
        let s = history_server(total.clone()).await;
        s.open_room("r1").await.unwrap();
        assert!(s.open_room("gone").await.is_err());
        s.on_realtime_event(RealtimeEvent::StateChanged(ConnectionState::Reconnecting)).await;
        total.store(70, Ordering::SeqCst);
        assert_eq!(s.resync().await.unwrap(), 10);
    }
}
