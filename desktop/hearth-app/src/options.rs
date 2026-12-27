//! Options window: Hearth Live Messenger for Android's pages, one card of rows each.
use crate::app::{friendly, ui, App};
use crate::pictures::{letter, name_colour};
use crate::*;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Options {
    pub win: OptionsWindow,
    fields: RefCell<HashMap<String, String>>,
    search: RefCell<String>,
    /// The accent before "Your colour" opened, put back on Cancel.
    picker_was: RefCell<Option<(i32, String)>>,
    /// The two-step key while setting up, then the recovery codes until they are saved.
    two_step: RefCell<(String, Vec<String>)>,
}

const PAGES: [&str; 9] = ["Profile", "Username and password", "Privacy", "Chats and calls", "Sticker packs", "Notifications and sounds", "Files and backup", "Appearance", "About"];
pub const APPEARANCE: i32 = 7;
pub const ABOUT: i32 = 8;
pub const SWATCHES: [&str; 11] = ["blue", "royal", "teal", "green", "amber", "orange", "red", "pink", "violet", "graphite", "custom"];

/// The accent number each swatch is saved under. Orange came last, after "your colour", so everyone keeps the colour they had.
const SWATCH_ACCENT: [i32; 11] = [0, 1, 2, 3, 4, 10, 5, 6, 7, 8, 9];

fn item(kind: &str, key: &str, label: &str) -> SettingItem {
    SettingItem { kind: kind.into(), key: key.into(), label: label.into(), selected: -1, progress: -1.0, ..Default::default() }
}
fn switch(key: &str, label: &str, on: bool) -> SettingItem {
    SettingItem { on, ..item("switch", key, label) }
}
fn value(label: &str, v: &str) -> SettingItem {
    SettingItem { value: v.into(), ..item("value", "", label) }
}
fn action(key: &str, label: &str, word: &str, danger: bool) -> SettingItem {
    SettingItem { value: word.into(), danger, ..item("action", key, label) }
}
fn choice(key: &str, label: &str, options: &[&str], selected: i32) -> SettingItem {
    let o: Vec<SharedString> = options.iter().map(|s| (*s).into()).collect();
    SettingItem { options: ModelRc::new(VecModel::from(o)), selected, ..item("choice", key, label) }
}
fn field(key: &str, label: &str, v: &str, password: bool) -> SettingItem {
    SettingItem { value: v.into(), ..item(if password { "password" } else { "field" }, key, label) }
}

