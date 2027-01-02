//! One conversation window per chat (1:1 or group).
use crate::app::{friendly, ui, App};
use crate::pictures::{letter, name_colour};
use crate::*;
use chrono::{Local, TimeZone};
use hearth_core::models::{Attachment as CoreAttachment, MediaItem, Message, Room};
use hearth_core::reading::{CHUNK, KEEP};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

/// Someone's newest nudge line: when, how many it counts, and its text in `extra_lines`.
struct NudgeLine {
    at: i64,
    count: u32,
    text: String,
}

/// Returns the text of the line this one takes the place of, if any.
fn add_nudge(lines: &mut Vec<(i64, String)>, nudges: &mut HashMap<String, NudgeLine>, from: &str, name: &str, now: i64, n: u32) -> Option<String> {
    const MERGE_MS: i64 = 60_000;
    let mut old = None;
    let count = match nudges.get(from) {
        Some(last) if now - last.at < MERGE_MS => {
            lines.retain(|(at, text)| !(*at == last.at && *text == last.text));
            old = Some(last.text.clone());
            last.count.saturating_add(n)
        }
        _ => n,
    };
    let text = if count > 1 { format!("{name} sent a nudge \u{00D7}{count}") } else { format!("{name} sent a nudge") };
    lines.push((now, text.clone()));
    nudges.insert(from.to_string(), NudgeLine { at: now, count, text });
    old
}

/// Shows `new` as the newest line of the transcript, in place of `old`, without building the rest again: cheap enough for every nudge. False when
/// `old` isn't among the lines after the last message.
fn renew_line(model: &VecModel<Msg>, ids: &mut Vec<Option<String>>, old: Option<&str>, new: &str) -> bool {
    let rows = model.row_count();
    let Some(old) = old else {
        model.push(Msg { kind: "system".into(), body: new.into(), ..Default::default() });
        ids.push(None);
        return true;
    };
    let tail = (0..rows).rev().map_while(|i| model.row_data(i).filter(|m| m.kind == "system").map(|m| (i, m)));
    let Some(at) = tail.into_iter().find(|(_, m)| m.body == old).map(|(i, _)| i) else { return false };
    for i in at..rows - 1 {
        if let Some(next) = model.row_data(i + 1) {
            model.set_row_data(i, next);
        }
    }
    model.set_row_data(rows - 1, Msg { kind: "system".into(), body: new.into(), ..Default::default() });
    true
}

/// My own nudges are shown when I click. The server sends them back to me too, along with the ones I send from other devices: this tells them apart.
#[derive(Default)]
struct OwnNudges {
    waiting: Cell<u32>,
    last: Cell<Option<Instant>>,
}

impl OwnNudges {
    fn clicked(&self, now: Instant) {
        self.waiting.set(self.waiting.get() + 1);
        self.last.set(Some(now));
    }

    /// `n` came back: how many of them are not shown yet.
    fn came_back(&self, n: u32, now: Instant) -> u32 {
        // some never come back (the connection dropped): don't hold that against a later one
        if self.last.get().is_none_or(|at| now.saturating_duration_since(at) > std::time::Duration::from_secs(10)) {
            self.waiting.set(0);
        }
        let mine = n.min(self.waiting.get());
        self.waiting.set(self.waiting.get() - mine);
        n - mine
    }
}

pub struct Conv {
    /// Run for as long as the chat is open.
    timers: RefCell<Vec<slint::Timer>>,
    pub win: ConversationWindow,
    pub room_id: String,
    /// what the emoji/sticker/GIF drawer shows
    pub grid: RefCell<crate::emoji::Grid>,
    model: Rc<VecModel<Msg>>,
    /// The message behind each transcript row (None for day lines and system lines).
    row_ids: RefCell<Vec<Option<String>>>,
    messages: RefCell<Vec<Message>>,
    extra_lines: RefCell<Vec<(i64, String)>>,
    /// Everyone's newest nudge line, as on Android (NudgeNotes.kt).
    nudges: RefCell<HashMap<String, NudgeLine>>,
    own_nudges: OwnNudges,
    /// When someone was last seen typing here, for the typing sound.
    typing_heard: Cell<Option<Instant>>,
    reply_to: RefCell<Option<String>>,
    editing: RefCell<Option<String>>,
    typing_sent: Cell<Option<Instant>>,
    typers: RefCell<HashMap<String, Instant>>,
    search: RefCell<String>,
    pinned: RefCell<Vec<Message>>,
    list_targets: RefCell<Vec<String>>,
    /// Counts the searches, so a slow one that was typed over does not show up late.
    searches: Cell<u64>,
    /// voice notes and sound files in this chat: attachment id -> (size, mime), for their length before they play
    voice_info: RefCell<HashMap<String, (i64, String)>>,
    voice_seen: RefCell<crate::voice::PlayState>,
    recorder: RefCell<Option<crate::voice::Recorder>>,
    /// The others see "is recording a voice note" for as long as this is here.
    recording_seen: RefCell<Option<hearth_core::sending::SendingNotice>>,
    rec_levels: RefCell<Vec<f32>>,
    /// messages picked with a click (Android's tap-to-select)
    picked: RefCell<Vec<String>>,
    /// the message to bring into view and mark for a moment (Show original, pinned Show, a search hit)
    jump_to: RefCell<Option<String>>,
    /// the pin put away with ×
    /// a group's people, for @mentions (empty in a one-to-one chat), and their rows for the @ list
    people: RefCell<Vec<crate::mentions::Person>>,
    people_rows: RefCell<Vec<Member>>,
    /// the @ being typed and the people offered for it
    mention: RefCell<Option<(crate::mentions::Trigger, usize, Vec<crate::mentions::Person>)>>,
    search_hit_ids: RefCell<Vec<String>>,
}

/// Fills a voice note's or sound file's play state: playing/loading, how far, the time line and the speed.
fn voice_fields(att: &mut Attachment, info: &HashMap<String, (i64, String)>, st: &crate::voice::PlayState) {
    let key = att.key.to_string();
    let this = st.id == key && !key.is_empty();
    let speed = if this { st.speed } else { 1.0 };
    att.speed = format!("{}×", if speed == 1.0 { "1".to_string() } else { format!("{speed}") }).into();
    att.playing = this && st.playing;
    att.busy = this && st.loading;
    att.fraction = if this && st.dur > 0.0 { (st.pos / st.dur).clamp(0.0, 1.0) } else { 0.0 };
    let (size, mime) = info.get(&key).cloned().unwrap_or_default();
    let guess = if att.kind == "voice" { crate::voice::guess_secs(size, &mime) } else { 0.0 };
    att.detail = if this && st.failed {
        "Could not play".into()
    } else if this && st.dur > 0.0 {
        format!("{} / {}", crate::voice::clock(st.pos), crate::voice::clock(st.dur)).into()
    } else if guess > 0.0 {
        crate::voice::clock(guess).into()
    } else if att.kind == "audio" {
        size_text(size).into()
    } else {
        "Voice message".into()
    };
}

fn time_of(ms: i64) -> chrono::DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now)
}

fn day_line(ms: i64) -> String {
    let d = time_of(ms).date_naive();
    let today = Local::now().date_naive();
    if d == today {
        "Today".into()
    } else if Some(d) == today.pred_opt() {
        "Yesterday".into()
    } else {
        use chrono::Datelike;
        if d.year() == today.year() { time_of(ms).format("%A, %-d %B").to_string() } else { time_of(ms).format("%-d %b %Y").to_string() }
    }
}

/// The fold state of the Offline heading in group member lists, kept with the contact list's folded sections.
pub const GROUP_OFFLINE: &str = "group:Offline";

fn kind_of(a: &CoreAttachment) -> &'static str {
    use crate::media::Kind;
    match crate::media::kind(a) {
        Kind::Photo => "image",
        Kind::Gif => "gif",
        Kind::Sticker => "sticker",
        Kind::Video => "video",
        Kind::Voice => "voice",
        Kind::Audio => "audio",
        Kind::Pdf | Kind::Text | Kind::File => "file",
    }
}

pub fn size_text(n: i64) -> String {
    let n = n as f64;
    if n >= 1_048_576.0 {
        format!("{:.1} MB", n / 1_048_576.0)
    } else if n >= 1024.0 {
        format!("{:.0} KB", n / 1024.0)
    } else {
        format!("{} B", n as i64)
    }
}

