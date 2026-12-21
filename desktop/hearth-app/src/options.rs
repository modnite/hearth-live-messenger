//! Options window: Ember's pages, one card of rows each.
use hearth_core::backup_sync::Saved;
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
}

const PAGES: [&str; 8] = ["Profile", "Username and password", "Privacy", "Chats and calls", "Notifications and sounds", "Files and backup", "Appearance", "About"];
const SWATCHES: [&str; 10] = ["blue", "royal", "teal", "green", "amber", "red", "pink", "violet", "graphite", "custom"];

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
        "appearance" => 6,
        "about" => 7,
        _ => 0,
    };
    if let Some(o) = app.options.borrow().clone() {
        o.win.set_page(idx);
        o.show_page(app);
        crate::front::raise(o.win.window());
        return;
    }
    let Ok(win) = OptionsWindow::new() else { return };
    let o = Rc::new(Options { win, fields: RefCell::new(HashMap::new()), search: RefCell::new(String::new()), picker_was: RefCell::new(None) });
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
    on!(on_field_done, |o, app, key, text| {
        let _ = &app;
        let k = key.trim_end_matches(":edit").to_string();
        o.fields.borrow_mut().insert(k, text.to_string());
    });
    on!(on_done, |o, app| {
        let _ = &app;
        let _ = o.win.hide();
    });
    *app.options.borrow_mut() = Some(o.clone());
    app.apply_look();
    o.show_page(app);
    crate::front::raise(o.win.window());
}

