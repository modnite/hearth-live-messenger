//! The details window of a group (ui/group.slint): picture, name and topic, its people, muting and leaving. What anybody else changes
//! shows here at once, because the window is filled again whenever the chat list is. Also the card that takes the message box's place
//! while this computer cannot read an encrypted chat.
use crate::app::{friendly, ui, App};
use crate::convo::status_word;
use crate::pictures::{letter, name_colour};
use crate::{GroupPerson, GroupWindow};
use chrono::{Local, TimeZone};
use hearth_core::e2ee::E2eeStatus;
use hearth_core::error::{Error, Result};
use hearth_core::models::{HearthUser, Room, MUTED_FOREVER};
use hearth_core::session::Session;
use slint::{ComponentHandle, Global, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

struct Details {
    win: GroupWindow,
    room: String,
    /// ticked in "Add people"
    chosen: RefCell<HashSet<String>>,
    /// what the window shows now, so that filling it again with the same things changes nothing
    online: RefCell<Vec<GroupPerson>>,
    offline: RefCell<Vec<GroupPerson>>,
    candidates: RefCell<Vec<GroupPerson>>,
    /// a mute that ends by itself is seen to end
    tick: slint::Timer,
}

thread_local! {
    static OPEN: RefCell<HashMap<String, Rc<Details>>> = RefCell::new(HashMap::new());
}

fn of(room: &str) -> Option<Rc<Details>> {
    OPEN.with(|o| o.borrow().get(room).cloned())
}

fn all() -> Vec<Rc<Details>> {
    OPEN.with(|o| o.borrow().values().cloned().collect())
}

/// The window's own look follows the app's (theme, accent, density).
pub fn each_window(f: impl Fn(crate::H<'_>, crate::T<'_>)) {
    for d in all() {
        f(crate::H::get(&d.win), crate::T::get(&d.win));
    }
}

pub fn close(room: &str) {
    if let Some(d) = OPEN.with(|o| o.borrow_mut().remove(room)) {
        d.tick.stop();
        let _ = d.win.hide();
    }
}

pub fn close_all() {
    for d in all() {
        close(&d.room);
    }
}

/// Opens (or brings forward) the details of a group.
pub fn open(app: &Rc<App>, room: &str) {
    if let Some(d) = of(room) {
        d.fill(app);
        crate::front::raise(&d.win);
        return;
    }
    let Ok(win) = GroupWindow::new() else { return };
    let d = Rc::new(Details {
        win,
        room: room.to_string(),
        chosen: RefCell::default(),
        online: RefCell::default(),
        offline: RefCell::default(),
        candidates: RefCell::default(),
        tick: slint::Timer::default(),
    });
    d.win.set_folded(app.prefs.borrow().collapsed.iter().any(|c| c == crate::convo::GROUP_OFFLINE));
    wire(app, &d);
    if !d.fill(app) {
        return;
    }
    OPEN.with(|o| o.borrow_mut().insert(room.to_string(), d.clone()));
    app.apply_theme();
    crate::front::raise(&d.win);
}

/// Something about the chats or the people changed: the open windows show it. A group I am no longer in closes its window.
pub fn refresh(app: &Rc<App>) {
    for d in all() {
        if !d.fill(app) {
            close(&d.room);
        }
    }
}

fn wire(app: &Rc<App>, d: &Rc<Details>) {
    let room = d.room.clone();
    d.win.on_close_group(move || close(&room));
    let room = d.room.clone();
    d.win.window().on_close_requested(move || {
        close(&room);
        slint::CloseRequestResponse::HideWindow
    });
    let (w, a) = (Rc::downgrade(d), Rc::downgrade(app));
    d.win.on_act(move |what, arg| {
        if let (Some(d), Some(app)) = (w.upgrade(), a.upgrade()) {
            d.act(&app, &what, &arg);
        }
    });
    let (w, a) = (Rc::downgrade(d), Rc::downgrade(app));
    d.win.on_pick(move |id| {
        if let (Some(d), Some(app)) = (w.upgrade(), a.upgrade()) {
            let id = id.to_string();
            {
                let mut chosen = d.chosen.borrow_mut();
                if !chosen.remove(&id) {
                    chosen.insert(id);
                }
            }
            d.fill(&app);
        }
    });
    let (w, a) = (Rc::downgrade(d), Rc::downgrade(app));
    d.win.on_save(move |name, topic| {
        if let (Some(d), Some(app)) = (w.upgrade(), a.upgrade()) {
            let (name, topic) = (name.trim().to_string(), topic.trim().to_string());
            if name.is_empty() {
                return;
            }
            d.run(&app, move |s, room| async move { s.api().update_room(&room, Some(&name), Some(&topic), None).await.map(|_| String::new()) });
        }
    });
    let (w, a) = (Rc::downgrade(d), Rc::downgrade(app));
    d.tick.start(slint::TimerMode::Repeated, Duration::from_secs(20), move || {
        if let (Some(d), Some(app)) = (w.upgrade(), a.upgrade()) {
            d.fill(&app);
        }
    });
}

/// Only the person who made a group manages who is in it; one from before that was recorded is everyone's.
fn can_manage(room: &Room, me: &str) -> bool {
    !room.is_direct() && room.created_by.as_deref().is_none_or(|by| by.is_empty() || by == me)
}

/// What "Mute this chat" shows, and which of the menu's choices that is ("" for a mute that ends by itself).
fn mute_line(room: &Room, now_ms: i64) -> (String, &'static str) {
    match room.muted_until {
        Some(0) | Some(MUTED_FOREVER) => ("Until I turn it off".into(), "ever"),
        Some(until) if until > now_ms => {
            let at = Local.timestamp_millis_opt(until).single().unwrap_or_else(Local::now);
            (format!("Until {}", at.format("%-d %b %H:%M")), "")
        }
        _ => ("Off".into(), "off"),
    }
}

/// Everyone online first (Available, Busy, Away); me first of those with my status.
fn rank(status: &str) -> u8 {
    match status {
        "online" => 0,
        "busy" => 1,
        "away" => 2,
        _ => 3,
    }
}

fn status_label(status: &str) -> &'static str {
    match status {
        "online" => "Available",
        "busy" => "Busy",
        "away" => "Away",
        _ => "Offline",
    }
}