pub fn open(app: &Rc<App>, page: &str) {
    let idx = match page {
        "appearance" => APPEARANCE,
        "about" => ABOUT,
        _ => 0,
    };
    if let Some(o) = app.options.borrow().clone() {
        o.win.set_page(idx);
        o.show_page(app);
        crate::front::raise(&o.win);
        return;
    }
    let Ok(win) = OptionsWindow::new() else { return };
    let o = Rc::new(Options { win, fields: RefCell::new(HashMap::new()), search: RefCell::new(String::new()), picker_was: RefCell::new(None), two_step: RefCell::default() });
    o.win.set_page(idx);
    let w = Rc::downgrade(&o);
    let a = Rc::downgrade(app);
    macro_rules! on {
        ($method:ident, |$o:ident, $app:ident $(, $arg:ident)*| $body:expr) => {{
            let w = w.clone();
            let a = a.clone();
            o.win.$method(move |$($arg),*| {
                if let (Some($o), Some($app)) = (w.upgrade(), a.upgrade()) {
                    $body
                }
            });
        }};
    }
    on!(on_page_changed, |o, app, _i| o.show_page(&app));
    on!(on_search, |o, app, t| {
        *o.search.borrow_mut() = t.to_lowercase();
        if let Some(i) = PAGES.iter().position(|p| p.to_lowercase().contains(&t.to_lowercase())) {
            o.win.set_page(i as i32);
        }
        o.show_page(&app);
    });
    on!(on_switched, |o, app, key, v| o.switched(&app, &key, v));
    on!(on_chose, |o, app, key, i| o.chose(&app, &key, i));
    on!(on_previewed, |o, app, key, v| {
        let _ = &o;
        if key == "wallpaper-dim" {
            for c in app.convs.borrow().values() {
                c.win.set_wall_dim(v.clamp(0, 70) as f32 / 100.0);
            }
        }
    });
    on!(on_act, |o, app, key| o.act(&app, &key));
    on!(on_picker_moved, |o, app, h, s| {
        let rgb = crate::app::picker_colour(h, s);
        o.win.set_picker_code(format!("#{rgb:06X}").into());
        o.win.set_picker_full(hex_colour(crate::app::picker_colour(h, 100)));
        o.preview_accent(&app, rgb);
    });
    on!(on_picker_code_done, |o, app, t| {
        if let Some(rgb) = crate::app::parse_hex(&t) {
            let (h, s) = crate::app::picker_sliders(rgb);
            o.win.set_picker_hue(h);
            o.win.set_picker_strength(s);
            o.win.set_picker_full(hex_colour(crate::app::picker_colour(h, 100)));
            o.preview_accent(&app, rgb);
        }
    });
    on!(on_picker_close, |o, app, keep| o.close_picker(&app, keep));
    on!(on_two_step_act, |o, app, what| o.two_step_act(&app, &what));
    on!(on_field_done, |o, app, key, text| {
        let _ = &app;
        let k = key.trim_end_matches(":edit").to_string();
        o.fields.borrow_mut().insert(k, text.to_string());
    });
    on!(on_done, |o, app| {
        let _ = &app;
        let _ = o.win.hide();
    });
    crate::packs::wire(&o.win);
    *app.options.borrow_mut() = Some(o.clone());
    app.apply_look();
    o.show_page(app);
    crate::front::raise(&o.win);
}

impl Options {
    /// Show the page again (the About page's update row changed).
    pub fn refresh(&self, app: &App) {
        self.show_page(app);
    }

    /// Show how the backup stands, if its page is the one up.
    pub fn backup_changed(&self, app: &App) {
        if PAGES.get(self.win.get_page() as usize) == Some(&"Files and backup") {
            self.show_page(app);
        }
    }