impl Conv {
    pub fn open(app: &Rc<App>, room_id: &str) -> anyhow::Result<Rc<Conv>> {
        let win = ConversationWindow::new()?;
        let model = Rc::new(VecModel::<Msg>::default());
        win.set_messages(ModelRc::from(model.clone()));
        win.set_room_id(room_id.into());
        let c = Rc::new(Conv {
            timers: Default::default(),
            win,
            room_id: room_id.to_string(),
            grid: Default::default(),
            model,
            row_ids: RefCell::new(vec![]),
            messages: RefCell::new(vec![]),
            extra_lines: RefCell::new(vec![]),
            nudges: RefCell::new(HashMap::new()),
            own_nudges: OwnNudges::default(),
            typing_heard: Cell::new(None),
            reply_to: RefCell::new(None),
            editing: RefCell::new(None),
            typing_sent: Cell::new(None),
            typers: RefCell::new(HashMap::new()),
            search: RefCell::new(String::new()),
            pinned: RefCell::new(vec![]),
            list_targets: RefCell::new(vec![]),
            searches: Cell::new(0),
            voice_info: RefCell::new(HashMap::new()),
            voice_seen: RefCell::new(Default::default()),
            recorder: RefCell::new(None),
            recording_seen: RefCell::new(None),
            rec_levels: RefCell::new(vec![]),
            picked: RefCell::new(vec![]),
            jump_to: RefCell::new(None),
            people: RefCell::new(Vec::new()),
            people_rows: RefCell::new(Vec::new()),
            mention: RefCell::new(None),
            search_hit_ids: RefCell::new(vec![]),
        });
        c.wire(app);
        c.refresh_header(app);
        c.show_quick_reactions(app);
        c.call_changed(app);
        crate::front::raise(&c.win);
        c.reload(app);
        // the typing line fades by itself
        let w = Rc::downgrade(&c);
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(2), move || {
            if let Some(c) = w.upgrade() {
                let stale = c.typers.borrow().values().any(|t| t.elapsed().as_secs() > 6);
                if stale {
                    c.typers.borrow_mut().retain(|_, t| t.elapsed().as_secs() <= 6);
                    let room = c.room_id.clone();
                    ui(move |app| {
                        if let Some(c) = app.convs.borrow().get(&room) {
                            c.update_typing_line(app);
                        }
                    });
                }
            }
        });
        c.timers.borrow_mut().push(t);
        let w = Rc::downgrade(&c);
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
            if let Some(c) = w.upgrade() {
                c.voice_tick();
            }
        });
        c.timers.borrow_mut().push(t);
        // animated stickers and GIFs follow this clock
        let w = Rc::downgrade(&c);
        let start = std::time::Instant::now();
        let t = slint::Timer::default();
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(40), move || {
            if let Some(c) = w.upgrade() {
                c.win.global::<crate::Anim>().set_clock(start.elapsed().as_millis() as i32);
            }
        });
        c.timers.borrow_mut().push(t);
        Ok(c)
    }

    fn session(&self, app: &App) -> Option<hearth_core::session::Session> {
        app.session()
    }

    fn room(&self, app: &App) -> Option<Room> {
        app.session()?.room(&self.room_id)
    }

    fn wire(self: &Rc<Self>, app: &Rc<App>) {
        let w = Rc::downgrade(self);
        let a = Rc::downgrade(app);
        macro_rules! on {
            ($method:ident, |$c:ident, $app:ident $(, $arg:ident)*| $body:expr) => {{
                let w = w.clone();
                let a = a.clone();
                self.win.$method(move |$($arg),*| {
                    if let (Some($c), Some($app)) = (w.upgrade(), a.upgrade()) {
                        $body
                    }
                });
            }};
        }
        on!(on_send, |c, app, text| c.send(&app, text.to_string()));
        on!(on_typing, |c, app| c.typed(&app));
        on!(on_call, |c, app| c.start_call(&app));
        on!(on_join_call, |c, app| crate::calls::join(&app, &c.room_id, false));
        on!(on_shared, |c, app| c.show_shared(&app));
        on!(on_pins, |c, app| c.show_pins(&app));
        on!(on_invite, |c, app| c.show_invite(&app));
        on!(on_search, |c, app, t| {
            *c.search.borrow_mut() = t.to_string();
            c.find(&app);
        });
        on!(on_search_picked, |c, app, i| {
            let id = c.search_hit_ids.borrow().get(i as usize).cloned();
            c.win.set_search_hits(ModelRc::default());
            if let Some(id) = id {
                c.jump(&app, &id);
            }
        });
        on!(on_pinned_show, |c, app| {
            let id = c.pinned.borrow().first().and_then(|m| m.id.clone());
            if let Some(id) = id {
                c.jump(&app, &id);
            }
        });
        on!(on_pinned_hide, |c, app| {
            // Closing the banner puts that pin in my pinned history: it stays closed on every device.
            let id = c.pinned.borrow().first().and_then(|m| m.id.clone());
            if let (Some(id), Some(s)) = (id, app.session()) {
                let room = c.room_id.clone();
                let mut closed = s.pins_closed(&room);
                closed.push(id.clone());
                s.set_pins_closed(&room, closed);
                tokio::spawn(async move {
                    let _ = s.api().close_pin(&room, &id).await;
                });
            }
            c.update_pinned_line(&app);
        });
        on!(on_pin_show, |c, app, id| c.jump(&app, &id));
        on!(on_pin_forget, |c, app, id| c.forget_pins(&app, Some(id.to_string())));
        on!(on_pins_clear, |c, _app| {
            c.win.set_pins_open(false);
            c.win.set_ask_title("Clear pinned history in this chat?".into());
            c.win.set_ask_confirm("Clear".into());
            c.win.set_ask_key("pins-clear".into());
            c.win.set_ask_open(true);
        });
        on!(on_scale_changed, |c, app| {
            let _ = &c;
            app.apply_wallpaper();
        });
        on!(on_attach, |c, app| c.attach(&app, false));
        on!(on_attach_photos, |c, app| c.attach(&app, true));
        on!(on_mic_start, |c, app| c.mic_start(&app));
        on!(on_mic_discard, |c, app| {
            let _ = &app;
            if let Some(r) = c.recorder.borrow_mut().take() {
                r.cancel();
            }
            c.recording_seen.borrow_mut().take();
            c.win.set_recording(false);
        });
        on!(on_mic_send, |c, app| c.mic_send(&app));
        on!(on_voice_seek, |c, app, i, j, f| {
            if let Some(key) = c.attachment_key(&app, i as usize, j as usize) {
                if crate::voice::player().state().id == key {
                    crate::voice::player().seek(f);
                }
            }
        });
        on!(on_voice_speed, |c, app, i, j| {
            if let Some(key) = c.attachment_key(&app, i as usize, j as usize) {
                let p = crate::voice::player();
                if p.state().id != key {
                    c.open_attachment(&app, i as usize, j as usize, false);
                }
                p.next_speed();
            }
        });
        on!(on_nudge, |c, app| {
            if let Some(s) = c.session(&app) {
                let room = c.room_id.clone();
                tokio::spawn(async move {
                    let _ = s.nudge(&room).await;
                });
            }
            c.own_nudges.clicked(Instant::now());
            c.note_nudge(&app, &app.me_id(), 1);
            crate::shake::shake(&c.win, 1);
            crate::sounds::nudge(Some(app.main.global::<MainState>().get_server().to_string()), 1);
        });
        on!(on_open_link, |c, app, u| {
            let _ = &c;
            let u = u.to_string();
            if let Some(id) = u.strip_prefix("mention:") {
                // an @name opens that person (yourself: nothing)
                if id != app.me_id() {
                    app.show_profile(id);
                }
            } else if u.starts_with("https://") || u.starts_with("http://") {
                crate::files::open(u);
            }
        });
        on!(on_composer_edited, |c, app, text, caret| c.composer_edited(&app, &text, caret.max(0) as usize));
        on!(on_mention_picked, |c, app, i| c.mention_picked(&app, i));
        on!(on_preview_pick, |c, app, key| crate::emoji::preview(&app, &c, &key));
        on!(on_pick_sticker, |c, app, key| c.send_sticker(&app, &key));
        on!(on_pick_gif, |c, app, key| c.send_gif(&app, &key));
        wire_paste(&self.win, &self.room_id);
        on!(on_emoji_picked, |c, app, e, at| {
            let _ = &app;
            let mut text = c.win.get_draft().to_string();
            let at = Some(at.max(0) as usize).filter(|a| text.is_char_boundary(*a)).unwrap_or(text.len());
            text.insert_str(at, &e);
            c.win.set_draft(text.into());
            c.win.invoke_set_caret((at + e.len()) as i32);
        });
        on!(on_drawer_opened, |c, app, kind| crate::emoji::opened(&app, &c, kind));
        on!(on_drawer_search, |c, app, q| crate::emoji::searched(&app, &c, &q));
        on!(on_shelf_picked, |c, app| crate::emoji::stickers(&app, &c));
        on!(on_grid_moved, |c, app, w, top, h| crate::emoji::moved(&app, &c, w, top, h));
        on!(on_message_action, |c, app, i, action| {
            c.clear_picks();
            c.message_action(&app, i as usize, &action)
        });
        on!(on_menu_opened, |c, app, i| {
            let m = c.message_id(i.max(0) as usize).and_then(|id| c.message(&id));
            c.win.set_menu_sticker(crate::packs::menu_word(&app, m.as_ref()).into());
        });
        on!(on_link_near, |_c, app, url| crate::link_card::near(&app, &url));
        on!(on_message_tapped, |c, app, i, p| c.tapped(&app, i as usize, p));
        on!(on_picked_action, |c, app, action| c.picked_action(&app, &action));
        on!(on_clear_picks, |c, app| {
            let _ = &app;
            c.clear_picks()
        });
        on!(on_save_attachment, |c, app, i, j| c.open_attachment(&app, i as usize, j as usize, true));
        on!(on_open_attachment, |c, app, i, j| c.open_attachment(&app, i as usize, j as usize, false));
        on!(on_gate_check, |c, app, create| crate::group::check(&app, Some(c.room_id.clone()), create));
        on!(on_peer_action, |c, app, action| c.peer_action(&app, &action));
        on!(on_offline_folded_changed, |_c, app, folded| {
            let mut p = app.prefs.borrow_mut();
            p.collapsed.retain(|c| c != GROUP_OFFLINE);
            if folded {
                p.collapsed.push(GROUP_OFFLINE.to_string());
            }
            p.save();
        });
        on!(on_member_clicked, |c, app, i| {
            // the list is sorted (online first), so take the id from the row itself
            let id = c.win.get_members().row_data(i as usize).map(|m| m.id.to_string()).filter(|s| !s.is_empty());
            if let Some(id) = id {
                if id != app.me_id() {
                    app.open_direct(&id, false);
                }
            }
        });
        on!(on_cancel_reply, |c, app| {
            let _ = &app;
            *c.reply_to.borrow_mut() = None;
            if c.editing.borrow_mut().take().is_some() {
                c.win.set_draft(SharedString::new());
            }
            c.win.set_reply_line(SharedString::new());
            c.win.set_editing(false);
        });
        on!(on_load_older, |c, app| c.load_more(&app, false));
        on!(on_load_newer, |c, app| c.load_more(&app, true));
        on!(on_to_newest, |c, app| c.to_newest(&app));
        on!(on_asked, |c, app, key| c.asked(&app, &key));
        on!(on_list_picked, |c, app, key, i| c.list_picked(&app, &key, i as usize));
        {
            let room = self.room_id.clone();
            let a = a.clone();
            self.win.window().on_close_requested(move || {
                if let Some(app) = a.upgrade() {
                    app.conv_closed(&room);
                }
                slint::CloseRequestResponse::HideWindow
            });
        }
    }

    /// Typing @ in a group: offer the people whose names fit (Hearth Live Messenger for Android's ComposerExtras).
    fn composer_edited(&self, app: &App, text: &str, caret: usize) {
        let people = self.people.borrow();
        let found = if people.is_empty() { None } else { crate::mentions::trigger(text, caret) };
        let options = found.as_ref().map(|t| crate::mentions::matches(&people, &t.query, &app.me_id(), 6)).unwrap_or_default();
        let rows = self.people_rows.borrow();
        let shown: Vec<Member> = options.iter().filter_map(|p| rows.iter().find(|r| r.id.as_str() == p.id).cloned()).collect();
        self.win.set_mention_index(0);
        self.win.set_mention_options(ModelRc::new(VecModel::from(shown)));
        *self.mention.borrow_mut() = match found {
            Some(t) if !options.is_empty() => Some((t, caret, options)),
            _ => None,
        };
    }

    fn mention_picked(&self, app: &App, i: i32) {
        let _ = app;
        let Some((t, caret, options)) = self.mention.borrow_mut().take() else { return };
        let Some(person) = options.get(i.max(0) as usize) else { return };
        let text = self.win.get_draft().to_string();
        let (text, at) = crate::mentions::insert(&text, &t, caret, person);
        self.win.set_draft(text.into());
        self.win.invoke_set_caret(at as i32);
        self.win.set_mention_options(ModelRc::default());
    }

    pub fn refresh_header(&self, app: &App) {
        let Some(room) = self.room(app) else { return };
        let me = app.me_id();
        self.win.set_voice_notes_off(app.me().voice_notes_off());
        let group = !room.is_direct();
        self.win.set_is_group(group);
        self.win.set_e2ee(room.encrypted);
        self.win.set_gate(crate::group::gate(app, &room));
        self.win.set_notify_level(room.effective_notify_level().into());
        self.win.set_muted(room.is_muted(chrono::Utc::now().timestamp_millis()));
        let title = room.title(&me);
        self.win.set_peer_name(title.clone().into());
        if group {
            self.win.set_letter(letter(&title).into());
            self.win.set_fill(name_colour(&title, None));
            let pic = app.avatar(room.avatar.as_deref());
            self.win.set_has_picture(pic.is_some());
            self.win.set_picture(pic.map(|p| p.0).unwrap_or_default());
            let owner = room.created_by.clone().unwrap_or_default();
            let members: Vec<Member> = room
                .members
                .clone()
                .unwrap_or_default()
                .into_iter()
                .map(|m| {
                    let id = m.id.clone().unwrap_or_default();
                    let live = app.user(&id).unwrap_or(m.clone());
                    let name = if id == me { "You".to_string() } else { live.name().to_string() };
                    let pic = app.avatar(live.avatar.as_deref().or(m.avatar.as_deref()));
                    Member {
                        id: id.clone().into(),
                        name: name.clone().into(),
                        status: status_word(live.status.as_deref()).into(),
                        letter: letter(&name).into(),
                        fill: name_colour(live.name(), live.avatar_color.as_deref()),
                        has_picture: pic.is_some(),
                        picture: pic.map(|p| p.0).unwrap_or_default(),
                        role: if id == owner { "maker".into() } else { SharedString::new() },
                    }
                })
                .collect();
            // everyone online first (Available, Busy, Away), then the offline ones under their own foldable heading
            let mut members = members;
            let rank = |m: &Member| match m.status.as_str() {
                "online" => 0,
                "busy" => 1,
                "away" => 2,
                _ => 3,
            };
            members.sort_by_key(|m| rank(m));
            let first_offline = members.iter().position(|m| rank(m) == 3).map(|p| p as i32).unwrap_or(-1);
            self.win.set_first_offline(first_offline);
            self.win.set_offline_folded(app.prefs.borrow().collapsed.iter().any(|c| c == GROUP_OFFLINE));
            self.win.set_members(ModelRc::new(VecModel::from(members)));
            let mut people = Vec::new();
            let mut rows = Vec::new();
            for m in room.members.clone().unwrap_or_default() {
                let id = m.id.clone().unwrap_or_default();
                let live = app.user(&id).unwrap_or(m.clone());
                let username = live.username.clone().or(m.username.clone()).unwrap_or_default();
                let label = live.name().to_string();
                let pic = app.avatar(live.avatar.as_deref().or(m.avatar.as_deref()));
                rows.push(Member {
                    id: id.clone().into(),
                    name: label.clone().into(),
                    status: status_word(live.status.as_deref()).into(),
                    letter: letter(&label).into(),
                    fill: name_colour(&label, live.avatar_color.as_deref()),
                    has_picture: pic.is_some(),
                    picture: pic.map(|p| p.0).unwrap_or_default(),
                    role: if username.is_empty() { SharedString::new() } else { format!("@{username}").into() },
                });
                people.push(crate::mentions::Person { id, label, username });
            }
            *self.people.borrow_mut() = people;
            *self.people_rows.borrow_mut() = rows;
        } else if let Some(other) = room.other_member(&me) {
            self.people.borrow_mut().clear();
            self.people_rows.borrow_mut().clear();
            let id = other.id.clone().unwrap_or_default();
            let live = app.user(&id).unwrap_or_else(|| other.clone());
            let st = status_word(live.status.as_deref());
            self.win.set_peer_name(live.name().into());
            self.win.set_peer_status(st.into());
            let label = if st == "offline" { "Offline".into() } else { app.main.global::<MainState>().invoke_status_label(st.into()) };
            self.win.set_peer_status_text(label);
            self.win.set_peer_message(live.status_message.clone().unwrap_or_default().into());
            self.win.set_letter(letter(live.name()).into());
            self.win.set_fill(name_colour(live.name(), live.avatar_color.as_deref()));
            let pic = app.avatar(live.avatar.as_deref());
            self.win.set_has_picture(pic.is_some());
            self.win.set_picture(pic.map(|p| p.0).unwrap_or_default());
            self.win.set_blocked(app.data.borrow().blocked.contains(&id));
        }
        let pins = room.pinned.clone().unwrap_or_default();
        *self.pinned.borrow_mut() = pins;
        self.update_pinned_line(app);
    }

    fn update_pinned_line(&self, app: &App) {
        let pins = self.pinned.borrow();
        let closed = app.session().map(|s| s.pins_closed(&self.room_id)).unwrap_or_default();
        // The banner shows the newest pin, unless I closed it (my pinned history).
        let line = match pins.first().filter(|m| m.id.as_ref().map_or(true, |id| !closed.contains(id))) {
            Some(m) => {
                let body = hearth_core::format::one_line(&app.session().and_then(|s| s.readable(&self.room_id, m.body.as_deref())).unwrap_or_default());
                if body.trim().is_empty() { "Attachment".to_string() } else { body }
            }
            None => String::new(),
        };
        self.win.set_pinned_text(line.into());
    }

    pub fn pins_changed(&self, app: &App, pinned: Vec<Message>) {
        *self.pinned.borrow_mut() = pinned;
        self.update_pinned_line(app);
    }

    pub fn call_changed(&self, app: &App) {
        let Some(s) = app.session() else { return };
        let call = s.active_calls().into_iter().find(|c| c.room_id.as_deref() == Some(self.room_id.as_str()));
        let people = call.as_ref().and_then(|c| c.participants.clone()).unwrap_or_default();
        let live = !people.is_empty();
        let in_call = app.call.borrow().as_ref().map(|c| c.room_id == self.room_id && c.joined()).unwrap_or(false);
        self.win.set_call_live(live);
        self.win.set_in_call(in_call);
        let names: Vec<String> = people
            .iter()
            .map(|p| p.split(':').next().unwrap_or(p).to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|id| app.user_name(&id))
            .collect();
        let shown: Vec<String> = names.iter().take(3).cloned().collect();
        let more = names.len().saturating_sub(3);
        self.win.set_call_line(if names.is_empty() {
            SharedString::new()
        } else if more > 0 {
            format!("In a call: {} +{more}", shown.join(", ")).into()
        } else {
            format!("In a call: {}", shown.join(", ")).into()
        });
    }

    // ------------------------------------------------------------------ transcript
    pub fn reload(self: &Rc<Self>, app: &Rc<App>) {
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        // a chat just opened is read; one that only catches up after a lost connection may be behind other windows
        let read = self.messages.borrow().is_empty() || crate::attention::in_front(self.win.window());
        if !read {
            crate::attention::unread(app, &room);
        }
        // what is already here is shown at once: the message a notification was about must not wait for the server
        if self.messages.borrow().is_empty() {
            let held = s.held(&room);
            if !held.is_empty() {
                *self.messages.borrow_mut() = held;
                self.rebuild(app);
                self.win.invoke_scroll_to_end();
            }
        }
        if read {
            self.mark_read(app);
        }
        tokio::spawn(async move {
            let err = s.open_room(&room).await.err().map(|e| friendly(&e));
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    c.take_held(&s);
                    c.win.set_notice(err.unwrap_or_default().into());
                    c.rebuild(app);
                    c.win.invoke_scroll_to_end();
                }
                app.schedule_rebuild();
            });
        });
    }

    /// The transcript was brought up to date after a dropped connection. Where the reader is stays put.
    pub fn history_loaded(self: &Rc<Self>, app: &Rc<App>, added: usize) {
        let Some(s) = app.session() else { return };
        // after a long gap the messages held so far are the past; someone at the end of them wants the new end
        if self.win.invoke_at_end() {
            s.to_newest(&self.room_id);
        }
        self.take_held(&s);
        self.rebuild(app);
        if added > 0 {
            if crate::attention::in_front(self.win.window()) {
                self.mark_read(app);
            } else {
                crate::attention::unread(app, &self.room_id);
            }
        }
    }

    /// Shows what the session holds of this chat: at most a few pages, wherever the reader is.
    fn take_held(&self, s: &hearth_core::session::Session) {
        let held = s.messages(&self.room_id);
        if !held.is_empty() {
            *self.messages.borrow_mut() = held;
        }
        self.win.set_in_past(s.in_past(&self.room_id));
    }

    /// The reader gets near the top or the bottom of what is shown: the next page comes in, and the far end goes.
    fn load_more(self: &Rc<Self>, app: &Rc<App>, newer: bool) {
        let Some(s) = app.session() else { return };
        if self.win.get_loading_older() || (!newer && s.from_start(&self.room_id)) {
            return;
        }
        self.win.set_loading_older(true);
        // this message stays whichever way it goes: the view is held to it while rows above it come and go
        let stays = { let held = self.messages.borrow(); if newer { held.last() } else { held.first() }.and_then(|m| m.id.clone()) };
        self.win.set_anchor_id(stays.unwrap_or_default().into());
        let room = self.room_id.clone();
        tokio::spawn(async move {
            // where that message is has to be known before anything moves
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let got = if newer { s.load_newer(&room).await } else { s.load_older(&room).await };
            if let Err(e) = got {
                log::warn!("reading on in a chat: {e}");
                // a connection that is gone must not be asked again with every turn of the wheel
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    c.take_held(&s);
                    c.rebuild(app);
                    // the new rows get their heights when they are drawn
                    let c = Rc::downgrade(&c);
                    slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
                        if let Some(c) = c.upgrade() {
                            c.win.set_anchor_id(SharedString::new());
                            c.win.set_loading_older(false);
                        }
                    });
                }
            });
        });
    }

    /// Back down to the newest messages, which are held all along.
    fn to_newest(self: &Rc<Self>, app: &Rc<App>) {
        if let Some(s) = app.session().filter(|s| s.in_past(&self.room_id)) {
            s.to_newest(&self.room_id);
            self.take_held(&s);
            self.win.set_in_past(false);
            self.rebuild(app);
        }
        self.win.invoke_scroll_to_end();
    }

    pub fn message_added(self: &Rc<Self>, app: &Rc<App>, m: Message) {
        // far back in the chat it waits at the end, where the arrow and scrolling down lead
        let past = app.session().is_some_and(|s| s.in_past(&self.room_id));
        {
            let mut list = self.messages.borrow_mut();
            if let Some(pos) = list.iter().position(|x| x.id == m.id) {
                list[pos] = m.clone();
            } else if !past {
                list.push(m.clone());
                list.sort_by_key(|x| x.created_at);
            }
        }
        if let Some(uid) = m.user_id.as_deref() {
            self.typers.borrow_mut().remove(uid);
            self.update_typing_line(app);
        }
        // a chat that stays open for days does not pile up either
        if !past && self.messages.borrow().len() >= KEEP + 2 * CHUNK && self.win.invoke_at_end() {
            if let Some(s) = app.session() {
                s.trim(&self.room_id);
                self.take_held(&s);
            }
        }
        self.rebuild(app);
        if crate::attention::in_front(self.win.window()) {
            self.mark_read(app);
        } else {
            crate::attention::unread(app, &self.room_id);
        }
    }

    pub fn mark_read(&self, app: &App) {
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        s.note_read(&room);
        tokio::spawn(async move {
            let _ = s.api().mark_read(&room).await;
        });
    }

    pub fn message_updated(self: &Rc<Self>, app: &Rc<App>, m: Message) {
        {
            let mut list = self.messages.borrow_mut();
            if let Some(pos) = list.iter().position(|x| x.id == m.id) {
                list[pos] = m;
            }
        }
        self.rebuild(app);
    }

    pub fn message_removed(self: &Rc<Self>, app: &Rc<App>, id: &str) {
        self.messages.borrow_mut().retain(|x| x.id.as_deref() != Some(id));
        self.rebuild(app);
    }

    pub fn system_line(self: &Rc<Self>, app: &Rc<App>, text: &str) {
        self.extra_lines.borrow_mut().push((chrono::Utc::now().timestamp_millis(), text.to_string()));
        self.rebuild(app);
    }

    pub fn pictures_changed(self: &Rc<Self>, app: &Rc<App>) {
        self.refresh_header(app);
        self.rebuild(app);
    }

    pub fn rebuild(&self, app: &App) {
        let me = app.me_id();
        let my_self = app.me();
        let session = app.session();
        let says_always = app.prefs.borrow().says;
        let group = self.win.get_is_group();
        let room = self.room(app);
        // a chat we know nothing about counts as encrypted
        let encrypted = room.as_ref().map(|r| r.encrypted).unwrap_or(true);
        let jump = self.jump_to.borrow().clone();
        let msgs = self.messages.borrow();
        let extra = self.extra_lines.borrow();
        let mut rows: Vec<Msg> = vec![];
        let mut ids: Vec<Option<String>> = vec![];
        let mut last_day = String::new();
        let mut last_sender: Option<String> = None;
        let mut last_at: i64 = 0;
        // lines without a message (nudges) from outside the stretch that is shown belong to what is not shown
        let whole = session.as_ref().map(|s| (s.from_start(&self.room_id), !s.in_past(&self.room_id))).unwrap_or((true, true));
        let mut extra_i = match msgs.first() {
            Some(first) if !whole.0 => extra.iter().take_while(|e| e.0 < first.created_at).count(),
            _ => 0,
        };
        // how far the one furthest along has read
        let read_to = room.as_ref().and_then(|r| r.reads.as_ref()).and_then(|r| r.iter().filter(|r| r.user_id.as_deref() != Some(me.as_str())).map(|r| r.last_read_at).max());
        let pinned: Vec<String> = self.pinned.borrow().iter().filter_map(|m| m.id.clone()).collect();
        for m in msgs.iter() {
            while extra_i < extra.len() && extra[extra_i].0 <= m.created_at {
                rows.push(Msg { kind: "system".into(), body: extra[extra_i].1.clone().into(), ..Default::default() });
                ids.push(None);
                extra_i += 1;
                last_sender = None;
            }
            let deleted = m.deleted_at.is_some();
            let body = if deleted {
                "This message was deleted.".to_string()
            } else if m.locked {
                "🔒".to_string()
            } else {
                session.as_ref().and_then(|s| s.readable(&self.room_id, m.body.as_deref())).unwrap_or_else(|| m.body.clone().unwrap_or_default())
            };
            let day = day_line(m.created_at);
            if day != last_day {
                rows.push(Msg { kind: "day".into(), body: day.clone().into(), ..Default::default() });
                ids.push(None);
                last_day = day;
                last_sender = None;
            }
            if m.is_system_text() {
                rows.push(Msg { kind: "system".into(), body: body.into(), ..Default::default() });
                ids.push(None);
                last_sender = None;
                continue;
            }
            let uid = m.user_id.clone().unwrap_or_default();
            let own = uid == me;
            if !deleted && my_self.refuses_all_of(m) {
                let who = app.user(&uid).or_else(|| m.user.clone()).map(|u| u.name().to_string()).unwrap_or_else(|| "Someone".into());
                rows.push(Msg { kind: "system".into(), body: format!("{who} sent a voice note. You have voice notes turned off.").into(), ..Default::default() });
                ids.push(None);
                last_sender = None;
                continue;
            }
            // a new run (and its "says:") after a new sender, a new day or a 3 minute gap, as on Android
            let new_run = last_sender.as_deref() != Some(uid.as_str()) || m.created_at - last_at > 3 * 60_000;
            let show_name = new_run && (says_always || (group && !own));
            last_sender = Some(uid.clone());
            last_at = m.created_at;
            let who = if own {
                "You".to_string()
            } else {
                app.user(&uid).map(|u| u.name().to_string()).or_else(|| m.user.as_ref().map(|u| u.name().to_string())).unwrap_or_else(|| "Someone".into())
            };
            let reply = m.reply_to.as_ref().map(|r| {
                let author = if r.user_id.as_deref() == Some(me.as_str()) { "You".to_string() } else { app.user_name(r.user_id.as_deref().unwrap_or("")) };
                let text = if r.deleted {
                    "Message deleted".to_string()
                } else {
                    let t = hearth_core::format::one_line(&session.as_ref().and_then(|s| s.readable(&self.room_id, r.body.as_deref())).unwrap_or_default());
                    if t.trim().is_empty() { "Attachment".to_string() } else { t }
                };
                format!("{author}: {}", text.chars().take(70).collect::<String>())
            });
            // ✓ sent, ✓✓ once someone else has read it
            let ticks = if !own || deleted {
                ""
            } else {
                let read = read_to.is_some_and(|at| at >= m.created_at);
                if read { "✓✓" } else { "✓" }
            };
            let mut reactions: Vec<Reaction> = vec![];
            for r in m.reactions.clone().unwrap_or_default() {
                let e = r.emoji.clone().unwrap_or_default();
                if e.is_empty() {
                    continue;
                }
                let mine = r.user_id.as_deref() == Some(me.as_str());
                if let Some(x) = reactions.iter_mut().find(|x| x.emoji == e.as_str()) {
                    x.count += 1;
                    x.mine |= mine;
                } else {
                    reactions.push(Reaction { emoji: e.into(), count: 1, mine });
                }
            }
            let attachments: Vec<Attachment> = m
                .attachments
                .clone()
                .unwrap_or_default()
                .iter()
                .filter(|a| !deleted && !my_self.refuses(a, m.user_id.as_deref(), m.created_at))
                .map(|a| {
                    let kind = kind_of(a);
                    let pic = match kind {
                        "image" | "gif" | "sticker" => self.attachment_picture(app, a),
                        "video" => self.video_picture(app, a),
                        _ => None,
                    };
                    let aspect = match (a.width, a.height) {
                        (Some(w), Some(h)) if w > 0 && h > 0 => w as f32 / h as f32,
                        _ => pic.as_ref().map(|p| p.1).unwrap_or(1.33),
                    };
                    let key = a.id.clone().unwrap_or_default();
                    let mime = a.real_mime().unwrap_or_default();
                    let (frames, frame_ms) = app.pictures.frames(&format!("att:{}", a.id.clone().unwrap_or_default()));
                    let mut att = Attachment {
                        frames,
                        frame_ms,
                        kind: kind.into(),
                        name: a.filename.clone().unwrap_or_else(|| "file".into()).into(),
                        detail: size_text(a.size).into(),
                        has_picture: pic.is_some(),
                        no_picture: app.pictures.failed(&format!("att:{key}")),
                        picture: pic.map(|p| p.0).unwrap_or_default(),
                        aspect,
                        progress: DOWNLOADS.with(|d| d.borrow().get(&key).copied().unwrap_or(-1.0)),
                        key: key.clone().into(),
                        ..Default::default()
                    };
                    if kind == "voice" || kind == "audio" {
                        self.voice_info.borrow_mut().insert(key, (a.size, mime.to_string()));
                        voice_fields(&mut att, &self.voice_info.borrow(), &crate::voice::player().state());
                    }
                    att
                })
                .collect();
            // a body that only names an attached sticker/GIF does not need its own bubble
            let body = if !attachments.is_empty() && body.starts_with('[') && body.ends_with(']') { String::new() } else { body };
            let link = if deleted { LinkInfo::default() } else { crate::link_card::of(encrypted, m.body.as_deref(), &body) };
            let blocks = if deleted { vec![] } else { blocks_of(&body, &self.people.borrow()) };
            rows.push(Msg {
                link,
                formatted: !blocks.is_empty(),
                blocks: ModelRc::new(VecModel::from(blocks)),
                id: m.id.clone().unwrap_or_default().into(),
                kind: "msg".into(),
                own,
                says: if show_name { if own { "You say:".into() } else { format!("{who} says:").into() } } else { SharedString::new() },
                body: body.into(),
                reply: reply.unwrap_or_default().into(),
                forwarded: m.forwarded,
                edited: m.is_edited() && !deleted,
                pending: m.id.as_deref().map(|i| i.starts_with("local-")).unwrap_or(false),
                failed: false,
                pinned: m.id.as_ref().map(|i| pinned.contains(i)).unwrap_or(false),
                time: time_of(m.created_at).format("%H:%M").to_string().into(),
                reactions: ModelRc::new(VecModel::from(if deleted { vec![] } else { reactions })),
                deleted,
                ticks: ticks.into(),
                jump: jump.is_some() && jump == m.id,
                attachments: ModelRc::new(VecModel::from(attachments)),
                highlight: m.id.as_ref().map(|i| self.picked.borrow().contains(i)).unwrap_or(false) || (jump.is_some() && jump == m.id),
            });
            ids.push(m.id.clone());
        }
        while extra_i < extra.len() && whole.1 {
            rows.push(Msg { kind: "system".into(), body: extra[extra_i].1.clone().into(), ..Default::default() });
            ids.push(None);
            extra_i += 1;
        }
        drop(msgs);
        drop(extra);
        // update the rows in place: replacing the whole list makes every bubble be built again
        // what was added or went above the first row that stays goes in or out there, so the rows that stay are the same ones (see anchor-id in conversation.slint)
        let first_kept = {
            let was = self.row_ids.borrow();
            was.iter().enumerate().filter_map(|(i, id)| id.as_ref().map(|id| (i, id))).find_map(|(i, id)| ids.iter().position(|n| n.as_ref() == Some(id)).map(|j| (i, j)))
        };
        if let Some((i, j)) = first_kept.filter(|(i, j)| i != j) {
            for _ in 0..i {
                self.model.remove(0);
            }
            for (k, r) in rows[..j].iter().enumerate() {
                self.model.insert(k, r.clone());
            }
        }
        let old = self.model.row_count();
        let common = old.min(rows.len());
        let mut rows = rows.into_iter();
        for i in 0..common {
            let r = rows.next().unwrap();
            if !self.model.row_data(i).map(|o| same_msg(&o, &r)).unwrap_or(false) {
                self.model.set_row_data(i, r);
            }
        }
        if old > common {
            for i in (common..old).rev() {
                self.model.remove(i);
            }
        }
        for r in rows {
            self.model.push(r);
        }
        *self.row_ids.borrow_mut() = ids;
        // a picked message may have moved: keep its actions beside the right row
        if self.win.get_menu_index() >= 0 && self.picked.borrow().len() == 1 {
            let id = self.picked.borrow()[0].clone();
            let row = self.row_ids.borrow().iter().position(|r| r.as_deref() == Some(id.as_str()));
            self.win.set_menu_index(row.map(|r| r as i32).unwrap_or(-1));
        } else if self.win.get_picked_count() == 0 {
            self.win.set_menu_index(-1);
        }
        self.refresh_read_line(app);
    }

    fn attachment_picture(&self, app: &App, a: &CoreAttachment) -> Option<(slint::Image, f32)> {
        let id = a.id.clone()?;
        let session = app.session()?;
        let room = self.room_id.clone();
        let a = a.clone();
        if a.size > PICTURE_MAX {
            return None;
        }
        app.pictures.get(&format!("att:{id}"), 900, move || async move { session.download_attachment(&room, &a).await.ok().flatten() })
    }

    fn video_picture(&self, app: &App, a: &CoreAttachment) -> Option<(slint::Image, f32)> {
        let id = a.id.clone()?;
        let session = app.session()?;
        let (room, a) = (self.room_id.clone(), a.clone());
        app.pictures.video(&format!("att:{id}"), move || async move { crate::media::video_still(&session, &room, &a, 600).await.map(|s| s.0) })
    }

    pub fn refresh_read_line(&self, app: &App) {
        // ✓/✓✓ in the bubbles say it now (Android); the separate "Seen" line is gone
        self.win.set_status_line(SharedString::new());
        let _ = app;
    }

    /// Read receipts changed: the ticks in my bubbles follow.
    pub fn reads_changed(&self, app: &App) {
        self.rebuild(app);
    }

    #[allow(dead_code)]
    fn old_read_line(&self, app: &App) {
        let Some(room) = self.room(app) else { return };
        let me = app.me_id();
        let msgs = self.messages.borrow();
        let Some(last_own) = msgs.iter().rev().find(|m| m.user_id.as_deref() == Some(me.as_str())) else {
            self.win.set_status_line(SharedString::new());
            return;
        };
        let last_any = msgs.last().map(|m| m.created_at).unwrap_or(0);
        if last_own.created_at < last_any {
            self.win.set_status_line(SharedString::new());
            return;
        }
        let readers: Vec<String> = room
            .reads
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.user_id.as_deref() != Some(me.as_str()) && r.last_read_at >= last_own.created_at)
            .filter_map(|r| r.user_id)
            .collect();
        let line = if readers.is_empty() {
            String::new()
        } else if room.is_direct() {
            "Seen".to_string()
        } else {
            let names: Vec<String> = readers.iter().take(3).map(|id| app.user_name(id)).collect();
            let more = readers.len().saturating_sub(3);
            if more > 0 { format!("Seen by {} +{more}", names.join(", ")) } else { format!("Seen by {}", names.join(", ")) }
        };
        self.win.set_status_line(line.into());
    }

    pub fn typing(&self, app: &App, user_id: &str, typing: bool) {
        if user_id == app.me_id() {
            return;
        }
        if typing {
            // clients repeat "typing" on every key: one sound when someone starts, and none again until 10 s without typing
            let before = self.typing_heard.replace(Some(Instant::now()));
            if before.map(|t| t.elapsed().as_secs() >= 10).unwrap_or(true) {
                crate::sounds::play(crate::sounds::Kind::Typing);
            }
            self.typers.borrow_mut().insert(user_id.to_string(), Instant::now());
        } else {
            self.typers.borrow_mut().remove(user_id);
        }
        self.update_typing_line(app);
    }

    /// Who is typing, or sending something, above the message box.
    pub fn update_typing_line(&self, app: &App) {
        let sending = app.sending_in(&self.room_id);
        let typing: Vec<String> = self.typers.borrow().keys().filter(|id| !sending.iter().any(|(u, _)| u == *id)).map(|id| app.user_name(id)).collect();
        let sending: Vec<(String, String)> = sending.into_iter().map(|(u, what)| (app.user_name(&u), what)).collect();
        self.win.set_typing_line(busy_line(&sending, &typing).into());
    }

    /// Adds a nudge line, Hearth Live Messenger for Android's rule (NudgeNotes.kt): someone nudging again within a minute of their last nudge turns
    /// their line into "Name sent a nudge ×N", moved down to now, also when others nudged in between.
    fn note_nudge(self: &Rc<Self>, app: &App, from: &str, count: u32) {
        let name = if from == app.me_id() { "You".to_string() } else { app.user_name(from) };
        let old = add_nudge(&mut self.extra_lines.borrow_mut(), &mut self.nudges.borrow_mut(), from, &name, chrono::Utc::now().timestamp_millis(), count);
        let new = self.nudges.borrow().get(from).map(|n| n.text.clone()).unwrap_or_default();
        let shown = renew_line(&self.model, &mut self.row_ids.borrow_mut(), old.as_deref(), &new);
        if !shown {
            self.rebuild(app);
        }
    }

    pub fn stop_timers(&self) {
        self.timers.borrow().iter().for_each(|t| t.stop());
    }

    pub fn nudged(self: &Rc<Self>, app: &App, from: &str, count: u32) {
        let new = if from == app.me_id() { self.own_nudges.came_back(count, Instant::now()) } else { count };
        if new > 0 {
            self.note_nudge(app, from, new);
        }
        // Our own nudge already shook the window when the button was pressed.
        if from != app.me_id() && app.prefs.borrow().shake_on_nudge {
            crate::shake::shake(&self.win, count);
        }
    }

    // ------------------------------------------------------------------ composing
    fn typed(&self, app: &App) {
        let Some(s) = app.session() else { return };
        let due = self.typing_sent.get().map(|t| t.elapsed().as_secs() >= 3).unwrap_or(true);
        if due {
            self.typing_sent.set(Some(Instant::now()));
            let room = self.room_id.clone();
            tokio::spawn(async move {
                let _ = s.set_typing(&room, true).await;
            });
        }
    }

    fn send(self: &Rc<Self>, app: &Rc<App>, text: String) {
        let text = text.trim_end().to_string();
        if text.trim().is_empty() {
            return;
        }
        let Some(s) = app.session() else { return };
        self.win.set_draft(SharedString::new());
        self.win.set_reply_line(SharedString::new());
        self.win.set_editing(false);
        self.typing_sent.set(None);
        let reply = self.reply_to.borrow_mut().take();
        let edit = self.editing.borrow_mut().take();
        let room = self.room_id.clone();
        if edit.is_none() {
            self.to_newest(app);
        }
        tokio::spawn(async move {
            let _ = s.set_typing(&room, false).await;
            let new = edit.is_none();
            let r = match edit {
                Some(id) => s.edit_message(&room, &id, &text).await.map(|_| ()),
                None => s.send_message(&room, &text, reply.as_deref()).await.map(|_| ()),
            };
            if r.is_ok() && new {
                crate::sounds::play(crate::sounds::Kind::Out);
            }
            if let Err(e) = r {
                let msg = friendly(&e);
                ui(move |app| {
                    if let Some(c) = app.convs.borrow().get(&room).cloned() {
                        c.not_sent(&text, &msg);
                    }
                });
            } else {
                ui(move |app| {
                    if let Some(c) = app.convs.borrow().get(&room).cloned() {
                        c.win.set_notice(SharedString::new());
                    }
                });
            }
        });
    }

    /// An answer typed into a notification that didn't go out: here it is again, to send from the chat.
    pub fn not_sent(&self, text: &str, why: &str) {
        if self.win.get_draft().is_empty() {
            self.win.set_draft(text.into());
        }
        self.win.set_notice(format!("Not sent: {why}").into());
    }

    fn attach(self: &Rc<Self>, app: &Rc<App>, photos: bool) {
        let (room, to, hd) = (self.room_id.clone(), self.win.get_peer_name().to_string(), app.prefs.borrow().send_hd);
        tokio::spawn(async move {
            let l = crate::send::choose(photos).await;
            ui(move |_| crate::send::open(&room, &to, l, hd));
        });
    }

    pub fn send_bytes(&self, app: &App, bytes: Vec<u8>, name: String, mime: String) {
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        let seen = s.sending(&room, hearth_core::sending::kind_of(&name, &mime, bytes.len() as i64));
        tokio::spawn(async move {
            let r = s.send_file(&room, bytes, &name, &mime, None).await;
            drop(seen);
            if r.is_ok() {
                crate::sounds::play(crate::sounds::Kind::Out);
            }
            if let Err(e) = r {
                let msg = friendly(&e);
                ui(move |app| {
                    if let Some(c) = app.convs.borrow().get(&room).cloned() {
                        c.win.set_notice(format!("Not sent: {msg}").into());
                    }
                });
            }
        });
    }

    fn send_sticker(&self, app: &App, key: &str) {
        crate::emoji::send_sticker(app, self, key);
    }

    fn send_gif(&self, app: &App, key: &str) {
        crate::emoji::send_gif(app, self, key);
    }

    fn message_id(&self, i: usize) -> Option<String> {
        self.row_ids.borrow().get(i).cloned().flatten()
    }

    fn message(&self, id: &str) -> Option<Message> {
        self.messages.borrow().iter().find(|m| m.id.as_deref() == Some(id)).cloned()
    }

    /// The six emoji over a message's menu.
    fn show_quick_reactions(&self, app: &App) {
        let six: Vec<SharedString> = app.prefs.borrow().quick_reactions().into_iter().map(Into::into).collect();
        self.win.set_quick_reactions(ModelRc::new(VecModel::from(six)));
    }

    fn message_action(self: &Rc<Self>, app: &Rc<App>, i: usize, action: &str) {
        let Some(id) = self.message_id(i) else { return };
        let Some(s) = app.session() else { return };
        let Some(m) = self.message(&id) else { return };
        let body = s.readable(&self.room_id, m.body.as_deref()).unwrap_or_default();
        if let Some(emoji) = action.strip_prefix("react:") {
            let emoji = emoji.to_string();
            {
                let mut p = app.prefs.borrow_mut();
                p.use_emoji(&emoji);
                p.save();
            }
            for c in app.convs.borrow().values() {
                c.show_quick_reactions(app);
            }
            tokio::spawn(async move {
                let _ = s.api().toggle_reaction(&id, &emoji).await;
            });
            return;
        }
        match action {
            "reply" => {
                let who = if m.user_id.as_deref() == Some(app.me_id().as_str()) { "You".to_string() } else { app.user_name(m.user_id.as_deref().unwrap_or("")) };
                *self.reply_to.borrow_mut() = Some(id);
                *self.editing.borrow_mut() = None;
                self.win.set_editing(false);
                self.win.set_reply_line(format!("{who}: {}", hearth_core::format::one_line(&body).chars().take(80).collect::<String>()).into());
                self.win.invoke_focus_composer();
            }
            "edit" => {
                *self.editing.borrow_mut() = Some(id);
                *self.reply_to.borrow_mut() = None;
                self.win.set_editing(true);
                self.win.set_reply_line(hearth_core::format::one_line(&body).chars().take(80).collect::<String>().into());
                self.win.set_draft(body.into());
                self.win.invoke_focus_composer();
            }
            "copy" => crate::clipboard::set_text(self.win.window(), &body),
            "pin" => {
                tokio::spawn(async move {
                    let _ = s.api().toggle_pin(&id).await;
                });
            }
            "delete" => {
                self.win.set_ask_title("Delete this message for everyone?".into());
                self.win.set_ask_confirm("Delete".into());
                self.win.set_ask_key(format!("delete:{id}").into());
                self.win.set_ask_open(true);
            }
            "forward" => {
                let me = app.me_id();
                let rooms: Vec<Room> = s.visible_rooms();
                let names: Vec<SharedString> = rooms.iter().map(|r| r.title(&me).into()).collect();
                *self.list_targets.borrow_mut() = rooms.iter().map(|r| r.id.clone().unwrap_or_default()).collect();
                self.win.set_list_title("Forward to".into());
                self.win.set_list_items(ModelRc::new(VecModel::from(names)));
                self.win.set_list_key(format!("forward:{id}").into());
                self.win.set_list_open(true);
            }
            "save" => {
                for j in 0..m.attachments.as_ref().map(|a| a.len()).unwrap_or(0) {
                    self.open_attachment(app, i, j, true);
                }
            }
            "favourite" => crate::packs::favourite(app, &self.room_id, &m),
            "original" => {
                if let Some(rid) = m.reply_to.as_ref().and_then(|r| r.id.clone()) {
                    self.jump(app, &rid);
                }
            }
            "info" => {
                let me = app.me_id();
                let when = |ms: i64| format!("{}, {}", day_line(ms), time_of(ms).format("%H:%M"));
                let mut lines: Vec<SharedString> = vec![format!("Sent {}", when(m.created_at)).into()];
                if let Some(e) = m.edited_at {
                    lines.push(format!("Edited {}", when(e)).into());
                }
                let readers: Vec<String> = self
                    .room(app)
                    .and_then(|r| r.reads)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| r.user_id.as_deref() != Some(me.as_str()) && r.last_read_at >= m.created_at)
                    .filter_map(|r| r.user_id)
                    .map(|u| app.user_name(&u))
                    .collect();
                lines.push(if readers.is_empty() { "Not read yet".into() } else { format!("Read by {}", readers.join(", ")).into() });
                self.win.set_list_title("Message info".into());
                self.win.set_list_items(ModelRc::new(VecModel::from(lines)));
                self.win.set_list_key("info".into());
                self.win.set_list_open(true);
            }
            "retry" => {}
            _ => {}
        }
    }

    /// Search this chat: the hits are listed (newest first); picking one jumps to it in the transcript. What is held here is searched at
    /// once, the rest of the chat on the server's side of the line after a short pause in typing.
    fn find(self: &Rc<Self>, app: &Rc<App>) {
        let q = self.search.borrow().trim().to_lowercase();
        let turn = self.searches.get() + 1;
        self.searches.set(turn);
        let held: Vec<Message> = if q.is_empty() { vec![] } else { self.messages.borrow().iter().rev().cloned().collect() };
        self.show_hits(app, held.into_iter().filter(|m| self.hit(app, m, &q)).take(100).collect());
        let Some(s) = app.session().filter(|_| q.chars().count() >= 2) else { return };
        let room = self.room_id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            let (tx, rx) = tokio::sync::oneshot::channel();
            let r = room.clone();
            ui(move |app| {
                let _ = tx.send(app.convs.borrow().get(&r).is_some_and(|c| c.searches.get() == turn));
            });
            if !rx.await.unwrap_or(false) {
                return;
            }
            let hits = s
                .search(&room, 100, |m| m.deleted_at.is_none() && s.readable(&room, m.body.as_deref()).is_some_and(|t| t.to_lowercase().contains(&q)))
                .await;
            ui(move |app| {
                let c = app.convs.borrow().get(&room).cloned();
                if let (Some(c), Ok(hits)) = (c.filter(|c| c.searches.get() == turn), hits) {
                    c.show_hits(app, hits);
                }
            });
        });
    }

    fn hit(&self, app: &App, m: &Message, q: &str) -> bool {
        m.deleted_at.is_none() && app.session().and_then(|s| s.readable(&self.room_id, m.body.as_deref())).is_some_and(|t| t.to_lowercase().contains(q))
    }

    fn show_hits(&self, app: &App, hits: Vec<Message>) {
        let me = app.me_id();
        let s = app.session();
        let items: Vec<SharedString> = hits
            .iter()
            .map(|m| {
                let text = s.as_ref().and_then(|s| s.readable(&self.room_id, m.body.as_deref())).unwrap_or_default();
                let uid = m.user_id.clone().unwrap_or_default();
                let who = if uid == me { "You".to_string() } else { app.user_name(&uid) };
                format!("{who} · {}: {}", day_line(m.created_at), text.replace('\n', " ")).into()
            })
            .collect();
        *self.search_hit_ids.borrow_mut() = hits.into_iter().map(|m| m.id.unwrap_or_default()).collect();
        self.win.set_search_hits(ModelRc::new(VecModel::from(items)));
    }

    /// Bring a message into view and mark it for a moment (older history loads first if it is not here yet).
    pub fn jump(self: &Rc<Self>, app: &Rc<App>, id: &str) {
        let here = self.messages.borrow().iter().any(|m| m.id.as_deref() == Some(id));
        if !here {
            let Some(s) = app.session() else { return };
            let room = self.room_id.clone();
            let id = id.to_string();
            tokio::spawn(async move {
                let found = s.go_to(&room, &id).await.unwrap_or_else(|e| {
                    log::warn!("going to a message: {e}");
                    false
                });
                ui(move |app| {
                    if let Some(c) = app.convs.borrow().get(&room).cloned() {
                        c.take_held(&s);
                        c.rebuild(app);
                        if found {
                            // the new rows have to be there before one of them can say where it is
                            let (w, a) = (Rc::downgrade(&c), Rc::downgrade(app));
                            slint::Timer::single_shot(std::time::Duration::from_millis(40), move || {
                                if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                                    if c.messages.borrow().iter().any(|m| m.id.as_deref() == Some(id.as_str())) {
                                        c.jump(&app, &id);
                                    }
                                }
                            });
                        }
                    }
                });
            });
            return;
        }
        *self.jump_to.borrow_mut() = Some(id.to_string());
        self.rebuild(app);
        let w = Rc::downgrade(self);
        let a = Rc::downgrade(app);
        slint::Timer::single_shot(std::time::Duration::from_millis(1200), move || {
            if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                *c.jump_to.borrow_mut() = None;
                c.rebuild(&app);
            }
        });
    }

    /// A click on a message picks it (or unpicks it); with one picked, its actions open beside it.
    fn tapped(&self, app: &App, i: usize, p: slint::LogicalPosition) {
        let Some(id) = self.message_id(i) else { return };
        {
            let mut picked = self.picked.borrow_mut();
            if let Some(k) = picked.iter().position(|x| *x == id) {
                picked.remove(k);
            } else {
                picked.push(id.clone());
            }
        }
        self.show_picks(app);
        let picked = self.picked.borrow().clone();
        if picked.len() == 1 {
            let row = self.row_ids.borrow().iter().position(|r| r.as_deref() == Some(picked[0].as_str()));
            if let Some(row) = row {
                if picked[0] == id {
                    self.win.set_menu_at(p);
                }
                self.win.set_menu_index(row as i32);
            }
        } else {
            self.win.set_menu_index(-1);
        }
    }

    /// Marks the picked rows and updates the selection bar.
    fn show_picks(&self, app: &App) {
        let picked = self.picked.borrow();
        let ids = self.row_ids.borrow();
        for (r, rid) in ids.iter().enumerate() {
            let on = rid.as_ref().map(|x| picked.contains(x)).unwrap_or(false);
            if let Some(mut m) = self.model.row_data(r) {
                if m.highlight != on {
                    m.highlight = on;
                    self.model.set_row_data(r, m);
                }
            }
        }
        let me = app.me_id();
        let own = picked.iter().any(|id| self.message(id).map(|m| m.user_id.as_deref() == Some(me.as_str()) && m.deleted_at.is_none()).unwrap_or(false));
        self.win.set_picked_own(own);
        self.win.set_picked_count(picked.len() as i32);
    }

    fn clear_picks(&self) {
        if self.picked.borrow().is_empty() {
            return;
        }
        self.picked.borrow_mut().clear();
        for r in 0..self.model.row_count() {
            if let Some(mut m) = self.model.row_data(r) {
                if m.highlight {
                    m.highlight = false;
                    self.model.set_row_data(r, m);
                }
            }
        }
        self.win.set_picked_count(0);
        self.win.set_picked_own(false);
        self.win.set_menu_index(-1);
    }

    /// The selection bar: Reply (one), Copy, Forward, Delete (yours).
    fn picked_action(self: &Rc<Self>, app: &Rc<App>, action: &str) {
        let picked = self.picked.borrow().clone();
        if picked.is_empty() {
            return;
        }
        let Some(s) = app.session() else { return };
        let row_of = |id: &str| self.row_ids.borrow().iter().position(|r| r.as_deref() == Some(id));
        match action {
            "reply" => {
                if let Some(r) = row_of(&picked[0]) {
                    self.clear_picks();
                    self.message_action(app, r, "reply");
                }
            }
            "copy" => {
                // in the order they were said
                let mut ms: Vec<Message> = picked.iter().filter_map(|id| self.message(id)).collect();
                ms.sort_by_key(|m| m.created_at);
                let text: Vec<String> = ms.iter().map(|m| s.readable(&self.room_id, m.body.as_deref()).unwrap_or_default()).collect();
                crate::clipboard::set_text(self.win.window(), &text.join("\n"));
                self.clear_picks();
            }
            "forward" => {
                let me = app.me_id();
                let rooms: Vec<Room> = s.visible_rooms();
                let names: Vec<SharedString> = rooms.iter().map(|r| r.title(&me).into()).collect();
                *self.list_targets.borrow_mut() = rooms.iter().map(|r| r.id.clone().unwrap_or_default()).collect();
                self.win.set_list_title("Forward to".into());
                self.win.set_list_items(ModelRc::new(VecModel::from(names)));
                self.win.set_list_key(format!("forward:{}", picked.join(",")).into());
                self.win.set_list_open(true);
                self.clear_picks();
            }
            "delete" => {
                let me = app.me_id();
                let mine: Vec<String> = picked
                    .iter()
                    .filter(|id| self.message(id).map(|m| m.user_id.as_deref() == Some(me.as_str())).unwrap_or(false))
                    .cloned()
                    .collect();
                if mine.is_empty() {
                    return;
                }
                let n = mine.len();
                self.win.set_ask_title(if n == 1 { "Delete this message for everyone?".to_string() } else { format!("Delete {n} messages for everyone?") }.into());
                self.win.set_ask_confirm("Delete".into());
                self.win.set_ask_key(format!("delete:{}", mine.join(",")).into());
                self.win.set_ask_open(true);
                self.clear_picks();
            }
            _ => {}
        }
    }

    fn asked(self: &Rc<Self>, app: &Rc<App>, key: &str) {
        let Some(s) = app.session() else { return };
        if let Some(ids) = key.strip_prefix("delete:") {
            let ids: Vec<String> = ids.split(',').map(String::from).collect();
            tokio::spawn(async move {
                for id in ids {
                    let _ = s.api().delete_message(&id).await;
                }
            });
        } else if key == "leave" {
            let room = self.room_id.clone();
            tokio::spawn(async move {
                let _ = s.api().leave_room(&room).await;
                let _ = s.refresh_rooms().await;
                ui(move |app| {
                    if let Some(c) = app.convs.borrow_mut().remove(&room) {
                        let _ = c.win.hide();
                    }
                });
            });
        } else if key == "block" {
            if let Some(other) = self.room(app).and_then(|r| r.other_member(&app.me_id()).and_then(|m| m.id.clone())) {
                tokio::spawn(async move {
                    let _ = s.api().block(&other).await;
                    ui(|app| app.reload_everything());
                });
            }
        } else if key == "pins-clear" {
            self.forget_pins(app, None);
        } else if key == "clear" {
            self.messages.borrow_mut().clear();
            self.extra_lines.borrow_mut().clear();
            self.nudges.borrow_mut().clear();
            s.to_newest(&self.room_id);
            s.with_store(&self.room_id, |st| st.clear());
            self.win.set_in_past(false);
            self.rebuild(app);
        }
    }

    fn list_picked(self: &Rc<Self>, app: &Rc<App>, key: &str, i: usize) {
        let Some(s) = app.session() else { return };
        if let Some(ids) = key.strip_prefix("forward:") {
            let Some(target) = self.list_targets.borrow().get(i).cloned() else { return };
            let ids: Vec<String> = ids.split(',').map(String::from).collect();
            tokio::spawn(async move {
                for id in ids {
                    let _ = s.api().forward_message(&id, &target).await;
                }
            });
        } else if key == "pins" {
            // jump: show that message by searching for it
            if let Some(m) = self.pinned.borrow().get(i) {
                let body = s.readable(&self.room_id, m.body.as_deref()).unwrap_or_default();
                *self.search.borrow_mut() = body.chars().take(40).collect();
                self.rebuild(app);
            }
        } else if key == "shared" {
            if let Some((mi, ai)) = self.list_targets.borrow().get(i).and_then(|t| {
                let (a, b) = t.split_once(':')?;
                Some((a.to_string(), b.parse::<usize>().ok()?))
            }) {
                if let Some(m) = self.message(&mi) {
                    if let Some(a) = m.attachments.and_then(|v| v.get(ai).cloned()) {
                        open_file(app, &self.room_id, a, false);
                    }
                }
            }
        } else if key == "invite" {
            let Some(target) = self.list_targets.borrow().get(i).cloned() else { return };
            let room = self.room_id.clone();
            tokio::spawn(async move {
                let _ = s.api().add_members(&room, &[target]).await;
                let _ = s.refresh_rooms().await;
            });
        }
    }

    /// The Pins popup: the chat's pins now, then my pinned history (closed banners), fetched fresh from the server.
    fn show_pins(self: &Rc<Self>, app: &Rc<App>) {
        self.fill_pins(app, vec![]);
        self.win.set_pins_open(true);
        self.refresh_pin_history(app);
    }

    fn pin_row(&self, app: &App, m: &Message, meta: String) -> PinRow {
        let uid = m.user_id.clone().unwrap_or_default();
        let who = if uid == app.me_id() { "You".to_string() } else { app.user_name(&uid) };
        let body = hearth_core::format::one_line(&app.session().and_then(|s| s.readable(&self.room_id, m.body.as_deref())).unwrap_or_default());
        let has_pic = m.attachments.as_ref().map_or(false, |a| !a.is_empty());
        let text = if !body.trim().is_empty() { body } else if has_pic { "Attachment".into() } else { "Message".into() };
        let colour = app.user(&uid).and_then(|u| u.avatar_color.clone());
        PinRow {
            id: m.id.clone().unwrap_or_default().into(),
            text: text.into(),
            meta: format!("{who} · {meta}").into(),
            letter: letter(&who).into(),
            fill: name_colour(&who, colour.as_deref()),
        }
    }

    fn fill_pins(&self, app: &App, history: Vec<hearth_core::models::PinHistoryItem>) {
        let day = |ms: i64| Local.timestamp_millis_opt(ms).single().map(|d| d.format("%b %-d").to_string()).unwrap_or_default();
        let now: Vec<PinRow> = self.pinned.borrow().iter().map(|m| self.pin_row(app, m, day(m.created_at))).collect();
        let hist: Vec<PinRow> = history
            .iter()
            .filter_map(|h| h.message.as_ref().map(|m| self.pin_row(app, m, format!("closed {}", day(h.closed_at)))))
            .collect();
        self.win.set_pins_now(ModelRc::new(VecModel::from(now)));
        self.win.set_pins_history(ModelRc::new(VecModel::from(hist)));
    }

    fn refresh_pin_history(self: &Rc<Self>, app: &Rc<App>) {
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        tokio::spawn(async move {
            let Ok((items, closed)) = s.api().pin_history(&room).await else { return };
            s.set_pins_closed(&room, closed);
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    c.fill_pins(app, items);
                    c.update_pinned_line(app);
                }
            });
        });
    }

    /// Empty one entry of my pinned history (or all of this chat's). The banner stays closed either way.
    fn forget_pins(self: &Rc<Self>, app: &Rc<App>, id: Option<String>) {
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        tokio::spawn(async move {
            let _ = s.api().purge_pins(&room, id.as_deref()).await;
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    c.refresh_pin_history(app);
                }
            });
        });
    }

    /// My pinned history changed on another device (or here): redraw the banner, and the popup if it is open.
    pub fn pin_history_changed(self: &Rc<Self>, app: &Rc<App>) {
        self.update_pinned_line(app);
        if self.win.get_pins_open() {
            self.refresh_pin_history(app);
        }
    }

    fn show_shared(&self, app: &Rc<App>) {
        let title = self.room(app).map(|r| r.title(&app.me_id())).unwrap_or_default();
        crate::shared::open(app, &self.room_id, &title);
    }

    fn show_invite(&self, app: &App) {
        let members: Vec<String> = self.room(app).and_then(|r| r.members).unwrap_or_default().into_iter().filter_map(|m| m.id).collect();
        let d = app.data.borrow();
        let mut people: Vec<(String, String)> = d
            .contacts
            .iter()
            .filter(|id| !members.contains(id))
            .map(|id| (id.clone(), d.users.get(id).map(|u| u.name().to_string()).unwrap_or_default()))
            .collect();
        people.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        *self.list_targets.borrow_mut() = people.iter().map(|p| p.0.clone()).collect();
        let items: Vec<SharedString> = people.into_iter().map(|p| p.1.into()).collect();
        self.win.set_list_title("Invite".into());
        self.win.set_list_items(ModelRc::new(VecModel::from(items)));
        self.win.set_list_key("invite".into());
        self.win.set_list_open(true);
    }

    fn peer_action(self: &Rc<Self>, app: &Rc<App>, action: &str) {
        match action {
            "profile" => {
                if let Some(other) = self.room(app).and_then(|r| r.other_member(&app.me_id()).and_then(|m| m.id.clone())) {
                    let u = app.user(&other);
                    if let Some(u) = u {
                        let mut items: Vec<SharedString> = vec![format!("@{}", u.username.clone().unwrap_or_default()).into()];
                        if let Some(m) = u.status_message.clone().filter(|m| !m.is_empty()) {
                            items.push(m.into());
                        }
                        self.win.set_list_title(u.name().into());
                        self.win.set_list_items(ModelRc::new(VecModel::from(items)));
                        self.win.set_list_key("profile".into());
                        self.win.set_list_open(true);
                    }
                }
            }
            // a mute may have run out since the menu was last open
            "opened" => self.refresh_header(app),
            "mute:off" | "mute:hour" | "mute:8-hours" | "mute:week" | "mute:ever" => {
                if let Some(s) = app.session() {
                    let room = self.room_id.clone();
                    let until = mute_until(&action["mute:".len()..], chrono::Utc::now().timestamp_millis());
                    tokio::spawn(async move {
                        let r = s.api().set_room_muted(&room, until).await;
                        room_changed(s, room, r.err()).await;
                    });
                }
            }
            "notify:all" | "notify:mentions" | "notify:none" => {
                if let Some(s) = app.session() {
                    let (room, level) = (self.room_id.clone(), action["notify:".len()..].to_string());
                    tokio::spawn(async move {
                        let r = s.api().set_room_notify_level(&room, &level).await;
                        room_changed(s, room, r.err()).await;
                    });
                }
            }
            "clear" => {
                self.win.set_ask_title("Clear this chat's history on this computer?".into());
                self.win.set_ask_confirm("Clear".into());
                self.win.set_ask_key("clear".into());
                self.win.set_ask_open(true);
            }
            "leave" => {
                self.win.set_ask_title("Leave this group?".into());
                self.win.set_ask_confirm("Leave".into());
                self.win.set_ask_key("leave".into());
                self.win.set_ask_open(true);
            }
            "block" => {
                if self.win.get_blocked() {
                    if let (Some(s), Some(other)) = (app.session(), self.room(app).and_then(|r| r.other_member(&app.me_id()).and_then(|m| m.id.clone()))) {
                        tokio::spawn(async move {
                            let _ = s.api().unblock(&other).await;
                            ui(|app| app.reload_everything());
                        });
                    }
                } else {
                    self.win.set_ask_title("Block this contact?".into());
                    self.win.set_ask_confirm("Block".into());
                    self.win.set_ask_key("block".into());
                    self.win.set_ask_open(true);
                }
            }
            "settings" => {
                crate::group::open(app, &self.room_id);
            }
            _ => {}
        }
    }

    fn open_attachment(&self, app: &Rc<App>, i: usize, j: usize, save: bool) {
        let Some(id) = self.message_id(i) else { return };
        let Some(m) = self.message(&id) else { return };
        let Some(a) = m.attachments.and_then(|v| v.get(j).cloned()) else { return };
        if !save && matches!(kind_of(&a), "voice" | "audio") {
            play_voice(app, &self.room_id, a);
            return;
        }
        let kind = crate::media::kind(&a);
        if !save && (kind.visual() || kind.document()) && !runs(&crate::media::safe_name(a.filename.as_deref().unwrap_or("file"))) {
            let item = MediaItem { attachment: a, created_at: m.created_at, message_id: m.id, user_id: m.user_id };
            crate::viewer::open(app, &self.room_id, item);
            return;
        }
        open_file(app, &self.room_id, a, save);
    }

    fn attachment_key(&self, _app: &App, i: usize, j: usize) -> Option<String> {
        let id = self.message_id(i)?;
        self.message(&id)?.attachments?.get(j)?.id.clone()
    }

    /// Every 100 ms: the recording's time and bars, and the voice notes' play state.
    fn voice_tick(&self) {
        if let Some(r) = self.recorder.borrow().as_ref() {
            let mut lv = self.rec_levels.borrow_mut();
            lv.push(r.take_level());
            if lv.len() > 120 {
                lv.remove(0);
            }
            self.win.set_rec_levels(ModelRc::new(VecModel::from(lv.clone())));
            self.win.set_rec_time(crate::voice::clock(r.started.elapsed().as_secs_f32().floor()).into());
        }
        let st = crate::voice::player().state();
        let before = self.voice_seen.borrow().clone();
        if st == before {
            return;
        }
        *self.voice_seen.borrow_mut() = st.clone();
        let info = self.voice_info.borrow();
        for i in 0..self.model.row_count() {
            let Some(m) = self.model.row_data(i) else { continue };
            for j in 0..m.attachments.row_count() {
                let Some(mut a) = m.attachments.row_data(j) else { continue };
                if (a.kind != "voice" && a.kind != "audio") || (a.key != st.id.as_str() && a.key != before.id.as_str()) {
                    continue;
                }
                voice_fields(&mut a, &info, &st);
                m.attachments.set_row_data(j, a);
            }
        }
    }

    /// Says in the chat, as its newest line, who else has voice notes off. False when nobody has.
    fn say_voice_notes_off(self: &Rc<Self>, app: &Rc<App>) -> bool {
        let me = app.me_id();
        let Some(room) = self.room(app) else { return false };
        let others: Vec<_> = room.members.unwrap_or_default().into_iter().filter(|m| m.id.as_deref() != Some(me.as_str())).map(|m| m.id.as_deref().and_then(|id| app.user(id)).unwrap_or(m)).collect();
        let Some(line) = hearth_core::models::voice_notes_off_line(others.iter()) else { return false };
        // said again, the line moves down instead of piling up
        self.extra_lines.borrow_mut().retain(|(_, text)| *text != line);
        self.system_line(app, &line);
        self.win.invoke_scroll_to_end();
        true
    }

    fn mic_start(self: &Rc<Self>, app: &Rc<App>) {
        if self.recorder.borrow().is_some() || app.me().voice_notes_off() {
            return;
        }
        // in a group the others still get it
        if self.say_voice_notes_off(app) && !self.win.get_is_group() {
            return;
        }
        let mic = app.prefs.borrow().mic.clone();
        match crate::voice::Recorder::start(mic) {
            Ok(r) => {
                self.rec_levels.borrow_mut().clear();
                self.win.set_rec_levels(ModelRc::default());
                self.win.set_rec_time("0:00".into());
                *self.recorder.borrow_mut() = Some(r);
                *self.recording_seen.borrow_mut() = app.session().map(|s| s.sending(&self.room_id, hearth_core::sending::RECORDING));
                self.win.set_recording(true);
            }
            Err(e) => {
                log::warn!("microphone: {e}");
                self.win.set_notice("The microphone could not start.".into());
            }
        }
    }

    fn mic_send(&self, app: &App) {
        let Some(r) = self.recorder.borrow_mut().take() else { return };
        self.win.set_recording(false);
        // kept until the note itself is announced, so the line changes instead of going away in between
        let _seen = self.recording_seen.borrow_mut().take();
        if let Some(wav) = r.finish() {
            let name = format!("voice-{}.wav", chrono::Utc::now().timestamp_millis());
            self.send_bytes(app, wav, name, "audio/wav".into());
            self.win.invoke_scroll_to_end();
        }
    }

    pub fn start_call(self: &Rc<Self>, app: &Rc<App>) {
        crate::calls::start(app, &self.room_id);
    }
}

