//! The call window and its native media (hearth-call: LiveKit's Rust SDK with WebRTC's own audio
//! device module). One call at a time. A call stays open while anyone is in it.
use crate::app::{friendly, ui, App};
use crate::pictures::{letter, name_colour};
use crate::*;
use hearth_call::{CallEngine, CallEvent, CallParticipant, Connection, Devices, ShareKind, SharePick};
use slint::{ComponentHandle, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct CallCtl {
    pub win: CallWindow,
    pub room_id: String,
    engine: CallEngine,
    tiles: Rc<VecModel<CallTile>>,
    parts: RefCell<Vec<CallParticipant>>,
    joined: Cell<bool>,
    joining: Cell<bool>,
    started: Cell<Option<Instant>>,
    serials: RefCell<HashMap<String, u64>>,
    timers: RefCell<Vec<slint::Timer>>,
    reconnecting: Cell<bool>,
    last_report: Cell<Option<Instant>>,
    closed: Cell<bool>,
    /// Holds the screen on while the call is going.
    awake: RefCell<Option<crate::keep_awake::KeepAwake>>,
    /// Counts the attempts to join, so an answer to an older one is ignored.
    attempt: Cell<u32>,
    /// Attempts that failed since the call was last connected.
    failures: Cell<u32>,
    /// The layout from before a shared screen took the large place, put back when the sharing ends.
    before_share: RefCell<Option<(bool, String)>>,
    /// The screens and windows the share picker shows, screens first.
    choices: RefCell<Vec<SharePick>>,
    /// Set once the share picker is closed: its thread stops taking small pictures.
    choosing: RefCell<Arc<AtomicBool>>,
    /// The microphones and speakers the settings show.
    devices: RefCell<Devices>,
}

impl CallCtl {
    pub fn joined(&self) -> bool {
        self.joined.get() || self.joining.get()
    }

    fn new(app: &Rc<App>, room_id: &str) -> anyhow::Result<Rc<CallCtl>> {
        step("opening the call window");
        let win = CallWindow::new()?;
        let title = app
            .session()
            .and_then(|s| s.room(room_id))
            .map(|r| r.title(&app.me_id()))
            .unwrap_or_else(|| "Call".into());
        win.set_call_title(title.into());
        let tiles = Rc::new(VecModel::<CallTile>::default());
        win.set_tiles(ModelRc::from(tiles.clone()));
        let engine = CallEngine::new();
        {
            let p = app.prefs.borrow();
            engine.set_devices(p.mic.clone(), p.speaker.clone(), p.camera.clone());
            let q = hearth_call::ShareQuality::from_key(&p.share_quality);
            engine.set_share_quality(q);
            let rows: Vec<SharedString> = hearth_call::ShareQuality::ALL.iter().map(|x| format!("{} \u{00B7} {}", x.label(), x.note()).into()).collect();
            win.set_qualities(ModelRc::from(Rc::new(VecModel::from(rows))));
            win.set_quality_index(hearth_call::ShareQuality::ALL.iter().position(|x| *x == q).unwrap_or(1) as i32);
            win.set_quality_label(q.label().into());
            win.set_share_by_desktop(hearth_call::share_picked_by_desktop());
            win.set_mirror_me(p.mirror_me);
            win.set_less_noise(p.less_noise);
            engine.set_less_noise(p.less_noise);
            win.set_fit_video(p.call_fit);
            win.set_can_stay_on_top(!crate::front::wayland());
            win.set_on_top(p.call_on_top);
            win.set_backdrop(BACKGROUNDS.iter().position(|b| *b == p.call_background).unwrap_or(0) as i32);
            win.set_colours(colours());
            win.set_colour_index(p.call_colour.clamp(0, COLOURS.len() as i32 - 1));
            engine.set_background(background(&p));
        }
        let ctl = Rc::new(CallCtl {
            win,
            room_id: room_id.to_string(),
            engine,
            tiles,
            parts: RefCell::new(vec![]),
            joined: Cell::new(false),
            joining: Cell::new(false),
            started: Cell::new(None),
            serials: RefCell::new(HashMap::new()),
            timers: RefCell::new(vec![]),
            reconnecting: Cell::new(false),
            last_report: Cell::new(None),
            closed: Cell::new(false),
            awake: RefCell::new(None),
            attempt: Cell::new(0),
            failures: Cell::new(0),
            before_share: RefCell::new(None),
            choices: RefCell::new(vec![]),
            choosing: RefCell::new(Arc::new(AtomicBool::new(true))),
            devices: RefCell::new(Devices::default()),
        });
        ctl.wire(app);
        ctl.listen();
        step("listing devices");
        ctl.fill_devices(app);
        step("showing the call window");
        // new pictures, the clock and the 10 s state report once a second
        let w = Rc::downgrade(&ctl);
        let frames = slint::Timer::default();
        // often enough for a 60 fps camera; without news it only looks
        frames.start(slint::TimerMode::Repeated, Duration::from_millis(15), move || {
            if let Some(c) = w.upgrade() {
                c.pull_pictures();
            }
        });
        let w = Rc::downgrade(&ctl);
        let a = Rc::downgrade(app);
        let clock = slint::Timer::default();
        clock.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                c.tick(&app);
            }
        });
        ctl.timers.borrow_mut().extend([frames, clock]);
        *app.call.borrow_mut() = Some(ctl.clone());
        app.apply_look();
        #[cfg(target_os = "linux")]
        crate::front::watch(ctl.win.window());
        ctl.win.show()?;
        crate::front::raise(&ctl.win);
        crate::front::keep_call_on_top(&ctl.win);
        step("call window shown");
        Ok(ctl)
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
        on!(on_toggle_mic, |c, app| {
            let on = !c.win.get_mic_on();
            c.win.set_mic_on(on);
            let e = c.engine.clone();
            tokio::spawn(async move { e.set_mic(on).await });
            c.report(&app);
        });
        on!(on_toggle_camera, |c, app| {
            let on = !c.win.get_camera_on();
            c.win.set_camera_on(on);
            c.win.set_camera_busy(true);
            let e = c.engine.clone();
            tokio::spawn(async move { e.set_camera(on).await });
            c.report(&app);
        });
        on!(on_toggle_screen, |c, app| {
            let _ = &app;
            if !c.win.get_share_by_desktop() || c.win.get_sharing() {
                if c.win.get_share_open() {
                    c.win.set_share_open(false);
                } else if c.win.get_share_by_desktop() {
                    c.win.set_share_open(true);
                } else {
                    c.open_share();
                }
                return;
            }
            c.win.set_sharing(true);
            let e = c.engine.clone();
            tokio::spawn(async move { e.set_screen(true).await });
        });
        on!(on_share_other, |c, app| {
            let _ = &app;
            let e = c.engine.clone();
            tokio::spawn(async move { e.set_screen(true).await });
        });
        on!(on_stop_sharing, |c, app| {
            let _ = &app;
            c.win.set_share_open(false);
            c.win.set_sharing(false);
            let e = c.engine.clone();
            tokio::spawn(async move { e.set_screen(false).await });
        });
        on!(on_share, |c, app, window, i| {
            let _ = &app;
            let kind = if window { ShareKind::Window } else { ShareKind::Screen };
            let pick = c.choices.borrow().iter().filter(|p| p.kind == kind).nth(i.max(0) as usize).copied();
            c.win.set_share_open(false);
            if let Some(pick) = pick {
                c.win.set_sharing(true);
                let e = c.engine.clone();
                tokio::spawn(async move { e.share(Some(pick)).await });
            }
        });
        on!(on_share_closed, |c, app| {
            let _ = &app;
            c.choosing.borrow().store(true, Ordering::SeqCst);
        });
        on!(on_pick_quality, |c, app, i| {
            let q = hearth_call::ShareQuality::ALL[(i.max(0) as usize).min(2)];
            c.engine.set_share_quality(q);
            c.win.set_quality_index(i);
            c.win.set_quality_label(q.label().into());
            let mut p = app.prefs.borrow_mut();
            p.share_quality = q.key().into();
            p.save();
        });
        on!(on_set_mirror, |c, app, on| {
            let _ = &c;
            let mut p = app.prefs.borrow_mut();
            p.mirror_me = on;
            p.save();
        });
        on!(on_pick_less_noise, |c, app, on| {
            c.engine.set_less_noise(on);
            let mut p = app.prefs.borrow_mut();
            p.less_noise = on;
            p.save();
        });
        on!(on_set_fit, |c, app, fit| {
            c.win.set_fit_video(fit);
            let mut p = app.prefs.borrow_mut();
            p.call_fit = fit;
            p.save();
        });
        on!(on_set_on_top, |c, app, on| {
            let _ = &c;
            let mut p = app.prefs.borrow_mut();
            p.call_on_top = on;
            p.save();
        });
        on!(on_pick_background, |c, app, kind, colour| {
            let mut p = app.prefs.borrow_mut();
            p.call_background = BACKGROUNDS[(kind.max(0) as usize).min(BACKGROUNDS.len() - 1)].into();
            p.call_colour = colour;
            c.engine.set_background(background(&p));
            p.save();
        });
        on!(on_toggle_full, |c, app| {
            let _ = &app;
            let full = !c.win.get_full();
            c.win.set_full(full);
            c.win.window().set_fullscreen(full);
        });
        on!(on_leave, |c, app| c.leave(&app));
        on!(on_show_large, |c, app, i| {
            let _ = &app;
            c.win.set_focus_index(i);
            c.win.set_focus_layout(true);
        });
        on!(on_mute_for_me, |c, app, i| {
            let _ = &app;
            if let Some(t) = c.tiles.row_data(i as usize) {
                c.engine.set_muted_for_me(&t.id, !t.muted_for_me);
            }
        });
        on!(on_pick_device, |c, app, kind, i| c.pick_device(&app, &kind, i as usize));
        let a = a.clone();
        let w = w.clone();
        self.win.window().on_close_requested(move || {
            if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                c.leave(&app);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    fn listen(&self) {
        let mut rx = self.engine.subscribe();
        let room = self.room_id.clone();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let room = room.clone();
                        ui(move |app| {
                            let ctl = app.call.borrow().clone();
                            if let Some(c) = ctl.filter(|c| c.room_id == room) {
                                c.on_engine(app, ev);
                            }
                        });
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });
    }

    fn on_engine(self: &Rc<Self>, app: &Rc<App>, ev: CallEvent) {
        match ev {
            CallEvent::Joined { .. } => {
                self.joined.set(true);
                crate::sounds::set_in_call(true);
                self.joining.set(false);
                self.reconnecting.set(false);
                self.failures.set(0);
                self.win.set_connected(true);
                self.win.set_notice(SharedString::new());
                if let Some(s) = app.session() {
                    let room = self.room_id.clone();
                    let (mic, cam) = (self.win.get_mic_on(), self.win.get_camera_on());
                    tokio::spawn(async move {
                        let _ = s.call_join(&room).await;
                        let _ = s.call_state(&room, mic, cam).await;
                    });
                }
                self.update_conv(app);
            }
            CallEvent::Left { reason } => {
                if reason != "left" {
                    self.close(app);
                }
            }
            CallEvent::Participants(list) => {
                *self.parts.borrow_mut() = list;
                self.refresh_tiles(app);
            }
            CallEvent::Failed(msg) => {
                self.win.set_camera_busy(false);
                self.say(msg);
            }
            CallEvent::Local(m) => {
                self.win.set_mic_on(m.mic);
                self.win.set_camera_on(m.cam);
                self.win.set_camera_busy(false);
                self.win.set_sharing(m.screen);
                if !m.screen && self.win.get_share_by_desktop() {
                    self.win.set_share_open(false);
                }
                self.report(app);
            }
            CallEvent::Connection(c) => {
                self.reconnecting.set(matches!(c, Connection::Reconnecting));
                self.tick(app);
            }
            CallEvent::RejoinNeeded(_) => {
                self.reconnecting.set(true);
                self.connect(app);
            }
            CallEvent::Devices(d) => self.show_devices(d),
            CallEvent::Replaced => {
                self.win.set_notice("You joined this call from another device.".into());
                self.close_after(app, 2);
            }
            _ => {}
        }
    }

    /// Shows a notice for a few seconds.
    fn say(self: &Rc<Self>, msg: String) {
        self.win.set_notice(msg.into());
        let w = Rc::downgrade(self);
        slint::Timer::single_shot(Duration::from_secs(6), move || {
            if let Some(c) = w.upgrade() {
                c.win.set_notice(SharedString::new());
            }
        });
    }

    /// Opens the picker with the screens and windows that can be shared. Their pictures follow.
    fn open_share(self: &Rc<Self>) {
        self.choosing.borrow().store(true, Ordering::SeqCst);
        let stop = Arc::new(AtomicBool::new(false));
        *self.choosing.borrow_mut() = stop.clone();
        // Only for the picker this thread was started for, also when it was closed and opened again.
        let to_picker = {
            let stop = stop.clone();
            move |f: Box<dyn FnOnce(&Rc<CallCtl>) + Send>| {
                let stop = stop.clone();
                ui(move |app| {
                    if let Some(c) = app.call.borrow().as_ref().filter(|c| Arc::ptr_eq(&c.choosing.borrow(), &stop) && !stop.load(Ordering::SeqCst)) {
                        f(c);
                    }
                });
            }
        };
        let started = std::thread::Builder::new().name("share-picker".into()).spawn(move || {
            let result = hearth_call::share_choices(
                &stop,
                |list| to_picker(Box::new(move |c| c.show_choices(list))),
                |pick, t| to_picker(Box::new(move |c| c.show_choice_picture(pick, t))),
            );
            if let Err(why) = result {
                to_picker(Box::new(move |c| {
                    c.say(why);
                }));
            }
        });
        if let Err(e) = started {
            log::warn!("share picker: {e}");
        }
    }

    fn show_choices(&self, list: Vec<hearth_call::ShareChoice>) {
        let rows = |kind: ShareKind| {
            let items: Vec<ShareItem> = list
                .iter()
                .filter(|c| c.pick.kind == kind)
                .enumerate()
                .map(|(i, c)| ShareItem {
                    name: if kind == ShareKind::Screen { format!("Screen {}", i + 1).into() } else { c.title.as_str().into() },
                    ..Default::default()
                })
                .collect();
            ModelRc::from(Rc::new(VecModel::from(items)))
        };
        self.win.set_screens(rows(ShareKind::Screen));
        self.win.set_windows(rows(ShareKind::Window));
        *self.choices.borrow_mut() = list.iter().map(|c| c.pick).collect();
        self.win.set_share_windows(false);
        self.win.set_share_open(true);
    }

    fn show_choice_picture(&self, pick: SharePick, t: hearth_call::Thumb) {
        let Some(i) = self.choices.borrow().iter().filter(|p| p.kind == pick.kind).position(|p| *p == pick) else { return };
        let rows = if pick.kind == ShareKind::Screen { self.win.get_screens() } else { self.win.get_windows() };
        if let Some(mut row) = rows.row_data(i) {
            row.picture = slint::Image::from_rgba8(SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&t.rgba, t.width, t.height));
            row.has_picture = true;
            rows.set_row_data(i, row);
        }
    }

    pub fn refresh_tiles(&self, app: &App) {
        let parts = self.parts.borrow();
        let me = app.account.borrow().as_ref().and_then(|a| a.me());
        let tiles: Vec<CallTile> = parts
            .iter()
            .map(|p| {
                let user = if p.is_local { me.clone() } else { app.user(&p.user_id) };
                let name = user.as_ref().map(|u| u.name().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| p.name.clone());
                let pic = app.avatar(user.as_ref().and_then(|u| u.avatar.as_deref()));
                let old = (0..self.tiles.row_count()).filter_map(|i| self.tiles.row_data(i)).find(|t| t.id == p.id.as_str());
                if p.is_screen {
                    // a shared screen: no avatar, just the picture once it arrives
                    let label = if p.is_local { "Your screen".to_string() } else { format!("{name}'s screen") };
                    return CallTile {
                        id: p.id.clone().into(),
                        name: label.into(),
                        letter: letter(&name).into(),
                        fill: name_colour(&name, user.as_ref().and_then(|u| u.avatar_color.as_deref())),
                        has_picture: false,
                        picture: Default::default(),
                        has_video: old.as_ref().map(|t| t.has_video).unwrap_or(false),
                        video: old.map(|t| t.video).unwrap_or_default(),
                        mic_on: true,
                        speaking: false,
                        muted_for_me: false,
                        is_local: false,
                        is_screen: true,
                    };
                }
                CallTile {
                    id: p.id.clone().into(),
                    name: if p.is_local { "You".into() } else { name.clone().into() },
                    letter: letter(&name).into(),
                    fill: name_colour(&name, user.as_ref().and_then(|u| u.avatar_color.as_deref())),
                    has_picture: pic.is_some(),
                    picture: pic.map(|p| p.0).unwrap_or_default(),
                    has_video: p.has_video && old.as_ref().map(|t| t.has_video).unwrap_or(false),
                    video: old.map(|t| t.video).unwrap_or_default(),
                    mic_on: p.mic_on,
                    speaking: p.speaking,
                    muted_for_me: p.muted_for_me,
                    is_local: p.is_local,
                    is_screen: false,
                }
            })
            .collect();
        drop(parts);
        let before: Vec<String> = (0..self.tiles.row_count()).filter_map(|i| self.tiles.row_data(i)).map(|t| t.id.to_string()).collect();
        let after: Vec<String> = tiles.iter().map(|t| t.id.to_string()).collect();
        let now = (self.win.get_focus_layout(), self.win.get_focus_index().max(0) as usize);
        let (large, index) = large_tile(&before, &after, now, &mut self.before_share.borrow_mut());
        if tiles.len() == self.tiles.row_count() {
            for (i, t) in tiles.into_iter().enumerate() {
                self.tiles.set_row_data(i, t);
            }
        } else {
            self.tiles.set_vec(tiles);
        }
        self.win.set_focus_index(index as i32);
        self.win.set_focus_layout(large);
        self.tick(app);
    }

    fn pull_pictures(&self) {
        let hidden = self.win.window().is_minimized();
        self.engine.set_hidden(hidden);
        if hidden {
            return;
        }
        // Pictures are made in the size they are shown in: the window itself scales by leaving out pixels.
        let scale = self.win.window().scale_factor();
        let (large, focus) = (self.win.get_focus_layout(), self.win.get_focus_index().max(0) as usize);
        let px = |w: f32, h: f32| ((w * scale).round() as u32, (h * scale).round() as u32);
        let shown = |i: usize| match large {
            true if i == focus.min(self.tiles.row_count().saturating_sub(1)) => px(self.win.get_large_w(), self.win.get_large_h()),
            true => px(self.win.get_small_w(), self.win.get_small_h()),
            false => px(self.win.get_grid_w(), self.win.get_grid_h()),
        };
        for i in 0..self.tiles.row_count() {
            let Some(mut t) = self.tiles.row_data(i) else { continue };
            let want = self.parts.borrow().iter().any(|p| p.id == t.id.as_str() && p.has_video);
            if !want {
                if t.has_video {
                    t.has_video = false;
                    self.tiles.set_row_data(i, t);
                }
                continue;
            }
            // My own camera is kept under hearth_call::LOCAL, not under my call identity.
            let key = if t.is_local { hearth_call::LOCAL } else { t.id.as_str() };
            self.engine.set_shown(key, shown(i), !(t.is_screen || self.win.get_fit_video()));
            let Some(pic) = self.engine.picture(key) else { continue };
            let seen = self.serials.borrow().get(t.id.as_str()).copied();
            if seen == Some(pic.serial) {
                continue;
            }
            self.serials.borrow_mut().insert(t.id.to_string(), pic.serial);
            // I see myself like in a mirror, as on Android. Only here: the others get the
            // camera's picture as it is, so writing stays readable for them.
            let buf = if t.is_local && !t.is_screen && self.win.get_mirror_me() {
                mirrored(&pic.rgba, pic.width, pic.height)
            } else {
                SharedPixelBuffer::clone_from_slice(&pic.rgba, pic.width, pic.height)
            };
            // nothing in it is see-through; marked this way it is drawn the quick way, not the smooth one (patches/i-slint-renderer-software)
            t.video = slint::Image::from_rgba8_premultiplied(buf);
            t.has_video = true;
            self.tiles.set_row_data(i, t);
        }
    }

    /// The screen stays on from joining or ringing out until the call ends, with or without video.
    fn stay_awake(&self) {
        let mut awake = self.awake.borrow_mut();
        if self.closed.get() || !(self.joined() || self.reconnecting.get()) {
            *awake = None;
        } else {
            awake.get_or_insert_with(crate::keep_awake::KeepAwake::new).attach(self.win.window());
        }
    }

    fn tick(&self, app: &App) {
        self.stay_awake();
        let line = if self.reconnecting.get() {
            "Reconnecting".to_string()
        } else if !self.joined.get() {
            if self.joining.get() { "Connecting".into() } else { "Calling".into() }
        } else {
            // a shared screen is not a person
            let n = self.parts.borrow().iter().filter(|p| !p.is_screen).count();
            if n > 1 && self.started.get().is_none() {
                self.started.set(Some(Instant::now()));
            }
            let secs = self.started.get().map(|s| s.elapsed().as_secs()).unwrap_or(0);
            let time = if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) };
            if n > 1 {
                format!("{n} connected · {time}")
            } else if app.session().is_some_and(|s| s.active_calls().iter().any(|c| c.ringing && c.room_id.as_deref() == Some(self.room_id.as_str()))) {
                "Ringing".into()
            } else {
                "Waiting for others".into()
            }
        };
        self.win.set_state_line(line.into());
        self.win.set_connected(self.joined.get() && !self.reconnecting.get());
        if self.joined.get() && self.last_report.get().map(|t| t.elapsed().as_secs() >= 10).unwrap_or(true) {
            self.report(app);
        }
    }

    /// Tells the server my mic and camera (every 10 s and on every change).
    fn report(&self, app: &App) {
        if !self.joined.get() {
            return;
        }
        self.last_report.set(Some(Instant::now()));
        let Some(s) = app.session() else { return };
        let room = self.room_id.clone();
        let (mic, cam) = (self.win.get_mic_on(), self.win.get_camera_on());
        tokio::spawn(async move {
            let _ = s.call_state(&room, mic, cam).await;
        });
    }

    /// Shows the microphones and speakers, "System default" first; the row shown as picked is the one in use.
    fn show_devices(&self, d: Devices) {
        let names = |v: &[hearth_call::MediaDevice]| -> ModelRc<SharedString> {
            let mut names = vec![SharedString::from("System default")];
            names.extend(v.iter().map(|d| SharedString::from(d.name.as_str())));
            ModelRc::new(VecModel::from(names))
        };
        let row = |v: &[hearth_call::MediaDevice], id: &Option<String>| id.as_ref().and_then(|id| v.iter().position(|d| d.id == *id)).map_or(0, |i| i as i32 + 1);
        // While the list gets shorter the picked row must still be in it.
        self.win.set_mic_index(0);
        self.win.set_speaker_index(0);
        self.win.set_mics(names(&d.mics));
        self.win.set_speakers(names(&d.speakers));
        self.win.set_mic_index(row(&d.mics, &d.mic));
        self.win.set_speaker_index(row(&d.speakers, &d.speaker));
        *self.devices.borrow_mut() = d;
    }

    /// Fills the device panel when the call window opens; during the call the engine says what changes. A saved
    /// microphone or speaker that is not connected now stays saved, for when it is again.
    fn fill_devices(&self, app: &App) {
        // Ask for the devices before borrowing the settings: on Windows the camera list can handle window messages
        // while it waits, and a message that reads the settings would then panic.
        let (mics, speakers, cams) = (self.engine.microphones(), self.engine.speakers(), CallEngine::cameras());
        let mut p = app.prefs.borrow_mut();
        self.show_devices(Devices { mics, speakers, mic: p.mic.clone(), speaker: p.speaker.clone() });
        let cam_at = p.camera.as_ref().and_then(|id| cams.iter().position(|d| d.id == *id));
        self.win.set_cameras(ModelRc::new(VecModel::from(cams.iter().map(|d| SharedString::from(d.name.as_str())).collect::<Vec<_>>())));
        self.win.set_camera_index(cam_at.unwrap_or(0) as i32);
        if cam_at.is_none() && p.camera.is_some() {
            p.camera = None;
            self.engine.set_devices(p.mic.clone(), p.speaker.clone(), None);
            p.save();
        }
    }

    /// Only the device that changed is reopened, at once, also mid-call.
    fn pick_device(&self, app: &App, kind: &str, i: usize) {
        // Row 0 is "System default".
        let id = |v: &[hearth_call::MediaDevice]| i.checked_sub(1).and_then(|i| v.get(i)).map(|d| d.id.clone());
        match kind {
            "mic" => {
                let picked = id(&self.devices.borrow().mics);
                self.win.set_mic_index(if picked.is_some() { i as i32 } else { 0 });
                self.engine.pick_microphone(picked.clone());
                let mut p = app.prefs.borrow_mut();
                p.mic = picked;
                p.save();
            }
            "speaker" => {
                let picked = id(&self.devices.borrow().speakers);
                self.win.set_speaker_index(if picked.is_some() { i as i32 } else { 0 });
                self.engine.pick_speaker(picked.clone());
                let mut p = app.prefs.borrow_mut();
                p.speaker = picked;
                p.save();
            }
            _ => {
                // the devices first, then the settings (see fill_devices)
                let Some(picked) = CallEngine::cameras().get(i).map(|d| d.id.clone()) else { return };
                self.win.set_camera_index(i as i32);
                let mut p = app.prefs.borrow_mut();
                p.camera = Some(picked);
                self.engine.set_devices(p.mic.clone(), p.speaker.clone(), p.camera.clone());
                p.save();
            }
        }
    }

    /// Fetch a token and join the media room (also used to rejoin with a fresh token). Tried again until it works
    /// or the window is closed: a call goes on for as long as anyone is in it.
    fn connect(self: &Rc<Self>, app: &App) {
        if self.closed.get() {
            return;
        }
        let Some(s) = app.session() else { return };
        let attempt = self.attempt.get() + 1;
        self.attempt.set(attempt);
        self.joining.set(true);
        self.tick(app);
        let engine = self.engine.clone();
        let room = self.room_id.clone();
        let (mic, cam) = (self.win.get_mic_on(), self.win.get_camera_on());
        tokio::spawn(async move {
            let r = async {
                // asked for each time: the chat's key may have arrived or changed since
                let key = s.call_key(&room).map_err(|e| (e.to_string(), false))?;
                step("asking for a call token");
                let t = s.call_token(&room).await.map_err(|e| {
                    let refused = matches!(&e, hearth_core::error::Error::Api(a) if matches!(a.status, 403 | 404));
                    (friendly(&e), refused)
                })?;
                step("joining the media room");
                engine.join(&t.url.unwrap_or_default(), &t.token.unwrap_or_default(), mic, cam, key.as_deref()).await.map_err(|e| (e, false))
            }
            .await;
            if let Err((msg, refused)) = r {
                ui(move |app| {
                    let ctl = app.call.borrow().clone();
                    if let Some(c) = ctl.filter(|c| c.room_id == room && c.attempt.get() == attempt) {
                        c.connect_failed(app, &msg, refused);
                    }
                });
            }
        });
    }

    fn connect_failed(self: &Rc<Self>, app: &Rc<App>, msg: &str, refused: bool) {
        log::warn!("call: could not join (try {}): {msg}", self.failures.get() + 1);
        if refused {
            // no longer in this chat, or the chat is gone
            self.win.set_notice(msg.into());
            self.close_after(app, 3);
            return;
        }
        // While a dropped call is being repaired the window already says "Reconnecting".
        if !self.joined.get() {
            self.win.set_notice(format!("Could not connect the call: {msg}").into());
        }
        let wait = retry_wait(self.failures.get());
        self.failures.set(self.failures.get() + 1);
        self.tick(app);
        let attempt = self.attempt.get();
        let w = Rc::downgrade(self);
        let a = Rc::downgrade(app);
        slint::Timer::single_shot(wait, move || {
            if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                if c.attempt.get() == attempt {
                    c.connect(&app);
                }
            }
        });
    }

    /// Leave the call. The call itself stays open for whoever is still in it.
    pub fn leave(self: &Rc<Self>, app: &Rc<App>) {
        if let Some(s) = app.session() {
            let room = self.room_id.clone();
            let engine = self.engine.clone();
            tokio::spawn(async move {
                engine.leave().await;
                let _ = s.call_leave(&room).await;
            });
        }
        self.close(app);
    }

    /// Leave without the UI (the app is closing).
    pub fn leave_now(&self) {
        drop(self.awake.borrow_mut().take());
        let engine = self.engine.clone();
        let _ = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build();
            if let Ok(rt) = rt {
                rt.block_on(async { tokio::time::timeout(Duration::from_secs(3), engine.leave()).await.ok() });
            }
        })
        .join();
    }

    fn close_after(self: &Rc<Self>, app: &Rc<App>, secs: u64) {
        let w = Rc::downgrade(self);
        let a = Rc::downgrade(app);
        slint::Timer::single_shot(Duration::from_secs(secs), move || {
            if let (Some(c), Some(app)) = (w.upgrade(), a.upgrade()) {
                c.close(&app);
            }
        });
    }

    fn close(self: &Rc<Self>, app: &Rc<App>) {
        if self.closed.replace(true) {
            return;
        }
        self.choosing.borrow().store(true, Ordering::SeqCst);
        self.timers.borrow_mut().clear();
        drop(self.awake.borrow_mut().take());
        if self.joined.get() {
            crate::sounds::set_in_call(false);
            crate::sounds::play(crate::sounds::Kind::CallEnd);
        }
        let e = self.engine.clone();
        tokio::spawn(async move { e.leave().await });
        let _ = self.win.hide();
        let mine = app.call.borrow().as_ref().map(|c| Rc::ptr_eq(c, self)).unwrap_or(false);
        if mine {
            *app.call.borrow_mut() = None;
        }
        self.update_conv(app);
    }

    fn update_conv(&self, app: &App) {
        if let Some(c) = app.convs.borrow().get(&self.room_id).cloned() {
            c.call_changed(app);
        }
    }
}