impl Options {
    /// Show the page again (the About page's update row changed).
    pub fn refresh(&self, app: &App) {
        self.show_page(app);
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
                action("two-step", "Two-step sign-in", "Set up", false),
                action("sign-out", "Sign out", "Sign out", true),
            ],
            "Privacy" => vec![
                action("friend-code", "My friend code", "Show", false),
                action("invite", "Invite someone", "Make an invite code", false),
                action("blocked", "Blocked", "Show", false),
                action("forget-device", "Forget this device", "Forget", true),
            ],
            "Chats and calls" => vec![
                switch("says", "\u{201c}Name says:\u{201d} lines", p.says),
                switch("shake", "Shake the window when someone sends a nudge", p.shake_on_nudge),
                switch("keep-running", "Keep running in the notification area when I close the window", p.keep_running),
                // Bulk purge of my pinned history; the first click asks, the second clears.
                if self.fields.borrow().contains_key("clear-pins:armed") {
                    action("clear-pins", "Clear pinned history in every chat?", "Clear", true)
                } else {
                    action("clear-pins", "Pinned history", "Clear", true)
                },
            ],
            "Notifications and sounds" => vec![
                switch("notify", "Show a notification when a message arrives", p.notify),
                switch("chat-sounds", "Sounds in chats", p.chat_sounds),
                switch("sounds", "Notification sound and ringtone", p.sounds),
            ],
            "Files and backup" => vec![
                value("Save downloads to", &hearth_core::store::data_dir().join("downloads").display().to_string()),
                action("open-downloads", "", "Open folder", false),
                item("title", "", "Backup"),
                switch("backup-sync", "Keep in sync with my other devices", backup.as_ref().map(|b| b.enabled()).unwrap_or(false)),
                action("backup-now", &crate::backup::last_line(backup.as_ref().map(|b| b.last_at()).unwrap_or(0)), "Back up now", false),
            ],
            "Appearance" => vec![
                choice("theme", "Theme", &["Light", "Dark", "Black"], p.theme),
                SettingItem {
                    options: ModelRc::new(VecModel::from(SWATCHES.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>())),
                    selected: p.accent,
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
            ],
        };
        self.fields.borrow_mut().clear();
        self.win.set_items(ModelRc::new(VecModel::from(items)));
        let custom = crate::app::parse_hex(&app.prefs.borrow().accent_custom);
        self.win.set_custom_accent(custom.map(hex_colour).unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0)));
        if PAGES.get(page) == Some(&"About") {
            if let Some(s) = app.session() {
                tokio::spawn(async move {
                    if let Ok(info) = s.api().server_info().await {
                        ui(move |app| {
                            if let Some(o) = app.options.borrow().clone() {
                                if o.win.get_page() == 7 {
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
        if key == "backup-sync" {
            if let Some(b) = app.backup.sync() {
                b.set_enabled(v);
            }
            return;
        }
        {
            let mut p = app.prefs.borrow_mut();
            match key {
                "says" => p.says = v,
                "shake" => p.shake_on_nudge = v,
                "keep-running" => p.keep_running = v,
                "notify" => p.notify = v,
                "sounds" => p.sounds = v,
                "chat-sounds" => p.chat_sounds = v,
                "update-notify" => p.update_notify = v,
                "tiles" => p.tiles = v,
                "footer" => p.footer = v,
                "doodles" => p.doodles = v,
                _ => {}
            }
            p.save();
            crate::sounds::set_prefs(p.chat_sounds, p.sounds);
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
                "theme" => p.theme = i,
                "density" => p.compact = i == 1,
                "accent" if i == crate::app::CUSTOM_ACCENT => {
                    drop(p);
                    self.open_picker(app);
                    return;
                }
                "accent" => p.accent = i,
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
                    let Some(f) = rfd::AsyncFileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "webp"]).pick_file().await else {
                        cb(Ok(String::new()));
                        return;
                    };
                    let path = f.path().to_path_buf();
                    let mime = mime_guess::from_path(&path).first_or_octet_stream().to_string();
                    cb(api.upload_avatar(path, &f.file_name(), &mime).await.map(|_| String::new()).map_err(|e| friendly(&e)));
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
                    let Some(f) = rfd::AsyncFileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "webp"]).pick_file().await else {
                        cb(Ok(String::new()));
                        return;
                    };
                    let path = f.path().to_path_buf();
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
                tokio::spawn(async move {
                    let r = api.change_password(&cur, &a).await;
                    let ok = r.is_ok();
                    cb(r.map(|_| "Password changed.".to_string()).map_err(|e| friendly(&e)));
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
            "two-step" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move {
                    let r = api.two_step().await.map(|st| format!("{:?}", st)).map_err(|e| friendly(&e));
                    cb(r);
                });
            }
            "sign-out" => {
                let _ = self.win.hide();
                app.main.global::<MainState>().invoke_sign_out();
            }
            "friend-code" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move { cb(api.friend_code().await.map(|c| format!("{:?}", c)).map_err(|e| friendly(&e))) });
            }
            "invite" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move { cb(api.create_invite().await.map(|c| format!("Invite code: {c}")).map_err(|e| friendly(&e))) });
            }
            "blocked" => {
                let cb = self.busy_then(|_, _| {});
                tokio::spawn(async move {
                    cb(api
                        .blocks()
                        .await
                        .map(|b| if b.is_empty() { "Nobody.".to_string() } else { b.iter().map(|u| u.display_name.clone().or(u.username.clone()).unwrap_or_default()).collect::<Vec<_>>().join(", ") })
                        .map_err(|e| friendly(&e)))
                });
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
                let Some(sync) = app.backup.sync() else { return };
                let cb = self.busy_then(|app, o| o.show_page(app));
                tokio::spawn(async move { 
                    cb(match sync.save_now().await {
                        Ok(Saved::NoPassword) => Err("Sign out and sign in with your password once, then backups can run.".into()),
                        Ok(Saved::CannotOpen) => Err("The newest backup is under another password. Sign in with your password to restore it.".into()),
                        Ok(_) => Ok("Backed up.".to_string()),
                        Err(e) => Err(friendly(&e)),
                    })
                });
            }
            "open-downloads" => {
                let dir = hearth_core::store::data_dir().join("downloads");
                let _ = std::fs::create_dir_all(&dir);
                let _ = open::that_detached(dir);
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

struct SendBox(Box<dyn FnOnce(&Rc<App>, &Options)>);
// Only ever opened again on the UI thread (inside `ui`).
unsafe impl Send for SendBox {}

fn hex_colour(rgb: u32) -> slint::Color {
    slint::Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