/// The line above the message box: who is sending what, then who is typing.
fn busy_line(sending: &[(String, String)], typing: &[String]) -> String {
    let doing = hearth_core::sending::doing;
    let mut line = match sending {
        [] => String::new(),
        [(name, what)] => format!("{name} is {}...", doing(what)),
        [(a, x), (b, y)] => format!("{a} and {b} are {}...", if x == y { doing(x) } else { "sending files" }),
        _ => "Several people are sending files...".into(),
    };
    let typing = match typing {
        [] => String::new(),
        [name] => format!("{name} is typing..."),
        [a, b] => format!("{a} and {b} are typing..."),
        _ => "Several people are typing...".into(),
    };
    if !line.is_empty() && !typing.is_empty() {
        line.push(' ');
    }
    line + &typing
}

/// Downloads an attachment and opens it with the system app (or asks where to save it).
/// Plays or pauses a voice note; another one that was playing stops.
pub fn play_voice(app: &App, room: &str, a: CoreAttachment) {
    let Some(key) = a.id.clone() else { return };
    let p = crate::voice::player();
    let st = p.state();
    if st.id == key && !st.failed {
        if !st.loading {
            p.toggle();
        }
        return;
    }
    let Some(s) = app.session() else { return };
    p.loading(&key);
    let room = room.to_string();
    tokio::spawn(async move {
        match crate::blob::fetch(&s, &room, &a, |_, _| {}).await {
            Ok(Some(bytes)) => crate::voice::player().load(&key, bytes, !a.is_voice()),
            _ => crate::voice::player().failed(&key),
        }
    });
}