fn person(app: &App, u: &HearthUser) -> GroupPerson {
    let name = u.name().to_string();
    let pic = app.avatar(u.avatar.as_deref());
    GroupPerson {
        id: u.id.clone().unwrap_or_default().into(),
        letter: letter(&name).into(),
        fill: name_colour(&name, u.avatar_color.as_deref()),
        name: name.into(),
        status: status_word(u.status.as_deref()).into(),
        has_picture: pic.is_some(),
        picture: pic.map(|p| p.0).unwrap_or_default(),
        ..Default::default()
    }
}

/// Puts `new` in the window unless it shows exactly that already.
fn show(kept: &RefCell<Vec<GroupPerson>>, new: Vec<GroupPerson>, set: impl FnOnce(ModelRc<GroupPerson>)) {
    if *kept.borrow() != new {
        *kept.borrow_mut() = new.clone();
        set(ModelRc::new(VecModel::from(new)));
    }
}

impl Details {
    /// Shows the group as it is now; false when I am not in it (any more).
    fn fill(&self, app: &Rc<App>) -> bool {
        let Some(room) = app.session().and_then(|s| s.room(&self.room)) else { return false };
        let me = app.me_id();
        let w = &self.win;
        let title = room.title(&me);
        w.set_letter(letter(&title).into());
        w.set_fill(name_colour(&title, None));
        w.set_name(title.into());
        w.set_topic(room.topic.clone().unwrap_or_default().into());
        // the old picture stays until the new one is here
        let pic = app.avatar(room.avatar.as_deref());
        if pic.is_some() || room.avatar.as_deref().unwrap_or("").is_empty() {
            w.set_has_picture(pic.is_some());
            w.set_picture(pic.map(|p| p.0).unwrap_or_default());
        }
        let manage = can_manage(&room, &me);
        w.set_can_manage(manage);
        let members = room.members.clone().unwrap_or_default();
        let mut people: Vec<GroupPerson> = members
            .iter()
            .map(|m| {
                let mut live = m.id.as_deref().and_then(|id| app.user(id)).unwrap_or_else(|| m.clone());
                live.avatar = live.avatar.or_else(|| m.avatar.clone());
                let mut p = person(app, &live);
                p.me = p.id == me.as_str();
                p.maker = m.id.is_some() && m.id == room.created_by;
                p.detail = status_label(&p.status).into();
                if p.me {
                    p.name = "You".into();
                }
                p
            })
            .collect();
        people.sort_by_key(|p| (rank(&p.status), !p.me));
        // a question about somebody who has gone, or that is not mine to answer any more, goes away with them
        let asked = w.get_dialog();
        if (asked == "maker" || asked == "remove") && !(manage && people.iter().any(|p| p.id == w.get_who())) {
            w.set_dialog(Default::default());
        }
        let at = people.iter().position(|p| rank(&p.status) == 3).unwrap_or(people.len());
        let offline = people.split_off(at);
        show(&self.online, people, |m| w.set_online(m));
        show(&self.offline, offline, |m| w.set_offline(m));

        let (value, choice) = mute_line(&room, chrono::Utc::now().timestamp_millis());
        w.set_mute_value(value.into());
        w.set_mute_choice(choice.into());
        let level = room.effective_notify_level();
        w.set_notify_choice(level.into());
        w.set_notify_value(match level { "none" => "Nothing", "mentions" => "Mentions", _ => "All" }.into());

        let inside: HashSet<&str> = members.iter().filter_map(|m| m.id.as_deref()).collect();
        let mut others: Vec<GroupPerson> = {
            let (users, blocked) = {
                let d = app.data.borrow();
                (d.users.clone(), d.blocked.clone())
            };
            users
                .iter()
                .filter(|(id, u)| **id != me && !u.name().is_empty() && !inside.contains(id.as_str()) && !blocked.contains(*id))
                .map(|(_, u)| GroupPerson { detail: u.username.clone().unwrap_or_default().into(), ..person(app, u) })
                .collect()
        };
        others.sort_by_cached_key(|p| (p.name.to_lowercase(), p.id.to_string()));
        let mut chosen = self.chosen.borrow_mut();
        chosen.retain(|id| others.iter().any(|p| p.id == id.as_str()));
        for p in &mut others {
            p.chosen = chosen.contains(p.id.as_str());
        }
        w.set_chosen(chosen.len() as i32);
        show(&self.candidates, others, |m| w.set_candidates(m));
        true
    }