/// Notes a step of joining a call in hearth.log (written at once), so a crash or freeze shows how far it got.
pub fn step(what: &str) {
    log::info!(target: "hearth_call", "step: {what}");
}

/// The Call button: join the call going on in this chat, or start one.
pub fn start(app: &Rc<App>, room_id: &str) {
    step("Call clicked");
    // it rings here: Call answers it
    if crate::ring::rings(app, room_id) {
        crate::ring::answer(app, room_id);
        return;
    }
    // Without the chat's key this computer could not join, so nobody is rung for it.
    if let Some(Err(e)) = app.session().map(|s| s.call_key(room_id)) {
        let conv = app.convs.borrow().get(room_id).cloned();
        if let Some(c) = conv {
            c.win.set_notice(e.to_string().into());
            return;
        }
    }
    enter(app, room_id, true);
}

/// Opens the call window and joins. `ring`: ring the others if nobody is in the call yet.
fn enter(app: &Rc<App>, room_id: &str, ring: bool) {
    // Not `if let ... = app.call.borrow().clone()`: that keeps the borrow for the whole block, and leaving the
    // other call clears app.call, which then panicked and closed Hearth.
    let current = app.call.borrow().clone();
    if let Some(c) = current {
        if c.room_id == room_id {
            crate::front::raise(&c.win);
            return;
        }
        // one call at a time: leave the other one first
        c.leave(app);
    }
    let live = app
        .session()
        .map(|s| s.active_calls().iter().any(|c| c.room_id.as_deref() == Some(room_id) && c.participants.as_ref().map(|p| !p.is_empty()).unwrap_or(false)))
        .unwrap_or(false);
    let Ok(ctl) = CallCtl::new(app, room_id) else { return };
    ctl.win.set_camera_on(CallEngine::camera_ready(app.prefs.borrow().camera.as_deref()));
    if ring && !live {
        if let Some(s) = app.session() {
            let room = room_id.to_string();
            tokio::spawn(async move {
                let _ = s.call_start(&room).await;
            });
        }
    }
    ctl.connect(app);
}