/// The end of a mute for one of the menu's choices, in the server's words (None: not muted).
pub fn mute_until(choice: &str, now_ms: i64) -> Option<i64> {
    const HOUR: i64 = 60 * 60_000;
    match choice {
        "hour" => Some(now_ms + HOUR),
        "8-hours" => Some(now_ms + 8 * HOUR),
        "week" => Some(now_ms + 7 * 24 * HOUR),
        "ever" => Some(hearth_core::models::MUTED_FOREVER),
        _ => None,
    }
}

/// Why a change to a chat did not work. An older hearth-server has no routes for muting, notifying or passing a group on.
pub fn refusal(e: &hearth_core::error::Error) -> String {
    if e.is_not_found() { "This server can't do that yet.".to_string() } else { friendly(e) }
}

/// After changing how a chat reaches me: show the room as the server now has it, or say why it did not work.
pub async fn room_changed(s: hearth_core::session::Session, room: String, failed: Option<hearth_core::error::Error>) {
    let _ = s.refresh_rooms().await;
    if let Some(e) = failed.map(|e| refusal(&e)) {
        ui(move |app| match app.convs.borrow().get(&room) {
            Some(c) => c.win.set_notice(e.into()),
            None => app.alert(&e, ""),
        });
    }
}

/// A bigger picture is not loaded by itself, only when it is opened.
pub const PICTURE_MAX: i64 = 200 << 20;