    /// Does something to the group on the server, then shows it as the server has it. A failure, or the text it answers with, shows on top.
    fn run<F, R>(&self, app: &Rc<App>, f: F)
    where
        F: FnOnce(Session, String) -> R + Send + 'static,
        R: Future<Output = Result<String>> + Send + 'static,
    {
        let Some(s) = app.session() else { return };
        self.win.set_notice(Default::default());
        let room = self.room.clone();
        tokio::spawn(async move {
            let r = f(s.clone(), room.clone()).await;
            let _ = s.refresh_rooms().await;
            let text = r.unwrap_or_else(|e| crate::convo::refusal(&e));
            ui(move |app| {
                refresh(app);
                if let Some(d) = of(&room).filter(|_| !text.is_empty()) {
                    d.win.set_notice(text.into());
                }
            });
        });
    }

    fn act(&self, app: &Rc<App>, what: &str, arg: &str) {
        let arg = arg.to_string();
        match what {
            "fold" => {
                let mut p = app.prefs.borrow_mut();
                p.collapsed.retain(|c| c != crate::convo::GROUP_OFFLINE);
                if self.win.get_folded() {
                    p.collapsed.push(crate::convo::GROUP_OFFLINE.to_string());
                }
                p.save();
            }
            "candidates" => {
                self.chosen.borrow_mut().clear();
                self.fill(app);
            }
            "add" => {
                let ids: Vec<String> = self.chosen.borrow_mut().drain().collect();
                let names: HashMap<String, String> = ids.iter().map(|id| (id.clone(), app.user_name(id))).collect();
                self.run(app, move |s, room| async move {
                    let r = s.api().add_members(&room, &ids).await?;
                    let skipped = r.skipped.unwrap_or_default();
                    let mut lines: Vec<String> = skipped
                        .iter()
                        .map(|k| {
                            let name = k.id.as_ref().and_then(|id| names.get(id)).map(String::as_str).unwrap_or("Someone");
                            format!("{name}: {}", k.reason.as_deref().unwrap_or("not added"))
                        })
                        .collect();
                    if !lines.is_empty() && !r.added.unwrap_or_default().is_empty() {
                        lines.insert(0, "Added the others.".into());
                    }
                    Ok(lines.join("\n"))
                });
            }
            "maker" => self.run(app, move |s, room| async move { s.api().set_room_owner(&room, &arg).await.map(|_| String::new()) }),
            "remove" => self.run(app, move |s, room| async move { s.api().remove_member(&room, &arg).await.map(|_| String::new()) }),
            "mute" => {
                let until = crate::convo::mute_until(&arg, chrono::Utc::now().timestamp_millis());
                self.run(app, move |s, room| async move { s.api().set_room_muted(&room, until).await.map(|_| String::new()) });
            }
            "notify" => self.run(app, move |s, room| async move { s.api().set_room_notify_level(&room, &arg).await.map(|_| String::new()) }),
            "no-picture" => self.run(app, |s, room| async move { s.api().delete_room_avatar(&room).await.map(|_| String::new()) }),
            "picture" => self.run(app, |s, room| async move {
                let ask = crate::files::Ask { kinds: ("Pictures", &["png", "jpg", "jpeg", "gif", "webp"]), ..Default::default() };
                let Some(path) = crate::files::pick(ask).await else {
                    return Ok(String::new());
                };
                let jpeg = tokio::task::spawn_blocking(move || square_jpeg(&path)).await.ok().flatten();
                let jpeg = jpeg.ok_or_else(|| Error::InvalidArgument("Could not read that picture.".into()))?;
                s.api().upload_room_avatar(&room, jpeg, "group.jpg", "image/jpeg").await.map(|_| String::new())
            }),
            "leave" => {
                let Some(s) = app.session() else { return };
                self.win.set_notice(Default::default());
                let room = self.room.clone();
                tokio::spawn(async move {
                    let r = s.api().leave_room(&room).await;
                    let _ = s.refresh_rooms().await;
                    ui(move |app| match r {
                        Ok(_) => {
                            close(&room);
                            if let Some(c) = app.convs.borrow_mut().remove(&room) {
                                let _ = c.win.hide();
                            }
                            app.schedule_rebuild();
                        }
                        Err(e) => {
                            if let Some(d) = of(&room) {
                                d.win.set_notice(friendly(&e).into());
                            }
                        }
                    });
                });
            }
            _ => {}
        }
    }
}