/// Join the call going on in a chat.
pub fn join(app: &Rc<App>, room_id: &str, _answering: bool) {
    start(app, room_id);
}

/// Whether this computer is in (or joining) this chat's call.
pub fn is_in(app: &App, room_id: &str) -> bool {
    app.call.borrow().as_ref().is_some_and(|c| c.room_id == room_id)
}

/// The call notification's buttons.
pub fn answer_ring(app: &Rc<App>, room_id: &str) {
    crate::ring::answer(app, room_id);
}

pub fn decline_ring(app: &Rc<App>, room_id: &str) {
    crate::ring::decline(app, room_id);
}

/// A ringing call was answered here: tell the server and go into it.
pub fn accept(app: &Rc<App>, room_id: &str) {
    if let Some(s) = app.session() {
        let room = room_id.to_string();
        tokio::spawn(async move {
            let _ = s.call_accept(&room).await;
        });
    }
    enter(app, room_id, false);
}

/// How long to wait before trying to join again: short at first, never more than ten seconds.
fn retry_wait(failures: u32) -> Duration {
    Duration::from_secs((1u64 << failures.min(4)).min(10))
}

/// The background choices in the call settings, in order, as they are kept in the prefs.
const BACKGROUNDS: [&str; 3] = ["off", "blur", "remove"];
/// What can stand behind me instead of the room.
const COLOURS: [[u8; 3]; 6] = [[0x2f, 0x6f, 0x94], [0x3d, 0x5a, 0x4a], [0x6a, 0x4f, 0x73], [0x8a, 0x5a, 0x3c], [0x39, 0x43, 0x4d], [0xe6, 0xea, 0xed]];