thread_local! {
    /// Files being fetched: attachment id -> how far, 0 to 1 (UI thread).
    static DOWNLOADS: RefCell<HashMap<String, f32>> = RefCell::default();
}

fn download_fraction(done: u64, total: Option<u64>, size: i64) -> f32 {
    match total.filter(|t| *t > 0).unwrap_or(size.max(0) as u64) {
        0 => 0.0,
        t => (done as f32 / t as f32).clamp(0.0, 1.0),
    }
}

/// Moves the bar on a file's tile; None: the file is here (or failed), no bar.
fn show_download(room: &str, key: &str, at: Option<f32>) {
    let (room, key) = (room.to_string(), key.to_string());
    ui(move |app| {
        DOWNLOADS.with(|d| match at {
            Some(f) => d.borrow_mut().insert(key.clone(), f),
            None => d.borrow_mut().remove(&key),
        });
        let Some(c) = app.convs.borrow().get(&room).cloned() else { return };
        for m in c.model.iter() {
            for (j, mut a) in m.attachments.iter().enumerate() {
                if a.key == key.as_str() {
                    a.progress = at.unwrap_or(-1.0);
                    m.attachments.set_row_data(j, a);
                }
            }
        }
    });
}

pub fn open_file(app: &App, room_id: &str, a: CoreAttachment, save: bool) {
    // A received program is never started from the chat: it can only be saved.
    let save = save || runs(&crate::media::safe_name(a.filename.as_deref().unwrap_or("file")));
    let Some(s) = app.session() else { return };
    let room = room_id.to_string();
    tokio::spawn(async move {
        let name = crate::media::safe_name(a.filename.as_deref().unwrap_or("file"));
        let key = a.id.clone().unwrap_or_default();
        show_download(&room, &key, Some(0.0));
        let mut shown = Instant::now();
        let r = crate::blob::fetch(&s, &room, &a, |done, total| {
            if shown.elapsed().as_millis() >= 100 {
                shown = Instant::now();
                show_download(&room, &key, Some(download_fraction(done, total, a.size)));
            }
        });
        let r = r.await;
        show_download(&room, &key, None);
        let Ok(Some(bytes)) = r else { return };
        let path = if save {
            match crate::files::save(&name, Default::default()).await {
                Some(f) => f,
                None => return,
            }
        } else {
            let dir = hearth_core::store::data_dir().join("downloads");
            let _ = std::fs::create_dir_all(&dir);
            dir.join(&name)
        };
        if std::fs::write(&path, bytes).is_ok() && !save {
            crate::files::open(path);
        }
    });
}