/// A picture chosen for a group, cut to a centred square of at most 512 pixels and saved as JPEG (as Android does).
fn square_jpeg(path: &std::path::Path) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(turn);
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let img = if side > 512 { img.resize_exact(512, 512, image::imageops::FilterType::Triangle) } else { img };
    // JPEG has no see-through: that becomes white, not black
    let rgba = img.to_rgba8();
    let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let on_white = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
        image::Rgb([on_white(r), on_white(g), on_white(b)])
    });
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&rgb).ok()?;
    Some(out)
}

// ------------------------------------------------------------------ the encryption card

/// How often a computer that cannot read yet looks whether it can now.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

/// How often a computer with the key looks for devices that wait for it.
const LET_IN_EVERY: Duration = Duration::from_secs(60);

thread_local! {
    static LETTING_IN: slint::Timer = slint::Timer::default();
    /// The account and the keys the open windows were last drawn with.
    static KEYS: RefCell<(String, BTreeSet<String>)> = RefCell::default();
    static LOOKING: slint::Timer = slint::Timer::default();
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Which card a chat shows: 0 none, 1 not set up, 2 waiting. Nothing until the server has answered, so it never flashes.
fn card(encrypted: bool, status: E2eeStatus) -> i32 {
    match status {
        E2eeStatus::None if encrypted => 1,
        E2eeStatus::Waiting if encrypted => 2,
        _ => 0,
    }
}

/// The card this chat shows now. While there is one, the server is asked every now and then, so it goes away by itself.
pub fn gate(app: &App, room: &Room) -> i32 {
    let status = app.session().and_then(|s| s.e2ee()).map(|e| e.status()).unwrap_or_default();
    let shown = card(room.encrypted, status);
    if shown > 0 {
        LOOKING.with(|t| {
            if !t.running() {
                t.start(slint::TimerMode::Repeated, LOOK_AGAIN, || ui(look_again));
            }
        });
    }
    shown
}

fn look_again(app: &Rc<App>) {
    if app.convs.borrow().values().any(|c| c.win.get_gate() > 0) {
        check(app, None, false);
    } else {
        LOOKING.with(|t| t.stop());
    }
}

/// Asks the server whether this computer can read by now; `create` also makes the account's key, which only happens when
/// neither this computer nor the server has one. A chat to tell about a failure is the one whose button was pressed.
pub fn check(app: &Rc<App>, tell: Option<String>, create: bool) {
    let Some(e) = app.session().and_then(|s| s.e2ee()) else { return };
    // the regular look waits for its answer; a pressed button always asks
    let quiet = tell.is_none();
    if quiet && ASKED.replace(true) {
        return;
    }
    let create = create && e.status() == E2eeStatus::None && !e.ready();
    tokio::spawn(async move {
        let failed = e.init(create).await.err().map(|e| friendly(&e));
        ui(move |app| {
            if quiet {
                ASKED.set(false);
            }
            if let Some(c) = tell.and_then(|room| app.convs.borrow().get(&room).cloned()) {
                c.win.set_notice(failed.unwrap_or_default().into());
            }
        });
    });
}

/// A new connection: this computer is known to the server, and lets in the devices that wait for the key (Android does the same).
pub fn connected(app: &Rc<App>) {
    check(app, None, false);
}

/// Android connects anew often; a computer stays on for days, so while it is signed in and has the key it also looks every minute.
pub fn signed_in() {
    LETTING_IN.with(|t| t.start(slint::TimerMode::Repeated, LET_IN_EVERY, || ui(let_others_in)));
}

fn let_others_in(app: &Rc<App>) {
    let Some(s) = app.session() else { return };
    let Some(e) = s.e2ee().filter(|e| e.ready()) else { return };
    if s.rooms().iter().any(|r| r.encrypted) {
        tokio::spawn(async move { e.let_others_in().await });
    }
}

/// Chats I am not in any more (removed, or left or deleted on another device) close their windows.
pub fn close_gone(app: &App) {
    let Some(s) = app.session() else { return };
    // one that never had a name is a new chat the list does not hold yet
    let gone: Vec<_> = app.convs.borrow().iter().filter(|(id, c)| s.room(id).is_none() && !c.win.get_peer_name().is_empty()).map(|(id, c)| (id.clone(), c.clone())).collect();
    for (id, c) in gone {
        app.conv_closed(&id);
        let _ = c.win.hide();
    }
}

/// The keys were looked at: the cards follow, and what could not be opened before is read again.
pub fn keys_changed(app: &Rc<App>) {
    for c in app.convs.borrow().values() {
        c.refresh_header(app);
    }
    let Some(s) = app.session() else { return };
    let now = (app.me_id(), s.e2ee().map(|e| e.export_keys().into_keys().collect()).unwrap_or_default());
    if KEYS.with(|k| k.replace(now.clone())) == now {
        return;
    }
    crate::media::keys_changed(app);
    let open: Vec<String> = app.convs.borrow().keys().cloned().collect();
    tokio::spawn(async move {
        let _ = s.refresh_rooms().await;
        for room in open {
            if s.reopen_locked(&room).await.unwrap_or(false) {
                ui(move |app| {
                    let c = app.convs.borrow().get(&room).cloned();
                    if let Some(c) = c {
                        c.reload(app);
                    }
                });
            }
        }
    });
}

// ------------------------------------------------------------------ demo

/// `--demo-group-details[=add|notify|mute|picture|edit|maker|remove|leave|member|folded]`: the group window with made-up people.
pub fn demo(show: &str) -> anyhow::Result<GroupWindow> {
    let w = GroupWindow::new()?;
    if std::env::var_os("HEARTH_DEMO_DARK").is_some() {
        w.global::<crate::H>().set_mode(1);
    }
    let one = |name: &str, status: &str, colour: u32| GroupPerson {
        id: name.into(),
        name: name.into(),
        detail: status_label(status).into(),
        status: status.into(),
        letter: letter(name).into(),
        fill: slint::Color::from_argb_encoded(0xff000000 | colour),
        ..Default::default()
    };
    let model = |v: Vec<GroupPerson>| ModelRc::new(VecModel::from(v));
    w.set_name("Weekend plans".into());
    w.set_topic("Saturday hike, snacks and lifts".into());
    w.set_letter("W".into());
    w.set_fill(slint::Color::from_rgb_u8(0x7d, 0x8e, 0xa3));
    let you = GroupPerson { me: true, maker: show != "member", letter: "b".into(), ..one("You", "online", 0xE0904F) };
    let mira = GroupPerson { maker: show == "member", ..one("Mira", "online", 0x6C8CD8) };
    w.set_online(model(vec![you, mira, one("Priya", "busy", 0x8C6CD0), one("Sam", "away", 0x3D87D0)]));
    w.set_offline(model(vec![one("Jonas", "offline", 0xD08A3C), one("Lee", "offline", 0x7D8EA3)]));
    w.set_can_manage(show != "member");
    w.set_folded(show == "folded");
    let pick = |name: &str, user: &str, status: &str, colour: u32, chosen: bool| GroupPerson { detail: user.into(), chosen, ..one(name, status, colour) };
    w.set_candidates(model(vec![
        pick("Kai", "kai_m", "online", 0x4FA08C, true),
        pick("Noor", "noor.h", "offline", 0xC0708E, true),
        pick("Tom", "tomw", "away", 0x9A7B52, false),
    ]));
    w.set_chosen(2);
    w.set_who_name("Mira".into());
    if matches!(show, "add" | "edit" | "maker" | "remove" | "leave") {
        w.set_dialog(show.into());
    }
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_card_until_the_server_has_answered() {
        assert_eq!(card(true, E2eeStatus::Unknown), 0);
        assert_eq!(card(true, E2eeStatus::None), 1);
        assert_eq!(card(true, E2eeStatus::Waiting), 2);
        assert_eq!(card(true, E2eeStatus::Ready), 0);
        assert_eq!(card(false, E2eeStatus::Waiting), 0);
    }

    #[test]
    fn only_the_maker_manages() {
        let mut room = Room { kind: Some("group".into()), created_by: Some("ann".into()), ..Default::default() };
        assert!(can_manage(&room, "ann") && !can_manage(&room, "ben"));
        room.created_by = None;
        assert!(can_manage(&room, "ben"));
    }

    #[test]
    fn a_mute_in_words() {
        let muted = |until| mute_line(&Room { muted_until: until, ..Default::default() }, 1_000);
        assert_eq!(muted(None).0, "Off");
        assert_eq!(muted(Some(999)).1, "off");
        assert_eq!(muted(Some(MUTED_FOREVER)).1, "ever");
        assert_eq!(muted(Some(0)).1, "ever");
        assert!(muted(Some(90_000_000)).0.starts_with("Until "));
    }

    #[test]
    fn a_group_picture_is_a_small_square() {
        let path = std::env::temp_dir().join(format!("hearth-square-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(900, 600, image::Rgba([0, 0, 0, 0])).save(&path).unwrap();
        let jpeg = square_jpeg(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let img = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (512, 512));
        assert!(img.get_pixel(9, 9).0.iter().all(|c| *c > 250));
    }
}