pub fn colours() -> ModelRc<slint::Color> {
    ModelRc::new(VecModel::from(COLOURS.map(|[r, g, b]| slint::Color::from_rgb_u8(r, g, b)).to_vec()))
}

fn background(p: &crate::prefs::Prefs) -> hearth_call::Background {
    match p.call_background.as_str() {
        "blur" => hearth_call::Background::Blur,
        "remove" => hearth_call::Background::Colour(COLOURS[(p.call_colour.max(0) as usize).min(COLOURS.len() - 1)]),
        _ => hearth_call::Background::Off,
    }
}

/// Swaps left and right, row by row.
fn mirrored(rgba: &[u8], width: u32, height: u32) -> SharedPixelBuffer<slint::Rgba8Pixel> {
    let mut out = SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
    let row = (width as usize).max(1);
    for (to, from) in out.make_mut_slice().chunks_exact_mut(row).zip(rgba.chunks_exact(row * 4)) {
        for (to, p) in to.iter_mut().zip(from.as_chunks::<4>().0.iter().rev()) {
            *to = slint::Rgba8Pixel::new(p[0], p[1], p[2], p[3]);
        }
    }
    out
}

/// Whether one tile is shown large and which, after the tiles changed from `before` to `after`
/// (tile ids). A screen share that just started is shown large, like on Android. When it ends,
/// the layout from before it comes back. Otherwise the large tile stays the same person's.
fn large_tile(before: &[String], after: &[String], (large, index): (bool, usize), saved: &mut Option<(bool, String)>) -> (bool, usize) {
    let share = |id: &String| id.starts_with(hearth_call::SCREEN);
    let place = |id: &String| after.iter().position(|a| a == id);
    let was = before.get(index);
    if let Some(i) = after.iter().position(|a| share(a) && !before.contains(a)) {
        if !before.iter().any(share) {
            *saved = Some((large, was.cloned().unwrap_or_default()));
        }
        return (true, i);
    }
    let result = match was {
        Some(id) if place(id).is_some() => (large, place(id).unwrap_or(0)),
        // someone else is still sharing
        Some(id) if share(id) && after.iter().any(share) => (large, after.iter().position(share).unwrap_or(0)),
        Some(id) if share(id) => match saved.as_ref().and_then(|(l, id)| place(id).map(|i| (*l, i))) {
            Some((l, i)) => (large && l, i),
            None => (false, 0),
        },
        _ => (large, 0),
    };
    if !after.iter().any(share) {
        *saved = None;
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn mirror_swaps_left_and_right_only() {
        // an "L", which reads wrong when mirrored
        let l: Vec<u8> = b"#..#..##.".iter().flat_map(|p| [*p, 1, 2, 255]).collect();
        let turned: Vec<u8> = super::mirrored(&l, 3, 3).as_slice().iter().map(|p| p.r).collect();
        assert_eq!(turned, b"..#..#.##");
    }
}

#[cfg(test)]
mod large_tile_tests {
    use super::large_tile;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.strip_prefix('*').map(|s| format!("{}{s}", hearth_call::SCREEN)).unwrap_or(n.to_string())).collect()
    }

    #[test]
    fn grid_comes_back_after_a_share() {
        let mut saved = None;
        let (plain, sharing) = (ids(&["me", "mira"]), ids(&["me", "mira", "*mira"]));
        let now = large_tile(&plain, &sharing, (false, 0), &mut saved);
        assert_eq!(now, (true, 2));
        assert_eq!(large_tile(&sharing, &plain, now, &mut saved), (false, 0));
        assert_eq!(saved, None);
    }

    #[test]
    fn a_person_picked_before_the_share_comes_back() {
        let mut saved = None;
        let (plain, sharing) = (ids(&["me", "mira", "sam"]), ids(&["me", "mira", "*mira", "sam"]));
        let now = large_tile(&plain, &sharing, (true, 2), &mut saved);
        assert_eq!(now, (true, 2));
        assert_eq!(large_tile(&sharing, &plain, now, &mut saved), (true, 2));
    }

    #[test]
    fn a_choice_made_during_the_share_stays() {
        let (plain, sharing) = (ids(&["me", "mira", "sam"]), ids(&["me", "mira", "*mira", "sam"]));
        // another tile picked
        let mut saved = Some((false, "me".to_string()));
        assert_eq!(large_tile(&sharing, &plain, (true, 3), &mut saved), (true, 2));
        // back to the grid
        let mut saved = Some((true, "sam".to_string()));
        assert!(!large_tile(&sharing, &plain, (false, 2), &mut saved).0);
    }

    #[test]
    fn a_second_share_takes_over_and_then_the_grid() {
        let mut saved = None;
        let (none, one, two) = (ids(&["me", "a", "b"]), ids(&["me", "a", "*a", "b"]), ids(&["me", "a", "*a", "b", "*b"]));
        let now = large_tile(&none, &one, (false, 0), &mut saved);
        let now = large_tile(&one, &two, now, &mut saved);
        assert_eq!(now, (true, 4));
        let now = large_tile(&two, &one, now, &mut saved);
        assert_eq!(now, (true, 2));
        assert_eq!(large_tile(&one, &none, now, &mut saved), (false, 0));
    }

    #[test]
    fn someone_leaving_keeps_the_large_person() {
        assert_eq!(large_tile(&ids(&["me", "a", "b"]), &ids(&["me", "b"]), (true, 2), &mut None), (true, 1));
        assert_eq!(large_tile(&ids(&["me", "a"]), &ids(&["me"]), (true, 1), &mut None), (true, 0));
    }
}