/// File types the system would run, or that run something, when they are opened.
pub fn runs(name: &str) -> bool {
    const TYPES: &[&str] = &[
        "exe", "com", "scr", "pif", "bat", "cmd", "msi", "msp", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "application", "ps1", "psm1", "psc1", "vb", "vbs", "vbe", "js",
        "jse", "ws", "wsf", "wsh", "wsc", "sct", "hta", "cpl", "msc", "lnk", "url", "website", "scf", "reg", "inf", "jar", "jnlp", "gadget", "chm", "hlp", "settingcontent-ms",
        "search-ms", "library-ms", "iso", "img", "vhd", "vhdx", "dll", "sys", "xll", "xlam", "docm", "xlsm", "pptm", "dotm", "xltm", "potm", "ppam", "ppsm", "sldm", "one", "rdp", "py", "pyw",
        "sh", "bash", "run", "bin", "desktop", "appimage", "deb", "rpm", "flatpakref", "flatpak", "snap", "command", "app",
    ];
    let name = name.to_lowercase();
    name.rsplit_once('.').is_some_and(|(_, ext)| TYPES.contains(&ext.trim()))
}

pub fn status_word(s: Option<&str>) -> &'static str {
    match s {
        Some("online") => "online",
        Some("busy") => "busy",
        Some("away") => "away",
        _ => "offline",
    }
}