    fn show_page(&self, app: &App) {
        let page = self.win.get_page() as usize;
        let p = app.prefs.borrow().clone();
        let backup = app.backup.sync();
        let me = app.account.borrow().as_ref().and_then(|a| a.me()).unwrap_or_default();
        let name = me.name().to_string();
        self.win.set_letter(letter(&name).into());
        self.win.set_fill(name_colour(&name, me.avatar_color.as_deref()));
        self.win.set_status(SharedString::new());
        let server = app.main.global::<MainState>().get_server().to_string();
        let items: Vec<SettingItem> = match PAGES.get(page).copied().unwrap_or("Profile") {
            "Profile" => {
                let pic = app.avatar(me.avatar.as_deref());
                vec![
                    SettingItem { has_picture: pic.is_some(), picture: pic.map(|p| p.0).unwrap_or_default(), ..item("picture", "picture", "Picture") },
                    field("display-name", "Display name", &name, false),
                    field("personal-message", "Personal message", &me.status_message.clone().unwrap_or_default(), false),
                    action("save-profile", "", "Save", false),
                ]
            }
            "Username and password" => vec![
                value("Username", &me.username.clone().unwrap_or_default()),
                value("Server", &server),
                field("current-password", "Current password", "", true),
                field("new-password", "New password", "", true),
                field("new-password-2", "New password again", "", true),
                action("change-password", "", "Change password", false),
                field("new-username", "New username", "", false),
                action("change-username", "", "Change username", false),
                item("two-step", "two-step", "Two-step sign-in"),
                action("sign-out", "Sign out", "Sign out", true),
            ],
            "Privacy" => {
                let mut items = vec![
                    action("friend-code", "My friend code", "Show", false),
                    action("new-friend-code", "", "New code", false),
                    action("invite", "Invite someone", "Make an invite code", false),
                    action("forget-device", "Forget this device", "Forget", true),
                ];
                let d = app.data.borrow();
                if !d.blocked_people.is_empty() {
                    items.push(item("title", "", "Blocked"));
                    items.extend(d.blocked_people.iter().map(|(id, name)| action(&format!("unblock:{id}"), name, "Unblock", false)));
                }
                items
            }
            "Chats and calls" => {
                let mut items = vec![
                    switch("enter-sends", "Enter sends", p.enter_sends),
                    switch("says", "\u{201c}Name says:\u{201d} lines", p.says),
                    switch("shake", "Shake the window when someone sends a nudge", p.shake_on_nudge),
                    switch("send-hd", "Send photos and videos in HD", p.send_hd),
                    switch("keep-running", "Keep running in the notification area when I close the window", p.keep_running),
                    // Bulk purge of my pinned history; the first click asks, the second clears.
                    if self.fields.borrow().contains_key("clear-pins:armed") {
                        action("clear-pins", "Clear pinned history in every chat?", "Clear", true)
                    } else {
                        action("clear-pins", "Pinned history", "Clear", true)
                    },
                ];
                // Kept by the server, for every device; one too old to know about it has no switch.
                let me = app.me();
                if me.voice_notes_off_since.is_some() {
                    items.insert(4, switch("voice-notes", "Voice notes", !me.voice_notes_off()));
                }
                items
            }
            "Sticker packs" => vec![],
            "Notifications and sounds" => {
                let mut items = vec![
                    switch("notify", "Show a notification when a message arrives", p.notify),
                    switch("taskbar", "Light up the taskbar button when a message arrives", p.taskbar),
                    switch("chat-sounds", "Sounds in chats", p.chat_sounds),
                    switch("sounds", "Notification sound and ringtone", p.sounds),
                ];
                if p.notify {
                    items.insert(1, switch("notify-text", "Show message text", p.notify_text));
                }
                items
            }
            "Files and backup" => vec![
                value("Save downloads to", &hearth_core::store::data_dir().join("downloads").display().to_string()),
                action("open-downloads", "", "Open folder", false),
                item("title", "", "Backup"),
                switch("backup-sync", "Keep in sync with my other devices", backup.as_ref().map(|b| b.enabled()).unwrap_or(false)),
                app.backup.row(),
            ],
            "Appearance" => vec![
                choice("theme", "Theme", &["Same as the computer", "Light", "Dark", "Black"], if p.theme == crate::prefs::SYSTEM_THEME { 0 } else { p.theme + 1 }),
                SettingItem {
                    options: ModelRc::new(VecModel::from(SWATCHES.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>())),
                    selected: SWATCH_ACCENT.iter().position(|a| *a == p.accent).unwrap_or(0) as i32,
                    ..item("swatches", "accent", "Accent colour")
                },
                switch("says", "\u{201c}Name says:\u{201d} lines", p.says),
                switch("tiles", "Framed picture tiles", p.tiles),
                choice("density", "Density", &["Comfortable", "Compact"], if p.compact { 1 } else { 0 }),
                choice("wallpaper", "Chat wallpaper", &["Default", "Accent colour", "Your photo"], match p.wallpaper.as_str() {
                    crate::wallpaper::ACCENT => 1,
                    crate::wallpaper::PHOTO => 2,
                    _ => 0,
                }),
                action("wallpaper-photo", "", if crate::wallpaper::photo_path().exists() { "Choose another photo" } else { "Choose a photo" }, false),
                switch("doodles", "Doodles", p.doodles),
                SettingItem { selected: p.wallpaper_dim, progress: 70.0, ..item("slider", "wallpaper-dim", "Dimming") },
                switch("footer", "Connection line under the list", p.footer),
                item("link", "reset-look", "Reset to Hearth defaults"),
            ],
            _ => vec![
                value("Software", &format!("Hearth Live Messenger {}", env!("CARGO_PKG_VERSION"))),
                value("Address", &server),
                value("Calls", "Native (LiveKit)"),
                item("title", "", "Updates"),
                match crate::updater::available() {
                    Some(v) => action("update", "Update available", &format!("Install {v}"), false),
                    None => action("update-check", &crate::updater::status(), "Check", false),
                },
                switch("update-notify", "Tell me about updates", p.update_notify),
                item("title", "", "Problems"),
                switch("crash-reports", "Send crash reports to your Hearth server", p.crash_reports),
            ],
        };
        self.fields.borrow_mut().clear();
        self.win.set_items(ModelRc::new(VecModel::from(items)));
        let custom = crate::app::parse_hex(&app.prefs.borrow().accent_custom);
        self.win.set_custom_accent(custom.map(hex_colour).unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0)));
        if self.win.get_packs_open() {
            crate::packs::show(app);
        }
        if PAGES.get(page) == Some(&"Username and password") {
            self.load_two_step(app);
        }
        if PAGES.get(page) == Some(&"About") {
            if let Some(s) = app.session() {
                tokio::spawn(async move {
                    if let Ok(info) = s.api().server_info().await {
                        ui(move |app| {
                            if let Some(o) = app.options.borrow().clone() {
                                if o.win.get_page() == ABOUT {
                                    o.win.set_status(format!("Server: {}", crate::app::server_line(&info)).into());
                                }
                            }
                        });
                    }
                });
            }
        }
    }

    fn switched(&self, app: &Rc<App>, key: &str, v: bool) {
        if key == "voice-notes" {
            let Some(s) = app.session() else { return self.show_page(app) };
            let api = s.api().clone();
            tokio::spawn(async move {
                let up = hearth_core::api::ProfileUpdate { voice_notes: Some(v), ..Default::default() };
                let r = api.update_profile(&up).await;
                ui(move |app| {
                    let failed = r.as_ref().err().map(friendly);
                    if let Ok(me) = r {
                        if let Some(u) = app.data.borrow_mut().users.get_mut(me.id.as_deref().unwrap_or("")) {
                            u.voice_notes_off_since = me.voice_notes_off_since;
                        }
                        app.voice_notes_changed();
                    }
                    // the switch shows what the server has
                    if let Some(o) = app.options.borrow().clone() {
                        o.show_page(app);
                        if let Some(e) = failed {
                            o.win.set_status(e.into());
                        }
                    }
                });
            });
            return;
        }
        if key == "backup-sync" {
            if let Some(b) = app.backup.sync() {
                b.set_enabled(v);
                if v {
                    crate::backup::save(app, false);
                }
            }
            return;
        }
        {
            let mut p = app.prefs.borrow_mut();
            match key {
                "says" => p.says = v,
                "shake" => p.shake_on_nudge = v,
                "enter-sends" => p.enter_sends = v,
                "send-hd" => p.send_hd = v,
                "keep-running" => p.keep_running = v,
                "notify" => p.notify = v,
                "notify-text" => p.notify_text = v,
                "taskbar" => p.taskbar = v,
                "sounds" => p.sounds = v,
                "chat-sounds" => p.chat_sounds = v,
                "update-notify" => p.update_notify = v,
                "crash-reports" => p.crash_reports = v,
                "tiles" => p.tiles = v,
                "footer" => p.footer = v,
                "doodles" => p.doodles = v,
                _ => {}
            }
            p.save();
            crate::sounds::set_prefs(p.chat_sounds, p.sounds);
        }
        if key == "notify" {
            self.show_page(app); // "Show message text" comes and goes with it
        }
        app.apply_look();
        for c in app.convs.borrow().values() {
            c.rebuild(app);
        }
    }

    fn chose(&self, app: &Rc<App>, key: &str, i: i32) {
        {
            let mut p = app.prefs.borrow_mut();
            match key {
                "theme" => p.theme = if i == 0 { crate::prefs::SYSTEM_THEME } else { i - 1 },
                "density" => p.compact = i == 1,
                "accent" if SWATCH_ACCENT.get(i as usize) == Some(&crate::app::CUSTOM_ACCENT) => {
                    drop(p);
                    self.open_picker(app);
                    return;
                }
                "accent" => p.accent = SWATCH_ACCENT.get(i as usize).copied().unwrap_or(0),
                "wallpaper-dim" => p.wallpaper_dim = i.clamp(0, 70),
                "wallpaper" => {
                    if i == 2 && !crate::wallpaper::photo_path().exists() {
                        drop(p);
                        self.act(app, "wallpaper-photo");
                        return;
                    }
                    p.wallpaper = [crate::wallpaper::DEFAULT, crate::wallpaper::ACCENT, crate::wallpaper::PHOTO][i.clamp(0, 2) as usize].into();
                }
                _ => {}
            }
            p.save();
        }
        app.apply_look();
        self.show_page(app);
    }

    fn open_picker(&self, app: &Rc<App>) {
        let (accent, custom) = {
            let p = app.prefs.borrow();
            (p.accent, p.accent_custom.clone())
        };
        // start from the saved colour, else the accent in use
        let rgb = crate::app::parse_hex(&custom).unwrap_or_else(|| {
            let c = self.win.global::<crate::H>().get_accent();
            ((c.red() as u32) << 16) | ((c.green() as u32) << 8) | c.blue() as u32
        });
        let (h, s) = crate::app::picker_sliders(rgb);
        *self.picker_was.borrow_mut() = Some((accent, custom));
        self.win.set_picker_hue(h);
        self.win.set_picker_strength(s);
        self.win.set_picker_code(format!("#{rgb:06X}").into());
        self.win.set_picker_full(hex_colour(crate::app::picker_colour(h, 100)));
        self.win.set_picker_open(true);
        self.preview_accent(app, rgb);
    }

    /// Every open window shows the colour at once; nothing is saved until Use.
    fn preview_accent(&self, app: &Rc<App>, rgb: u32) {
        {
            let mut p = app.prefs.borrow_mut();
            p.accent = crate::app::CUSTOM_ACCENT;
            p.accent_custom = format!("#{rgb:06X}");
        }
        app.apply_theme();
    }

    fn close_picker(&self, app: &Rc<App>, keep: bool) {
        self.win.set_picker_open(false);
        let was = self.picker_was.borrow_mut().take();
        {
            let mut p = app.prefs.borrow_mut();
            if !keep {
                if let Some((accent, custom)) = was {
                    p.accent = accent;
                    p.accent_custom = custom;
                }
            }
            p.save();
        }
        app.apply_look();
        self.show_page(app);
    }

    fn field(&self, key: &str) -> String {
        self.fields.borrow().get(key).cloned().unwrap_or_default()
    }

    fn busy_then(&self, done: impl FnOnce(&Rc<App>, &Options) + 'static) -> impl FnOnce(Result<String, String>) + Send + 'static {
        self.win.set_busy(true);
        let done = std::sync::Mutex::new(Some(SendBox(Box::new(done))));
        move |r: Result<String, String>| {
            let done = done.lock().ok().and_then(|mut d| d.take());
            ui(move |app| {
                if let Some(o) = app.options.borrow().clone() {
                    o.win.set_busy(false);
                    match r {
                        Ok(msg) => {
                            if let Some(d) = done {
                                (d.0)(app, &o);
                            }
                            o.win.set_status(msg.into());
                        }
                        Err(e) => o.win.set_status(e.into()),
                    }
                }
            });
        }
    }

    fn act(&self, app: &Rc<App>, key: &str) {
        match key {
            "update" => return crate::updater::offer(app, true),
            "update-check" => return crate::updater::check_now(),
            _ => {}
        }
        let Some(s) = app.session() else { return };
        let api = s.api().clone();
        match key {
            "save-profile" => {
                let name = self.field("display-name");
                let msg = self.field("personal-message");
                let cb = self.busy_then(|app, _| app.reload_everything());
                tokio::spawn(async move {
                    let up = hearth_core::api::ProfileUpdate {
                        display_name: if name.trim().is_empty() { None } else { Some(name) },
                        status_message: Some(msg),
                        ..Default::default()
                    };
                    cb(api.update_profile(&up).await.map(|_| "Saved.".to_string()).map_err(|e| friendly(&e)));
                });
            }
            "picture" => {
                let cb = self.busy_then(|app, o| {
                    app.pictures.clear();
                    app.reload_everything();
                    o.show_page(app);
                });
                tokio::spawn(async move {
                    let Some(f) = crate::files::pick(crate::files::Ask { kinds: ("Pictures", &["png", "jpg", "jpeg", "gif", "webp"]), ..Default::default() }).await else {
                        cb(Ok(String::new()));
                        return;
                    };
                    let path = f;
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let mime = mime_guess::from_path(&path).first_or_octet_stream().to_string();
                    cb(api.upload_avatar(path, &name, &mime).await.map(|_| String::new()).map_err(|e| friendly(&e)));
                });
            }
            "wallpaper-photo" => {
                let cb = self.busy_then(|app, o| {
                    {
                        let mut p = app.prefs.borrow_mut();
                        if crate::wallpaper::photo_path().exists() {
                            p.wallpaper = crate::wallpaper::PHOTO.into();
                        }
                        p.save();
                    }
                    app.apply_look();
                    o.show_page(app);
                });
                tokio::spawn(async move {
                    let Some(f) = crate::files::pick(crate::files::Ask { kinds: ("Pictures", &["png", "jpg", "jpeg", "webp"]), ..Default::default() }).await else {
                        cb(Ok(String::new()));
                        return;
                    };
                    let path = f;
                    let r = tokio::task::spawn_blocking(move || crate::wallpaper::save_photo(&path)).await;
                    cb(match r {
                        Ok(Ok(())) => Ok(String::new()),
                        _ => Err("That picture could not be used.".to_string()),
                    });
                });
            }
            "remove-picture" => {
                let cb = self.busy_then(|app, o| {
                    app.reload_everything();
                    o.show_page(app);
                });
                tokio::spawn(async move { cb(api.delete_avatar().await.map(|_| String::new()).map_err(|e| friendly(&e))) });
            }
            "change-password" => {
                let (cur, a, b) = (self.field("current-password"), self.field("new-password"), self.field("new-password-2"));
                if a != b {
                    self.win.set_status("The new passwords are not the same.".into());
                    return;
                }
                let cb = self.busy_then(|_, _| {});
                let sync = app.backup.sync();
                let account = app.account.borrow().clone();
                tokio::spawn(async move {
                    let r = api.change_password(&cur, &a).await;
                    let ok = r.is_ok();
                    cb(r.map(|_| "Password changed.".to_string()).map_err(|e| friendly(&e)));
                    if let Some(account) = account.filter(|_| ok) {
                        account.password_changed().await;
                    }
                    // The backup opens with the account password, so it goes under the new one.
                    if let Some(sync) = sync.filter(|_| ok) {
                        if let Err(e) = sync.password_changed(&a).await {
                            log::warn!("backup after the password change: {e}");
                        }
                    }
                });
            }
            "change-username" => {
                let (cur, name) = (self.field("current-password"), self.field("new-username"));
                let cb = self.busy_then(|app, o| {
                    app.reload_everything();
                    o.show_page(app);
                });
                tokio::spawn(async move { cb(api.change_username(&cur, &name).await.map(|_| "Username changed.".to_string()).map_err(|e| friendly(&e))) });
            }
            "sign-out" => {
                let _ = self.win.hide();
                app.main.global::<MainState>().invoke_sign_out();
            }
            "friend-code" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move { cb(api.friend_code().await.map(|c| c.readable()).map_err(|e| friendly(&e))) });
            }
            "new-friend-code" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move { cb(api.regenerate_friend_code().await.map(|c| c.readable()).map_err(|e| friendly(&e))) });
            }
            "invite" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move { cb(api.create_invite().await.map(|c| format!("Invite code: {c}")).map_err(|e| friendly(&e))) });
            }
            _ if key.starts_with("unblock:") => {
                let id = key["unblock:".len()..].to_string();
                let gone = id.clone();
                let cb = self.busy_then(move |app, o| {
                    app.data.borrow_mut().blocked_people.retain(|p| p.0 != gone);
                    app.reload_everything();
                    o.show_page(app);
                });
                tokio::spawn(async move { cb(api.unblock(&id).await.map(|_| String::new()).map_err(|e| friendly(&e))) });
            }
            "forget-device" => {
                if let Some(acc) = app.account.borrow().clone() {
                    let cb = self.busy_then(|_, _| {});
                    tokio::spawn(async move {
                        acc.forget_remembered_device().await;
                        cb(Ok("Done.".into()));
                    });
                }
            }
            "clear-pins" => {
                let armed = self.fields.borrow_mut().remove("clear-pins:armed").is_some();
                if !armed {
                    self.fields.borrow_mut().insert("clear-pins:armed".into(), String::new());
                    self.show_page(app);
                    return;
                }
                let cb = self.busy_then(|app, o| o.show_page(app));
                tokio::spawn(async move { cb(api.purge_all_pins().await.map(|_| "Pinned history cleared.".to_string()).map_err(|e| friendly(&e))) });
            }
            "backup-now" => {
                crate::backup::save(app, true);
            }
            "open-downloads" => {
                let dir = hearth_core::store::data_dir().join("downloads");
                let _ = std::fs::create_dir_all(&dir);
                crate::files::open(dir);
            }
            "reset-look" => {
                {
                    let mut p = app.prefs.borrow_mut();
                    let d = crate::prefs::Prefs::default();
                    p.theme = d.theme;
                    p.accent = d.accent;
                    p.accent_custom = d.accent_custom;
                    p.says = d.says;
                    p.tiles = d.tiles;
                    p.compact = d.compact;
                    p.footer = d.footer;
                    p.wallpaper = d.wallpaper;
                    p.doodles = d.doodles;
                    p.wallpaper_dim = d.wallpaper_dim;
                    p.save();
                }
                app.apply_look();
                self.show_page(app);
            }
            _ => {}
        }
    }
}

/// Two-step sign-in, with Android's steps: scan or copy the key, prove it with a code, save the recovery codes.
impl Options {
    /// Whether it is on, for the row. Kept out of the page's items so that typed passwords stay put.
    fn load_two_step(&self, app: &App) {
        let Some(s) = app.session() else { return };
        let api = s.api().clone();
        tokio::spawn(async move {
            let r = api.two_step().await;
            ui(move |app| {
                let Some(o) = app.options.borrow().clone() else { return };
                match r {
                    Ok(st) => {
                        o.win.set_two_step_state(if st.enabled { "on" } else { "off" }.into());
                        o.win.set_two_step_text(st.summary().into());
                    }
                    Err(e) => log::warn!("two-step status: {e}"),
                }
            });
        });
    }

    fn show_two_step(&self, card: &str) {
        self.win.set_two_step_code(SharedString::new());
        self.win.set_two_step_password(SharedString::new());
        self.win.set_two_step_error(SharedString::new());
        self.win.set_two_step_done(SharedString::new());
        self.win.set_two_step_card(card.into());
    }

    /// Run a request with the card's buttons resting; a failure shows on the card, or on the page when none is open.
    fn two_step_request<T: Send + 'static>(
        &self,
        work: impl std::future::Future<Output = hearth_core::error::Result<T>> + Send + 'static,
        done: impl FnOnce(&Rc<App>, &Options, T) + Send + 'static,
    ) {
        self.win.set_busy(true);
        self.win.set_status(SharedString::new());
        self.win.set_two_step_error(SharedString::new());
        tokio::spawn(async move {
            let r = work.await;
            ui(move |app| {
                let Some(o) = app.options.borrow().clone() else { return };
                o.win.set_busy(false);
                match r {
                    Ok(v) => done(app, &o, v),
                    Err(e) if o.win.get_two_step_card().is_empty() => o.win.set_status(friendly(&e).into()),
                    Err(e) => o.win.set_two_step_error(friendly(&e).into()),
                }
            });
        });
    }

    fn two_step_act(&self, app: &Rc<App>, what: &str) {
        let Some(s) = app.session() else { return };
        let api = s.api().clone();
        let code = self.win.get_two_step_code().trim().to_string();
        match what {
            "open" => match self.win.get_two_step_state().as_str() {
                "on" => self.show_two_step("off"),
                "off" => self.two_step_request(async move { api.two_step_setup().await }, |_, o, setup| {
                    let secret = setup.secret.unwrap_or_default();
                    o.win.set_two_step_qr(setup.uri.as_deref().and_then(qr_picture).unwrap_or_default());
                    o.win.set_two_step_key(grouped_key(&secret).into());
                    *o.two_step.borrow_mut() = (secret, vec![]);
                    o.show_two_step("setup");
                }),
                // The status never arrived: ask again.
                _ => self.load_two_step(app),
            },
            "turn-on" => {
                if code.is_empty() {
                    return;
                }
                self.two_step_request(async move { api.two_step_enable(&code).await }, |app, o, r| {
                    let codes = r.recovery.unwrap_or_default();
                    let half = codes.len().div_ceil(2);
                    o.win.set_two_step_codes_left(code_rows(&codes[..half]));
                    o.win.set_two_step_codes_right(code_rows(&codes[half..]));
                    *o.two_step.borrow_mut() = (String::new(), codes);
                    o.show_two_step("codes");
                    o.load_two_step(app);
                });
            }
            "turn-off" => {
                let password = self.win.get_two_step_password().to_string();
                if code.is_empty() || password.is_empty() {
                    return;
                }
                self.two_step_request(async move { api.two_step_disable(&password, &code).await }, |app, o, _| {
                    o.show_two_step("");
                    o.load_two_step(app);
                });
            }
            "copy-key" => {
                crate::clipboard::set_text(self.win.window(), &self.two_step.borrow().0);
                self.win.set_two_step_done("copied".into());
            }
            "copy-codes" => {
                crate::clipboard::set_text(self.win.window(), &self.two_step.borrow().1.join("\n"));
                self.win.set_two_step_done("copied".into());
            }
            "save-codes" => {
                let text = self.two_step.borrow().1.join("\n") + "\n";
                tokio::spawn(async move {
                    let Some(f) = crate::files::save("hearth-recovery-codes.txt", crate::files::Ask { kinds: ("Text", &["txt"]), ..Default::default() }).await else { return };
                    let r = tokio::fs::write(f, text).await;
                    ui(move |app| {
                        let Some(o) = app.options.borrow().clone() else { return };
                        match r {
                            Ok(()) => o.win.set_two_step_done("saved".into()),
                            Err(e) => o.win.set_two_step_error(format!("Could not save the file: {e}").into()),
                        }
                    });
                });
            }
            // Cancel, or the recovery codes are saved: nothing secret stays behind.
            _ => {
                *self.two_step.borrow_mut() = Default::default();
                self.win.set_two_step_qr(Default::default());
                self.win.set_two_step_key(SharedString::new());
                self.win.set_two_step_codes_left(Default::default());
                self.win.set_two_step_codes_right(Default::default());
                self.show_two_step("");
            }
        }
    }
}

fn code_rows(codes: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(codes.iter().map(SharedString::from).collect::<Vec<_>>()))
}

/// The key in groups of four, two to a line, as authenticator apps show it.
fn grouped_key(secret: &str) -> String {
    let groups: Vec<String> = secret.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect()).collect();
    groups.chunks(2).map(|l| l.join(" ")).collect::<Vec<_>>().join("\n")
}

/// A QR code, one pixel per module with the four-module white border scanners need; always black on white.
fn qr_picture(text: &str) -> Option<slint::Image> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low).ok()?;
    let side = qr.size() + 8;
    let mut buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side as u32, side as u32);
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as i32 % side - 4, i as i32 / side - 4);
        let v = if qr.get_module(x, y) { 0 } else { 255 };
        *px = slint::Rgb8Pixel { r: v, g: v, b: v };
    }
    Some(slint::Image::from_rgb8(buf))
}

struct SendBox(Box<dyn FnOnce(&Rc<App>, &Options)>);
// Only ever opened again on the UI thread (inside `ui`).
unsafe impl Send for SendBox {}

fn hex_colour(rgb: u32) -> slint::Color {
    slint::Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