/// Two rows show the same thing (the reaction and attachment lists are new models on every rebuild, so compare
/// what they hold).
fn same_msg(a: &Msg, b: &Msg) -> bool {
    fn same_list<T: Clone + PartialEq + 'static>(x: &slint::ModelRc<T>, y: &slint::ModelRc<T>) -> bool {
        use slint::Model;
        x.row_count() == y.row_count() && x.iter().zip(y.iter()).all(|(p, q)| p == q)
    }
    let strip = |m: &Msg| Msg { reactions: Default::default(), attachments: Default::default(), blocks: Default::default(), ..m.clone() };
    strip(a) == strip(b) && same_list(&a.reactions, &b.reactions) && same_list(&a.attachments, &b.attachments) && same_list(&a.blocks, &b.blocks)
}

/// The web links in a message body, or `None` when it has none.
pub fn find_links(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let start = ["https://", "http://", "www."].iter().filter_map(|p| rest.find(p)).min();
        let Some(st) = start else { break };
        let a = i + st;
        // a link starts a word
        if a > 0 && !text[..a].ends_with(|c: char| c.is_whitespace() || "([<\"'".contains(c)) {
            i = a + 1;
            while !text.is_char_boundary(i) { i += 1; }
            continue;
        }
        let mut b = a + text[a..].find(char::is_whitespace).unwrap_or(text.len() - a);
        // trailing punctuation is not part of the link
        while b > a && text[..b].ends_with(|c: char| ".,;:!?)]}>'\"".contains(c)) {
            if text[..b].ends_with(')') && text[a..b].contains('(') { break; }
            b -= 1;
        }
        if b - a > 4 { out.push((a, b)); }
        i = b.max(a + 1);
        while i < text.len() && !text.is_char_boundary(i) { i += 1; }
    }
    out
}

/// Pasting text copied from a page or a document keeps its formatting, and a copied picture opens in the send window; false leaves the
/// paste to the text field.
pub fn wire_paste(win: &ConversationWindow, room: &str) {
    crate::files::takes_drops(win, room);
    let (w, id) = (win.as_weak(), room.to_string());
    win.on_paste_picture(move || {
        let (Some(win), Some(p)) = (w.upgrade(), crate::clipboard::picture()) else { return false };
        let (room, to) = (id.clone(), win.get_peer_name().to_string());
        // the window that opens takes the focus, so not while this key is still handled
        slint::Timer::single_shot(std::time::Duration::ZERO, move || crate::send::open(&room, &to, vec![crate::send::pasted(p)], crate::prefs::Prefs::load().send_hd));
        true
    });
    let w = win.as_weak();
    win.on_paste_formatted(move |from, to| {
        let (Some(win), Some(t)) = (w.upgrade(), crate::clipboard::formatted()) else { return false };
        let mut text = win.get_draft().to_string();
        let (from, to) = (from.max(0) as usize, to.max(0) as usize);
        if text.get(from..to).is_none() { return false; }
        text.replace_range(from..to, &t);
        win.set_draft(text.into());
        win.invoke_set_caret((from + t.len()) as i32);
        true
    });
}

/// The body in the pieces the bubble draws: words in their styles with links clickable and @names standing out (a name opens
/// that person), lists, headings, quotes and code. Empty when it is just plain words.
pub fn blocks_of(body: &str, people: &[crate::mentions::Person]) -> Vec<MsgBlock> {
    use hearth_core::format::{self, Kind};
    let blocks = format::parse(body);
    let named = !people.is_empty() && crate::mentions::split(body, people).iter().any(|p| p.person.is_some());
    if format::is_plain(&blocks) && !named {
        // a backslash can still have been dropped, so only untouched words take the short way
        if blocks.len() == 1 && blocks[0].plain() == body.replace("\r\n", "\n") {
            return vec![];
        }
    }
    blocks
        .iter()
        .map(|b| MsgBlock {
            kind: match b.kind {
                Kind::Text => 0,
                Kind::Heading(n) => n as i32,
                Kind::Item => 4,
                Kind::Quote => 5,
                Kind::Code => 6,
                Kind::Rule => 7,
            },
            marker: b.marker.as_str().into(),
            level: b.level as i32,
            gap: b.gap,
            code: if b.kind == Kind::Code { b.plain().into() } else { SharedString::new() },
            mono: if b.kind == Kind::Code { crate::emoji_font::mono() } else { Default::default() },
            rich: if b.kind == Kind::Code { Default::default() } else { rich(&b.spans, matches!(b.kind, Kind::Heading(_)), people) },
        })
        .collect()
}

/// Spans as Slint's rich text. It is only built from markdown, so every symbol in the words is escaped and a word joiner
/// (invisible) stands between touching styles, which markdown would otherwise read as one.
fn rich(spans: &[hearth_core::format::Span], heading: bool, people: &[crate::mentions::Person]) -> slint::StyledText {
    const JOIN: &str = "&#8288;";
    fn esc(t: &str) -> String {
        let mut o = String::with_capacity(t.len());
        for c in t.chars() {
            if c.is_ascii_punctuation() { o.push('\\'); }
            o.push(c);
        }
        o
    }
    fn code(t: &str) -> String {
        let longest = t.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        let f = "`".repeat(longest + 1);
        let pad = if t.starts_with(['`', ' ']) || t.ends_with(['`', ' ']) { " " } else { "" };
        format!("{f}{pad}{t}{pad}{f}")
    }
    let mut md = String::new();
    let mut fresh = true; // at the start of a line
    let mut add = |piece: &str, s: &hearth_core::format::Span, link: Option<&str>| {
        for (n, line) in piece.split('\n').enumerate() {
            if n > 0 {
                // an empty line keeps its height
                if fresh { md.push('\u{a0}'); }
                md.push_str("  \n");
                fresh = true;
            }
            if line.is_empty() { continue; }
            let core = line.trim_matches(' ');
            let lead = line.len() - line.trim_start_matches(' ').len();
            // spaces that open a line would vanish or start a code block
            md.push_str(&(if fresh { "\u{a0}" } else { " " }).repeat(lead));
            if core.is_empty() { fresh = false; continue; }
            let bold = s.bold || heading;
            let mut t = if s.code { code(core) } else { esc(core) };
            if bold { t = format!("**{t}**"); }
            if s.italic { t = format!("*{t}*"); }
            if s.strike { t = format!("~~{t}~~"); }
            if let Some(l) = link { t = format!("[{t}](<{}>)", l.replace('<', "%3C").replace('>', "%3E").replace(' ', "%20").replace('\\', "%5C")); }
            if !md.is_empty() && !md.ends_with([' ', '\n', '\u{a0}']) { md.push_str(JOIN); }
            md.push_str(&t);
            md.push_str(&" ".repeat(line.len() - lead - core.len()));
            fresh = false;
        }
    };
    for s in spans {
        if s.code || s.link.is_some() {
            add(&s.text, s, s.link.as_deref());
            continue;
        }
        for piece in crate::mentions::split(&s.text, people) {
            match piece.person {
                Some(id) => add(&piece.text, s, Some(&format!("mention:{id}"))),
                None => add(&piece.text, s, None),
            }
        }
    }
    slint::StyledText::from_markdown(&md).unwrap_or_else(|_| slint::StyledText::from_plain_text(&spans.iter().map(|s| s.text.as_str()).collect::<String>()))
}

#[cfg(test)]
mod link_tests {
    #[test]
    fn a_download_shows_how_far_it_is() {
        use super::download_fraction as f;
        assert_eq!(f(50, Some(200), 0), 0.25);
        assert_eq!(f(50, None, 100), 0.5); // the server did not say: the attachment's own size
        assert_eq!(f(50, None, 0), 0.0);
        assert_eq!(f(300, Some(200), 0), 1.0);
    }

    #[test]
    fn a_mute_ends_when_its_choice_says() {
        assert_eq!(super::mute_until("hour", 10), Some(3_600_010));
        assert_eq!(super::mute_until("8-hours", 0), Some(28_800_000));
        assert_eq!(super::mute_until("week", 0), Some(604_800_000));
        assert_eq!(super::mute_until("ever", 10), Some(-1));
        assert_eq!(super::mute_until("off", 10), None);
    }

    #[test]
    fn finds_links() {
        let t = "see https://example.com/a?b=1, and (www.test.org) not-a-link.com";
        let l: Vec<&str> = super::find_links(t).iter().map(|(a, b)| &t[*a..*b]).collect();
        assert_eq!(l, vec!["https://example.com/a?b=1", "www.test.org"]);
        assert_eq!(super::blocks_of(t, &[]).len(), 1);
        assert!(super::blocks_of("plain text 2*3*4\n\n- ", &[]).is_empty());
    }
}

#[cfg(test)]
mod nudge_tests {
    use super::*;

    fn run(seq: &[(&str, i64)]) -> Vec<String> {
        let (mut lines, mut nudges) = (vec![], HashMap::new());
        for (who, at) in seq {
            add_nudge(&mut lines, &mut nudges, who, who, *at, 1);
        }
        lines.into_iter().map(|(_, t)| t).collect()
    }

    #[test]
    fn back_and_forth_keeps_one_line_each() {
        assert_eq!(run(&[("B", 0), ("You", 1_000), ("B", 2_000)]), ["You sent a nudge", "B sent a nudge \u{00D7}2"]);
        assert_eq!(run(&[("B", 0), ("You", 1_000), ("B", 2_000), ("You", 3_000)]), ["B sent a nudge \u{00D7}2", "You sent a nudge \u{00D7}2"]);
    }

    #[test]
    fn nudges_that_came_together_all_count() {
        let (mut lines, mut nudges) = (vec![], HashMap::new());
        add_nudge(&mut lines, &mut nudges, "B", "B", 0, 3);
        add_nudge(&mut lines, &mut nudges, "B", "B", 50, 4);
        assert_eq!(lines, [(50, "B sent a nudge \u{00D7}7".to_string())]);
    }

    #[test]
    fn my_clicks_count_once_and_my_other_devices_too() {
        let (own, t) = (OwnNudges::default(), Instant::now());
        own.clicked(t);
        own.clicked(t);
        own.clicked(t);
        assert_eq!(own.came_back(1, t), 0);
        assert_eq!(own.came_back(4, t), 2);
        assert_eq!(own.came_back(1, t), 1);
        // two that never came back, then one from my phone a while later
        own.clicked(t);
        own.clicked(t);
        assert_eq!(own.came_back(1, t + std::time::Duration::from_secs(20)), 1);
    }

    #[test]
    fn the_line_is_renewed_in_place() {
        let row = |kind: &str, body: &str| Msg { kind: kind.into(), body: body.into(), ..Default::default() };
        let model = VecModel::from(vec![row("system", "old"), row("msg", "hi")]);
        let mut ids = vec![None, Some("1".to_string())];
        let bodies = |m: &VecModel<Msg>| m.iter().map(|r| r.body.to_string()).collect::<Vec<_>>();
        assert!(renew_line(&model, &mut ids, None, "A"));
        assert!(renew_line(&model, &mut ids, None, "B"));
        assert!(renew_line(&model, &mut ids, Some("A"), "A2"));
        assert_eq!(bodies(&model), ["old", "hi", "B", "A2"]);
        assert!(renew_line(&model, &mut ids, Some("A2"), "A3"));
        assert_eq!(bodies(&model), ["old", "hi", "B", "A3"]);
        assert_eq!(ids.len(), 4);
        // a line above the last message takes a full rebuild
        assert!(!renew_line(&model, &mut ids, Some("old"), "x"));
        assert_eq!(bodies(&model), ["old", "hi", "B", "A3"]);
    }

    #[test]
    fn a_pause_over_a_minute_starts_a_new_line() {
        assert_eq!(run(&[("B", 0), ("B", 30_000), ("B", 91_000)]), ["B sent a nudge \u{00D7}2", "B sent a nudge"]);
    }
}

#[cfg(test)]
mod open_tests {
    #[test]
    fn programs_are_never_opened_from_the_chat() {
        for n in ["a.exe", "Photo.JPG.scr", "x.LNK", "a.exe. .", "C:\\x\\setup.msi", "run.sh", "game.AppImage"] {
            assert!(super::runs(&crate::media::safe_name(n)), "{n}");
        }
        for n in ["a.pdf", "exe", "notes.txt", "song.mp3", "sheet.xlsx", "archive.zip"] {
            assert!(!super::runs(&crate::media::safe_name(n)), "{n}");
        }
    }
}
