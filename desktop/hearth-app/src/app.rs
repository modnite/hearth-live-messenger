//! The app controller: owns the windows, the signed-in account and the contact list. Lives on the
//! UI thread; work runs on the tokio runtime and comes back through `ui()`.
use crate::calls::CallCtl;
use crate::convo::Conv;
use crate::pictures::{letter, name_colour, Pictures};
use crate::prefs::Prefs;
use crate::*;
use hearth_core::account::{Account, AutoSignInStatus, RememberChoice};
use hearth_core::models::{presence, HearthUser, Room};
use hearth_core::session::SessionEvent;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Run `f` on the UI thread with the app.
pub fn ui<F: FnOnce(&Rc<App>) + Send + 'static>(f: F) {
    let _ = slint::invoke_from_event_loop(move || {
        let app = APP.with(|a| a.borrow().clone());
        if let Some(app) = app {
            f(&app);
        }
    });
}

/// The app, on the UI thread.
pub fn current() -> Option<Rc<App>> {
    APP.with(|a| a.borrow().clone())
}

#[derive(Clone, Debug)]
enum RowRef {
    Header(String),
    Contact(String),
    Group(String),
    Request(String),
    Blocked(String),
    Chat(String),
    Archived,
    Empty,
}

impl ListData {
    pub fn set_blocked(&mut self, people: Vec<hearth_core::models::UserCard>) {
        self.blocked_people = people
            .into_iter()
            .filter_map(|u| Some((u.id?, u.display_name.filter(|n| !n.is_empty()).or(u.username).unwrap_or_else(|| "Someone".into()))))
            .collect();
        self.blocked_people.sort_by_key(|p| p.1.to_lowercase());
        self.blocked = self.blocked_people.iter().map(|p| p.0.clone()).collect();
    }
}

#[derive(Default)]
pub struct ListData {
    pub users: HashMap<String, HearthUser>,
    pub contacts: HashSet<String>,
    pub incoming: Vec<HearthUser>,
    pub outgoing: Vec<HearthUser>,
    pub blocked: HashSet<String>,
    /// The same people with their names, for the lists that unblock them.
    pub blocked_people: Vec<(String, String)>,
    selected: Option<String>,
}

pub struct App {
    pub main: MainWindow,
    pub account: RefCell<Option<Arc<Account>>>,
    pub data: RefCell<ListData>,
    pub convs: RefCell<HashMap<String, Rc<Conv>>>,
    news: RefCell<crate::news::News>,
    pub call: RefCell<Option<Rc<CallCtl>>>,
    pub rings: RefCell<Vec<Rc<crate::ring::Ring>>>,
    /// When each chat was last nudged by someone else.
    nudged_at: RefCell<HashMap<String, std::time::Instant>>,
    pub options: RefCell<Option<Rc<crate::options::Options>>>,
    pub pictures: Pictures,
    pub prefs: RefCell<Prefs>,
    rows: RefCell<Vec<RowRef>>,
    rows_model: Rc<VecModel<ListRow>>,
    search: RefCell<String>,
    pictures_pending: Cell<bool>,
    drawer_pending: Cell<bool>,
    rebuild_pending: Cell<bool>,
    events_gen: Cell<u64>,
    new_group_ids: RefCell<Vec<String>>,
    /// Who is typing in each chat, for the Chats list ("typing…").
    list_typing: RefCell<HashMap<String, HashMap<String, std::time::Instant>>>,
    /// Who is sending or recording something in each chat, what, and when they last said so.
    sending: RefCell<HashMap<String, HashMap<String, (String, std::time::Instant)>>>,
    /// Automatic sign-ins that found no server, since the last one that did.
    auto_tries: Cell<usize>,
    /// Automatic Away: the computer's keyboard and mouse, what the server was last told, and the timer that asks.
    idle_watch: RefCell<Option<crate::idle::IdleWatch>>,
    idle_sent: Cell<Option<bool>>,
    idle_timer: slint::Timer,
    pub backup: crate::backup::Backup,
}

pub fn run() -> anyhow::Result<()> {
    let main = MainWindow::new()?;
    crate::startup::mark("window built");
    crate::backup::note_install();
    let prefs = Prefs::load();
    crate::sounds::set_prefs(prefs.chat_sounds, prefs.sounds);
    let rows_model = Rc::new(VecModel::<ListRow>::default());
    main.global::<MainState>().set_rows(ModelRc::from(rows_model.clone()));
    let app = Rc::new(App {
        main,
        account: RefCell::new(None),
        data: RefCell::new(ListData::default()),
        convs: RefCell::new(HashMap::new()),
        news: Default::default(),
        call: RefCell::new(None),
        rings: RefCell::new(vec![]),
        nudged_at: RefCell::new(HashMap::new()),
        options: RefCell::new(None),
        pictures: Pictures::default(),
        prefs: RefCell::new(prefs),
        rows: RefCell::new(vec![]),
        rows_model,
        search: RefCell::new(String::new()),
        rebuild_pending: Cell::new(false),
        pictures_pending: Cell::new(false),
        drawer_pending: Cell::new(false),
        events_gen: Cell::new(0),
        new_group_ids: RefCell::new(vec![]),
        list_typing: RefCell::new(HashMap::new()),
        sending: RefCell::new(HashMap::new()),
        auto_tries: Cell::new(0),
        idle_watch: RefCell::new(None),
        idle_sent: Cell::new(None),
        backup: Default::default(),
        idle_timer: slint::Timer::default(),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    let weak = Rc::downgrade(&app);
    app.idle_timer.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(10), move || {
        if let Some(app) = weak.upgrade() {
            app.idle_tick();
        }
    });
    app.apply_look();
    app.wire();
    app.load_saved();
    #[cfg(target_os = "linux")]
    crate::front::watch(app.main.window());
    app.main.show()?;
    crate::startup::mark("window shown");
    crate::startup::watch_first_frame(app.main.window());
    crate::tray::start();
    crate::updater::start(&app);
    {
        // closing the contact list keeps Hearth in the tray (when a tray is showing and "Keep running" is on)
        let a = Rc::downgrade(&app);
        app.main.window().on_close_requested(move || {
            let keep = a.upgrade().map(|app| app.prefs.borrow().keep_running).unwrap_or(false);
            if !(keep && crate::tray::visible()) {
                let _ = slint::quit_event_loop();
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    slint::run_event_loop_until_quit()?;
    app.prefs.borrow().save(); // one that failed while it ran gets another go
    crate::tray::stop();
    crate::notify::clear_all();
    // the window closed: leave any call cleanly, sign the socket off
    if let Some(c) = app.call.borrow().clone() {
        c.leave_now();
    }
    APP.with(|a| *a.borrow_mut() = None);
    hearth_call::quitting();
    Ok(())
}

impl App {
    pub fn session(&self) -> Option<hearth_core::session::Session> {
        self.account.borrow().as_ref().map(|a| a.session().clone())
    }

    pub fn me_id(&self) -> String {
        self.account.borrow().as_ref().and_then(|a| a.me()).and_then(|u| u.id).unwrap_or_default()
    }

    /// Me as last heard from the server, a change made on another device included.
    pub fn me(&self) -> HearthUser {
        let me = self.account.borrow().as_ref().and_then(|a| a.me()).unwrap_or_default();
        me.id.as_deref().and_then(|id| self.user(id)).unwrap_or(me)
    }

    /// My voice notes were switched on or off: the chats that are open follow.
    pub fn voice_notes_changed(&self) {
        for c in self.convs.borrow().values() {
            c.refresh_header(self);
            c.rebuild(self);
        }
    }

    pub fn apply_look(&self) {
        self.apply_theme();
        self.apply_wallpaper();
    }

    /// A font arrived (the emoji font, first start): lay text out again in every window.
    pub fn fonts_changed(&self) {
        let bump = |t: T| {
            let f = t.get_emoji_font();
            t.set_emoji_font("".into());
            t.set_emoji_font(f);
        };
        bump(self.main.global::<T>());
        self.main.window().request_redraw();
        for c in self.convs.borrow().values() {
            bump(c.win.global::<T>());
            c.win.window().request_redraw();
        }
    }

    pub(crate) fn apply_theme(&self) {
        let p = self.prefs.borrow();
        let theme = p.look(self.main.get_computer_dark());
        let (turn, scale) = accent_tint(p.accent, &p.accent_custom);
        let apply = |h: H, t: T| {
            h.set_mode(theme);
            h.set_hue_turn(turn);
            h.set_sat_scale(scale);
            t.set_compact(p.compact);
            t.set_tiles(p.tiles);
        };
        crate::tray::set_dark(theme != 0);
        crate::tray::dress(self.main.window());
        apply(self.main.global::<H>(), self.main.global::<T>());
        for c in self.convs.borrow().values() {
            crate::tray::dress(c.win.window());
            apply(c.win.global::<H>(), c.win.global::<T>());
            c.win.set_enter_sends(p.enter_sends);
        }
        if let Some(o) = self.options.borrow().as_ref() {
            crate::tray::dress(o.win.window());
            apply(o.win.global::<H>(), o.win.global::<T>());
        }
        if let Some(c) = self.call.borrow().as_ref() {
            crate::tray::dress(c.win.window());
            apply(c.win.global::<H>(), c.win.global::<T>());
        }
        for r in self.rings.borrow().iter() {
            apply(r.win.global::<H>(), r.win.global::<T>());
        }
        crate::shared::each_window(&apply);
        crate::group::each_window(&apply);
    }

    /// Puts the chosen chat wallpaper in every open chat window. The doodle tile is drawn once (on another thread) and shared.
    pub fn apply_wallpaper(&self) {
        let (kind, doodles, dim, theme) = {
            let p = self.prefs.borrow();
            let kind = match p.wallpaper.as_str() {
                crate::wallpaper::ACCENT => 1,
                crate::wallpaper::PHOTO => 2,
                _ => 0,
            };
            (kind, p.doodles, p.wallpaper_dim, p.look(self.main.get_computer_dark()))
        };
        let photo = if kind == 2 { crate::wallpaper::photo() } else { None };
        let kind = if kind == 2 && photo.is_none() { 0 } else { kind };
        let convs: Vec<_> = self.convs.borrow().values().cloned().collect();
        for c in convs {
            let accent = c.win.global::<H>().get_accent();
            let scale = c.win.window().scale_factor();
            let tile = if doodles && kind != 2 {
                let key = crate::wallpaper::TileKey {
                    ink: (accent.red(), accent.green(), accent.blue()),
                    dark: theme != 0,
                    scale_x100: (scale * 100.0).round() as u32,
                };
                crate::wallpaper::tile(key, || ui(|app| app.apply_wallpaper()))
            } else {
                None
            };
            c.win.set_wall_kind(kind);
            c.win.set_wall_accent(crate::wallpaper::accent_wash(accent, theme));
            c.win.set_wall_show_doodles(tile.is_some());
            if let Some(t) = tile {
                c.win.set_wall_doodles(t);
            }
            if let Some(ph) = &photo {
                c.win.set_wall_photo(ph.clone());
            }
            c.win.set_wall_dim(dim as f32 / 100.0);
        }
    }

    // ------------------------------------------------------------------ wiring
    fn wire(self: &Rc<Self>) {
        let s = self.main.global::<MainState>();
        let w = Rc::downgrade(self);
        macro_rules! cb {
            ($method:ident, |$app:ident $(, $arg:ident)*| $body:expr) => {{
                let w = w.clone();
                s.$method(move |$($arg),*| {
                    if let Some($app) = w.upgrade() {
                        $body
                    }
                });
            }};
        }
        self.main.on_computer_look_changed({
            let w = w.clone();
            move || {
                if let Some(app) = w.upgrade() {
                    app.apply_look();
                }
            }
        });
        cb!(on_sign_in, |app| app.sign_in());
        cb!(on_create_account, |app| app.open_web("register"));
        cb!(on_forgot_password, |app| app.open_web("forgot"));
        cb!(on_open_link, |app, which| app.open_web(&which));
        cb!(on_search_edited, |app, t| {
            *app.search.borrow_mut() = t.to_string();
            app.rebuild_list();
        });
        cb!(on_row_clicked, |app, i| app.row_clicked(i as usize));
        cb!(on_row_opened, |app, i| app.row_opened(i as usize));
        cb!(on_row_menu, |app, i, action| app.row_menu(i as usize, &action));
        cb!(on_header_toggled, |app, i| app.header_toggled(i as usize));
        cb!(on_set_status, |app, st| app.set_status(&st));
        cb!(on_edit_message, |app| app.prompt("message", "Personal message", "", "Personal message", &app.my_message(), "Save"));
        cb!(on_edit_name, |app| {
            let name = app.account.borrow().as_ref().and_then(|a| a.me()).map(|u| u.name().to_string()).unwrap_or_default();
            app.prompt("name", "Change my name", "", "Display name", &name, "Save")
        });
        cb!(on_add_contact, |app| app.prompt("add", "Add a contact", "", "Hearth username or friend code", "", "Send request"));
        cb!(on_new_group, |app| app.new_group());
        cb!(on_new_chat, |app| app.new_chat());
        cb!(on_tab_changed, |app, _t| app.rebuild_list());
        cb!(on_open_options, |app, page| crate::options::open(&app, &page));
        cb!(on_notice_act, |app| app.notice_act());
        cb!(on_notice_close, |app| app.main.global::<MainState>().set_notice(SharedString::new()));
        cb!(on_sign_out, |app| app.sign_out());
        cb!(on_quit, |app| {
            if let Some(c) = app.call.borrow().clone() {
                c.leave_now();
            }
            let _ = slint::quit_event_loop();
        });
        cb!(on_footer_clicked, |app| app.reconnect());
        cb!(on_restore_again, |app| crate::backup::again(&app));
        cb!(on_dialog_done, |app, key| app.dialog_done(&key));
        cb!(on_dialog_cancelled, |app, key| if key == crate::backup::KEY {
            app.main.global::<MainState>().set_dialog_open(true);
            crate::backup::answered(&app, false);
        });
        cb!(on_dialog_check, |app, i, v| {
            let s = app.main.global::<MainState>();
            let m = s.get_dialog_checks();
            if let Some(mut r) = m.row_data(i as usize) {
                r.checked = v;
                m.set_row_data(i as usize, r);
            }
        });
    }

    fn load_saved(self: &Rc<Self>) {
        let saved = hearth_core::store::SignInStore::load(&hearth_core::store::sign_in_file());
        let s = self.main.global::<MainState>();
        if let Some(server) = saved.server_url.clone() {
            s.set_server(display_server(&server).into());
        }
        if let Some(u) = saved.username.clone() {
            s.set_username(u.into());
        }
        // the two go together now (che, Dec 20)
        let remember = saved.remember_username || saved.remember_password;
        s.set_remember_me(remember);
        s.set_remember_password(remember);
        s.set_sign_in_automatically(saved.sign_in_automatically);
        self.fill_remembered_password();
        // --server <address> or HEARTH_URL wins over the saved one
        let args: Vec<String> = std::env::args().collect();
        let forced = args.iter().position(|a| a == "--server").and_then(|i| args.get(i + 1).cloned()).or_else(|| std::env::var("HEARTH_URL").ok());
        if let Some(server) = forced.clone() {
            s.set_server(display_server(&server).into());
        }
        self.check_server();
        s.set_sign_in_as(self.prefs.borrow().status.as_str().into());
        if saved.sign_in_automatically && saved.has_remembered_device() && forced.as_deref().map(|f| saved.server_url.as_deref().map(|s| s.contains(display_server(f).as_str())).unwrap_or(false)).unwrap_or(true) {
            if let Some(server) = saved.server_url {
                self.auto_sign_in(server);
            }
        }
    }

    // ------------------------------------------------------------------ sign-in
    /// "Remember my password" keeps a device token, not the password. The password box then shows dots, and signing
    /// in with them untouched uses the token.
    fn fill_remembered_password(&self) {
        let saved = hearth_core::store::SignInStore::load(&hearth_core::store::sign_in_file());
        let s = self.main.global::<MainState>();
        if saved.remember_password && saved.has_remembered_device() && saved.username.is_some() {
            s.set_password(REMEMBERED.into());
        } else if s.get_password() == REMEMBERED {
            s.set_password(SharedString::new());
        }
    }

    fn sign_in_remembered(self: &Rc<Self>, server: String, auto: bool, keep: bool) {
        let s = self.main.global::<MainState>();
        s.set_sign_in_error(SharedString::new());
        s.set_signing_in(true);
        tokio::spawn(async move {
            let account = match Account::new(&server) {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    let msg = friendly(&e);
                    ui(move |app| app.sign_in_failed(msg));
                    return;
                }
            };
            let r = account.resume().await;
            match r.status {
                AutoSignInStatus::SignedIn => {
                    if keep {
                        account.set_sign_in_automatically(auto);
                    } else {
                        account.forget_remembered_device().await;
                    }
                    ui(move |app| app.signed_in(account, None, true))
                }
                AutoSignInStatus::Failed => {
                    let msg = r.error.map(|e| friendly(&e)).unwrap_or_else(|| "The server did not answer.".into());
                    ui(move |app| app.sign_in_failed(msg))
                }
                _ => ui(|app| {
                    app.main.global::<MainState>().set_password(SharedString::new());
                    app.sign_in_failed("Type your password, please.".into())
                }),
            }
        });
    }

    fn check_server(&self) {
        let server = self.main.global::<MainState>().get_server().to_string();
        tokio::spawn(async move {
            let Ok(url) = hearth_core::account::normalize_server_url(&server) else { return };
            let Ok(api) = hearth_core::api::ApiClient::new(&url) else { return };
            if let Ok(info) = api.server_info().await {
                let line = server_line(&info);
                ui(move |app| app.main.global::<MainState>().set_server_info(line.into()));
            }
        });
    }

    fn auto_sign_in(self: &Rc<Self>, server: String) {
        let s = self.main.global::<MainState>();
        s.set_signing_in(true);
        tokio::spawn(async move {
            let account = match Account::new(&server) {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    let msg = e.to_string();
                    ui(move |app| app.sign_in_failed(msg));
                    return;
                }
            };
            let r = account.try_auto_sign_in().await;
            match r.status {
                AutoSignInStatus::SignedIn => ui(move |app| app.signed_in(account, None, false)),
                AutoSignInStatus::Skipped => ui(|app| app.main.global::<MainState>().set_signing_in(false)),
                AutoSignInStatus::Expired => ui(|app| {
                    // the device is forgotten, so its password dots go too
                    app.fill_remembered_password();
                    app.sign_in_failed("Sign in again, please.".into())
                }),
                AutoSignInStatus::Failed => {
                    use hearth_core::error::Error;
                    let unreachable = match &r.error {
                        Some(Error::Http(_) | Error::Timeout(_)) => true,
                        Some(e) => e.api().is_some_and(|a| a.status >= 500),
                        None => false,
                    };
                    let msg = r.error.map(|e| friendly(&e)).unwrap_or_else(|| "The server did not answer.".into());
                    ui(move |app| {
                        app.sign_in_failed(msg);
                        if unreachable {
                            app.auto_sign_in_later(server);
                        }
                    })
                }
            }
        });
    }

    /// Hearth started before the network did, or the server is away: looks for it now and then and signs in once it answers,
    /// unless the person has begun to sign in themselves.
    fn auto_sign_in_later(self: &Rc<Self>, server: String) {
        let n = self.auto_tries.get();
        self.auto_tries.set(n + 1);
        let wait = AUTO_RETRY[n.min(AUTO_RETRY.len() - 1)];
        let weak = Rc::downgrade(self);
        let left_alone = |app: &App| {
            let s = app.main.global::<MainState>();
            !s.get_signed_in() && !s.get_signing_in() && s.get_password() == REMEMBERED
        };
        slint::Timer::single_shot(std::time::Duration::from_secs(wait), move || {
            let Some(app) = weak.upgrade().filter(|app| left_alone(app)) else { return };
            drop(app);
            tokio::spawn(async move {
                let there = match hearth_core::api::ApiClient::new(&server) {
                    Ok(api) => api.server_info().await.is_ok(),
                    Err(_) => false,
                };
                ui(move |app| {
                    if !left_alone(app) {
                        return;
                    }
                    if there {
                        app.main.global::<MainState>().set_sign_in_error(SharedString::new());
                        app.auto_sign_in(server);
                    } else {
                        app.auto_sign_in_later(server);
                    }
                })
            });
        });
    }

    fn sign_in(self: &Rc<Self>) {
        let s = self.main.global::<MainState>();
        if s.get_signing_in() {
            return;
        }
        let server = s.get_server().to_string();
        let user = s.get_username().to_string();
        let pass = s.get_password().to_string();
        let code = s.get_two_step_code().to_string();
        let remember = RememberChoice {
            username: s.get_remember_me(),
            password: s.get_remember_password(),
            sign_in_automatically: s.get_sign_in_automatically(),
        };
        if pass == REMEMBERED {
            let saved = hearth_core::store::SignInStore::load(&hearth_core::store::sign_in_file());
            let same_user = saved.username.as_deref().map(|u| u.eq_ignore_ascii_case(user.trim())).unwrap_or(false);
            let same_server = saved.server_url.as_deref().map(|u| u.contains(display_server(&server).as_str())).unwrap_or(false);
            if same_user && same_server && saved.has_remembered_device() {
                self.sign_in_remembered(saved.server_url.clone().unwrap_or(server), remember.sign_in_automatically, remember.password);
                return;
            }
            s.set_password(SharedString::new());
            s.set_sign_in_error("Type your password.".into());
            return;
        }
        let pass: String = pass.chars().filter(|c| *c != '\u{2060}').collect();
        if user.trim().is_empty() || pass.is_empty() {
            s.set_sign_in_error("Type your username and password.".into());
            return;
        }
        s.set_sign_in_error(SharedString::new());
        s.set_signing_in(true);
        tokio::spawn(async move {
            let account = match Account::new(&server) {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    let msg = friendly(&e);
                    ui(move |app| app.sign_in_failed(msg));
                    return;
                }
            };
            let code = if code.trim().is_empty() { None } else { Some(code.trim().to_string()) };
            match account.sign_in(&user, &pass, code.as_deref(), remember).await {
                Ok(_) => ui(move |app| app.signed_in(account, Some(pass), true)),
                Err(e) if e.needs_two_factor() => {
                    // The first time only the code box appears; after a wrong or used code, say so.
                    let msg = if code.is_some() { friendly(&e) } else { String::new() };
                    ui(move |app| {
                        app.sign_in_failed(msg);
                        let s = app.main.global::<MainState>();
                        s.set_two_step_code(SharedString::new());
                        s.set_ask_two_step(true);
                    })
                }
                Err(e) => {
                    let msg = friendly(&e);
                    ui(move |app| app.sign_in_failed(msg))
                }
            }
        });
    }

    fn sign_in_failed(&self, msg: String) {
        let s = self.main.global::<MainState>();
        s.set_signing_in(false);
        s.set_sign_in_error(msg.into());
    }

    /// `password`: what was typed to sign in, or `None` when this computer was remembered.
    /// `chosen`: signed in from the form, so with the status picked there. Otherwise the server's own memory of it stands.
    fn signed_in(self: &Rc<Self>, account: Arc<Account>, password: Option<String>, chosen: bool) {
        let s = self.main.global::<MainState>();
        let status = chosen.then(|| s.get_sign_in_as().to_string());
        *self.news.borrow_mut() = Default::default();
        self.auto_tries.set(0);
        *self.account.borrow_mut() = Some(account.clone());
        s.set_signing_in(false);
        crate::sounds::fetch_nudge(Some(s.get_server().to_string()));
        s.set_password(SharedString::new());
        s.set_two_step_code(SharedString::new());
        s.set_ask_two_step(false);
        s.set_signed_in(true);
        s.set_footer("Connecting".into());
        s.set_footer_status("offline".into());
        self.update_me();
        let gen = self.events_gen.get() + 1;
        self.events_gen.set(gen);
        let session = account.session().clone();
        let mut rx = session.subscribe();
        crate::group::signed_in();
        crate::packs::follow(&session);
        tokio::spawn(crate::crash::send_waiting(session.api().clone(), self.prefs.borrow().crash_reports));
        // a key that arrives late opens what could not be opened before
        if let Some(mut keys) = session.e2ee().map(|e| e.subscribe_changed()) {
            tokio::spawn(async move {
                while !matches!(keys.recv().await, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                    ui(crate::group::keys_changed);
                }
            });
        }
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => ui(move |app| {
                        if app.events_gen.get() == gen {
                            app.on_event(ev)
                        }
                    }),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        ui(move |app| {
                            if app.events_gen.get() == gen {
                                app.reload_everything()
                            }
                        });
                    }
                    Err(_) => break,
                }
            }
        });
        crate::backup::start(self, &account, account.server_url(), password);
        let acc = account.clone();
        tokio::spawn(async move {
            if let Err(e) = acc.session().start().await {
                log::warn!("session start: {e}");
            }
            if let Some(status) = status {
                let st = if status == "offline" { presence::INVISIBLE.to_string() } else { status };
                let msg = acc.me().and_then(|u| u.status_message);
                let _ = acc.session().set_presence(&st, msg.as_deref()).await;
            }
            ui(|app| app.reload_everything());
        });
    }

    /// The tray's Open: bring the contact list back.
    pub fn show_main(&self) {
        crate::front::raise_main(&self.main);
    }

    pub fn tray_status(self: &Rc<Self>, st: &str) {
        if self.main.global::<MainState>().get_signed_in() {
            self.set_status(st);
        } else {
            self.show_main();
        }
    }

    pub fn tray_sign_out(self: &Rc<Self>) {
        if self.main.global::<MainState>().get_signed_in() {
            self.sign_out();
        }
        self.show_main();
    }

    /// The tray's Exit: leave any call and quit.
    pub fn exit(&self) {
        if let Some(c) = self.call.borrow().clone() {
            c.leave_now();
        }
        let _ = slint::quit_event_loop();
    }

    fn sign_out(self: &Rc<Self>) {
        crate::ring::stop_all(self);
        if let Some(c) = self.call.borrow_mut().take() {
            c.leave_now();
        }
        for (_, c) in self.convs.borrow_mut().drain() {
            c.stop_timers();
            let _ = c.win.hide();
        }
        if let Some(o) = self.options.borrow_mut().take() {
            let _ = o.win.hide();
        }
        crate::notify::clear_all();
        crate::shared::close_all();
        crate::group::close_all();
        crate::viewer::close();
        crate::media::signed_out();
        self.events_gen.set(self.events_gen.get() + 1);
        self.backup.stop();
        if let Some(acc) = self.account.borrow_mut().take() {
            tokio::spawn(async move { acc.sign_out().await });
        }
        *self.data.borrow_mut() = ListData::default();
        self.rows_model.set_vec(vec![]);
        self.pictures.clear();
        let s = self.main.global::<MainState>();
        s.set_signed_in(false);
        s.set_sign_in_automatically(false);
        self.fill_remembered_password();
    }

    /// Every 10 s: tell the server when nobody has touched the keyboard or mouse for over 20 minutes, and when
    /// somebody does again. Being in a call counts as being here.
    fn idle_tick(&self) {
        let Some(session) = self.session() else { return };
        if !self.main.global::<MainState>().get_signed_in() {
            return;
        }
        let idle = if self.call.borrow().is_some() {
            false
        } else {
            let mut watch = self.idle_watch.borrow_mut();
            match watch.get_or_insert_with(crate::idle::IdleWatch::new).is_idle() {
                Some(idle) => idle,
                None => return, // this computer can't tell: stay Available
            }
        };
        if self.idle_sent.get() == Some(idle) {
            return;
        }
        self.idle_sent.set(Some(idle));
        tokio::spawn(async move {
            if let Err(e) = session.set_idle(idle).await {
                log::debug!("presence.idle: {e}");
            }
        });
    }

    fn reconnect(&self) {
        if let Some(session) = self.session() {
            tokio::spawn(async move {
                let _ = session.resync().await;
            });
        }
    }

    pub fn reload_everything(self: &Rc<Self>) {
        let Some(session) = self.session() else { return };
        tokio::spawn(async move {
            let api = session.api().clone();
            let (contacts, users, blocks) = tokio::join!(api.contacts(), api.users(), api.blocks());
            let _ = session.refresh_rooms().await;
            ui(move |app| {
                {
                    let mut d = app.data.borrow_mut();
                    if let Ok(users) = users {
                        for u in users {
                            if let Some(id) = u.id.clone() {
                                let keep = d.users.get(&id).and_then(|old| old.status.clone());
                                let mut u = u;
                                if u.status.is_none() {
                                    u.status = keep;
                                }
                                d.users.insert(id, u);
                            }
                        }
                    }
                    for u in session.online() {
                        if let Some(id) = u.id.clone() {
                            d.users.insert(id, u);
                        }
                    }
                    if let Ok(c) = contacts {
                        d.contacts = c.contacts.unwrap_or_default().into_iter().collect();
                        d.incoming = c.incoming.unwrap_or_default();
                        d.outgoing = c.outgoing.unwrap_or_default();
                    }
                    if let Ok(b) = blocks {
                        d.set_blocked(b);
                    }
                }
                app.update_me();
                app.rebuild_list();
                app.update_notice();
                app.show_connection(session.connection_state());
                for c in app.convs.borrow().values() {
                    c.refresh_header(app);
                }
            });
        });
    }

    // ------------------------------------------------------------------ events
    fn on_event(self: &Rc<Self>, ev: SessionEvent) {
        use SessionEvent::*;
        match ev {
            Ready { me, online, calls } => {
                {
                    let mut d = self.data.borrow_mut();
                    for u in online {
                        if let Some(id) = u.id.clone() {
                            d.users.insert(id, u);
                        }
                    }
                    if let Some(me) = me {
                        if let Some(id) = me.id.clone() {
                            d.users.insert(id, me);
                        }
                    }
                }
                for c in calls {
                    self.call_state_changed(c);
                }
                crate::group::connected(self);
                // A new connection starts out "in use" on the server: tell it at once if nobody is.
                self.idle_sent.set(None);
                self.idle_tick();
                self.update_me();
                self.schedule_rebuild();
            }
            MessageAdded(m) => {
                let room = m.room_id.clone().unwrap_or_default();
                if let (Some(set), Some(uid)) = (self.list_typing.borrow_mut().get_mut(&room), m.user_id.as_deref()) {
                    set.remove(uid);
                }
                // the file is here; words sent meanwhile don't mean that
                if m.attachments.as_ref().is_some_and(|a| !a.is_empty()) {
                    if let (Some(set), Some(uid)) = (self.sending.borrow_mut().get_mut(&room), m.user_id.as_deref()) {
                        set.remove(uid);
                    }
                }
                crate::media::message_added(self, &m);
                // my own, and a voice note while I have those off, make no sound and no notification
                let mine = m.user_id.as_deref() == Some(self.me_id().as_str()) || self.me().refuses_all_of(&m);
                if let Some(c) = self.convs.borrow().get(&room).cloned() {
                    self.news.borrow_mut().arrived(&room, m.id.as_deref().unwrap_or(""), m.created_at);
                    if !mine && !m.is_system_text() && self.message_alert(&room, &m, crate::attention::wants_notification(self, &room), false, 0) {
                        crate::sounds::play(crate::sounds::Kind::In);
                    }
                    c.message_added(self, m);
                } else if self.news.borrow_mut().arrived(&room, m.id.as_deref().unwrap_or(""), m.created_at) && !mine && !m.is_system_text() {
                    self.message_alert(&room, &m, true, true, 0);
                }
                self.schedule_rebuild();
            }
            MessageUpdated(m) => {
                let room = m.room_id.clone().unwrap_or_default();
                if m.deleted_at.is_some() && self.news.borrow_mut().deleted(&room, m.id.as_deref().unwrap_or("")) {
                    crate::notify::clear(&room);
                }
                if let Some(c) = self.convs.borrow().get(&room).cloned() {
                    c.message_updated(self, m);
                }
                self.schedule_rebuild(); // the list shows the last message
            }
            MessageRemoved { room_id, message_id } => {
                crate::media::message_removed(self, &room_id, &message_id);
                if self.news.borrow_mut().deleted(&room_id, &message_id) {
                    crate::notify::clear(&room_id);
                }
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.message_removed(self, &message_id);
                }
                self.schedule_rebuild();
            }
            ev @ (RoomChanged(_) | RoomRemoved { .. } | RoomsReloaded(_)) => {
                if let RoomsReloaded(rooms) = &ev {
                    self.missed(rooms);
                }
                crate::group::close_gone(self);
                self.schedule_rebuild();
                for c in self.convs.borrow().values() {
                    c.refresh_header(self);
                }
            }
            RoomEventLine { room_id, text } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.system_line(self, &text);
                }
            }
            ContactsChanged => self.reload_everything(),
            PresenceChanged(u) => {
                let before = self.me();
                if let Some(id) = u.id.clone() {
                    let mut d = self.data.borrow_mut();
                    let entry = d.users.entry(id).or_default();
                    let had_avatar = entry.avatar.clone();
                    *entry = u;
                    if entry.avatar.is_none() {
                        entry.avatar = had_avatar;
                    }
                }
                self.update_me();
                self.schedule_rebuild();
                for c in self.convs.borrow().values() {
                    c.refresh_header(self);
                }
                if self.me().voice_notes_off_since != before.voice_notes_off_since {
                    self.voice_notes_changed();
                }
            }
            TypingChanged { room_id, user_id, typing } => {
                if user_id != self.me_id() {
                    let mut t = self.list_typing.borrow_mut();
                    let set = t.entry(room_id.clone()).or_default();
                    if typing {
                        set.insert(user_id.clone(), std::time::Instant::now());
                        // the "stopped typing" can get lost
                        slint::Timer::single_shot(TYPING_FADES, || {
                            ui(|app| {
                                app.list_typing.borrow_mut().values_mut().for_each(|t| t.retain(|_, at| at.elapsed() < TYPING_FADES));
                                app.schedule_rebuild();
                            })
                        });
                    } else {
                        set.remove(&user_id);
                    }
                }
                self.schedule_rebuild();
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.typing(self, &user_id, typing);
                }
            }
            SendingChanged { room_id, user_id, what } => {
                if user_id == self.me_id() {
                    return;
                }
                {
                    let mut all = self.sending.borrow_mut();
                    let set = all.entry(room_id.clone()).or_default();
                    match what {
                        Some(w) => {
                            set.insert(user_id, (w, std::time::Instant::now()));
                            // the end of it can get lost
                            slint::Timer::single_shot(hearth_core::sending::FADES, || {
                                ui(|app| {
                                    app.sending.borrow_mut().values_mut().for_each(|s| s.retain(|_, (_, at)| at.elapsed() < hearth_core::sending::FADES));
                                    app.schedule_rebuild();
                                    app.convs.borrow().values().for_each(|c| c.update_typing_line(app));
                                })
                            });
                        }
                        None => {
                            set.remove(&user_id);
                        }
                    }
                }
                self.schedule_rebuild();
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.update_typing_line(self);
                }
            }
            // My own, sent from another device, or in an archived chat: noted if the chat is open, but it doesn't open it.
            Nudged { room_id, from_user_id, count } if from_user_id == self.me_id() || self.archived(&room_id) => {
                let c = self.convs.borrow().get(&room_id).cloned();
                if let Some(c) = c {
                    c.nudged(self, &from_user_id, count);
                }
            }
            NudgeSurprise { text } => crate::alarm::show(&text),
            Nudged { room_id, from_user_id, count } => {
                crate::sounds::nudge(Some(self.main.global::<MainState>().get_server().to_string()), count);
                // The first nudge brings the chat forward. The rest of a run leaves the windows alone, or nothing else could be used meanwhile.
                let now = std::time::Instant::now();
                let last = self.nudged_at.borrow_mut().insert(room_id.clone(), now);
                let going = last.is_some_and(|at| now - at < std::time::Duration::from_secs(5));
                let open = self.convs.borrow().get(&room_id).cloned();
                let c = if going && open.is_some() { open } else { self.open_room(&room_id) };
                if let Some(c) = c {
                    c.nudged(self, &from_user_id, count);
                }
            }
            PinHistoryChanged { room_id } => {
                let convs: Vec<_> = self.convs.borrow().iter().filter(|(k, _)| room_id.is_empty() || **k == room_id).map(|(_, c)| c.clone()).collect();
                for c in convs {
                    c.pin_history_changed(self);
                }
            }
            PinsChanged { room_id, pinned } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.pins_changed(self, pinned);
                }
            }
            ReadChanged { room_id, user_id, at } => {
                if user_id == self.me_id() {
                    // read here or on another device; a message that came after that stays announced
                    if self.session().and_then(|s| s.room(&room_id)).is_none_or(|r| r.unread == 0) {
                        crate::attention::read(self, &room_id);
                    }
                    if self.news.borrow_mut().read(&room_id, at) {
                        crate::notify::clear(&room_id);
                    }
                    self.schedule_rebuild();
                }
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.reads_changed(self);
                }
            }
            ConnectionChanged(st) => {
                use hearth_core::realtime::ConnectionState as C;
                self.show_connection(st);
                if matches!(st, C::Open) {
                    self.reload_everything();
                }
            }
            // a dropped connection or a failed catch-up (the server restarting, the network going away) is not a
            // sign-out: the connection line says so and the client reconnects by itself
            Faulted(e) => log::warn!("session: {e}"),
            Demoted(e) => log::warn!("session: the server handed over: {e}"),
            SignedOut => {
                // A computer that signs in by itself does so again; if it was removed from the account, that says so.
                let saved = self.account.borrow().as_ref().map(|a| a.settings());
                self.sign_out();
                if let Some(server) = saved.filter(|s| s.sign_in_automatically && s.has_remembered_device()).and_then(|s| s.server_url) {
                    self.auto_sign_in(server);
                    return;
                }
                // back to the sign-in screen, with the reason shown there only
                let s = self.main.global::<MainState>();
                s.set_notice(SharedString::new());
                s.set_notice_action(SharedString::new());
                s.set_sign_in_error("The server signed this computer out. Sign in again.".into());
                self.show_main();
            }
            HistoryLoaded { room_id, added } => {
                let conv = self.convs.borrow().get(&room_id).cloned();
                if let Some(c) = conv {
                    c.history_loaded(self, added);
                }
                if added > 0 {
                    // one light for everything that was missed, not a notification for each message
                    let me = self.me_id();
                    let missed = self.session().map(|s| s.messages(&room_id)).unwrap_or_default();
                    let alert = missed.iter().rev().take(added).any(|m| {
                        let readable = self.session().and_then(|s| s.readable(&room_id, m.body.as_deref()));
                        m.user_id.as_deref() != Some(me.as_str()) && !m.is_system_text() && self.reaches_me(&room_id, readable.as_deref())
                    });
                    if alert {
                        crate::attention::message(self, &room_id);
                    }
                    crate::media::room_changed(self, &room_id);
                }
                self.schedule_rebuild();
            }
            Resynced(n) => log::info!("caught up after a reconnect: {n} missed messages"),
            CallStateChanged(c) => self.call_state_changed(c),
            IncomingCall { room_id, from_user_id, from_name } => crate::ring::incoming(self, &room_id, &from_user_id, &from_name),
            RingStopped { room_id } => {
                crate::ring::stop(self, &room_id);
            }
            CallAccepted { .. } | CallDeclined { .. } => {}
            CallEnded { room_id } => {
                crate::ring::stop(self, &room_id);
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.call_changed(self);
                }
            }
            StickersChanged => {} // packs.rs follows the stickers themselves
        }
    }

    fn show_connection(&self, st: hearth_core::realtime::ConnectionState) {
        use hearth_core::realtime::ConnectionState as C;
        {
                let s = self.main.global::<MainState>();
                let server = s.get_server();
                let (text, sq) = match st {
                    C::Open => (format!("Connected · {}", server.split("://").last().unwrap_or(&server).trim_end_matches('/')), "online"),
                    C::Connecting => ("Connecting".to_string(), "away"),
                    C::Reconnecting => ("Reconnecting".to_string(), "away"),
                    _ => ("Not connected".to_string(), "busy"),
                };
                s.set_footer(text.into());
                s.set_footer_status(sq.into());
        }
    }

    fn call_state_changed(self: &Rc<Self>, c: hearth_core::models::CallState) {
        let room = c.room_id.clone().unwrap_or_default();
        if let Some(conv) = self.convs.borrow().get(&room).cloned() {
            conv.call_changed(self);
        }
        if c.ringing {
            // someone else joined while it rings here
            let ring = self.rings.borrow().iter().find(|r| r.room_id == room).cloned();
            if let Some(r) = ring {
                r.refresh(self);
            }
        } else {
            crate::ring::stop(self, &room);
        }
        self.schedule_rebuild();
    }

    /// A message that reaches me: the taskbar button, and with `toast` a notification (with its sound, `chime`).
    /// `more`: how many older ones wait with it. False when the chat is quiet.
    fn message_alert(self: &Rc<Self>, room_id: &str, m: &hearth_core::models::Message, toast: bool, chime: bool, more: i32) -> bool {
        let who = m.user.as_ref().map(|u| u.name().to_string()).unwrap_or_default();
        let readable = self.session().and_then(|s| s.readable(room_id, m.body.as_deref()));
        if !self.reaches_me(room_id, readable.as_deref()) {
            return false;
        }
        crate::attention::message(self, room_id);
        if !toast || !self.prefs.borrow().notify {
            return true;
        }
        let body = if !self.prefs.borrow().notify_text {
            "New message".to_string()
        } else {
            readable.unwrap_or_else(|| if m.has_attachments() { "Sent a file".into() } else { String::new() })
        };
        let mut body = hearth_core::format::strip(&body);
        if more > 0 {
            body.push_str(&format!(" (+{more} more)"));
        }
        crate::notify::message(room_id, &who, &body);
        self.news.borrow_mut().shown(room_id, m.id.as_deref().unwrap_or(""), m.created_at);
        if chime {
            crate::sounds::play(crate::sounds::Kind::Notify);
        }
        true
    }

    /// The chats' list after a reconnect: one notification for each closed chat that got messages in the meantime. (An open chat
    /// lights up when its history is caught up.)
    fn missed(self: &Rc<Self>, rooms: &[hearth_core::models::Room]) {
        let missed = self.news.borrow_mut().listed(rooms, &self.me_id());
        let mut chime = true;
        for r in missed.iter().rev() {
            let Some(m) = r.last_message.as_deref() else { continue };
            if self.convs.borrow().contains_key(r.id_str()) {
                continue;
            }
            if self.message_alert(r.id_str(), m, true, chime, r.unread - 1) {
                chime = false;
            }
        }
    }

    fn archived(&self, room_id: &str) -> bool {
        self.session().and_then(|s| s.room(room_id)).is_some_and(|r| r.archived)
    }

    /// Whether a message in this chat should raise a notice or a sound (Hearth Live Messenger for Android's Room.reachesMe): never while muted, archived or set to
    /// "none"; set to "mentions", only when the text names me (an encrypted body that can't be read counts as naming me).
    pub fn reaches_me(&self, room_id: &str, body: Option<&str>) -> bool {
        let Some(room) = self.session().and_then(|s| s.room(room_id)) else { return true };
        if room.archived || room.is_muted(chrono::Utc::now().timestamp_millis()) {
            return false;
        }
        match room.effective_notify_level() {
            "none" => false,
            "mentions" => {
                let me = self.account.borrow().as_ref().and_then(|a| a.me()).unwrap_or_default();
                match body {
                    Some(b) => crate::mentions::mentions_me(b, me.username.as_deref().unwrap_or(""), me.display_name.as_deref().unwrap_or("")),
                    None => room.encrypted,
                }
            }
            _ => true,
        }
    }

    // ------------------------------------------------------------------ me
    fn my_message(&self) -> String {
        self.account.borrow().as_ref().and_then(|a| a.me()).and_then(|u| u.status_message).unwrap_or_default()
    }

    pub fn update_me(self: &Rc<Self>) {
        let Some(me) = self.account.borrow().as_ref().and_then(|a| a.me()) else { return };
        let id = me.id.clone().unwrap_or_default();
        let live = self.data.borrow().users.get(&id).cloned();
        let status = live.as_ref().and_then(|u| u.status.clone()).or(me.status.clone()).unwrap_or_else(|| "online".into());
        let message = live.as_ref().and_then(|u| u.status_message.clone()).or(me.status_message.clone()).unwrap_or_default();
        let ui_status = if status == presence::INVISIBLE || status == presence::OFFLINE { "offline" } else { status.as_str() }.to_string();
        let s = self.main.global::<MainState>();
        let name = me.name().to_string();
        let pic = self.avatar(me.avatar.as_deref());
        s.set_me(Me {
            name: name.clone().into(),
            status: ui_status.clone().into(),
            status_text: s.invoke_status_label(ui_status.into()),
            message: message.into(),
            letter: letter(&name).into(),
            fill: name_colour(&name, me.avatar_color.as_deref()),
            picture: pic.clone().map(|p| p.0).unwrap_or_default(),
            has_picture: pic.is_some(),
        });
    }

    fn set_status(self: &Rc<Self>, st: &str) {
        let Some(session) = self.session() else { return };
        let wire = if st == "offline" { presence::INVISIBLE } else { st }.to_string();
        self.main.global::<MainState>().set_sign_in_as(st.into());
        {
            let mut p = self.prefs.borrow_mut();
            p.status = st.to_string();
            p.save();
        }
        let msg = self.my_message();
        let me = self.me_id();
        if let Some(u) = self.data.borrow_mut().users.get_mut(&me) {
            u.status = Some(wire.clone());
        }
        self.update_me();
        tokio::spawn(async move {
            let _ = session.set_presence(&wire, Some(&msg)).await;
        });
    }

    /// The picture behind an avatar path, loading it the first time.
    pub fn avatar(&self, path: Option<&str>) -> Option<(slint::Image, f32)> {
        let path = path?.to_string();
        if path.is_empty() {
            return None;
        }
        let session = self.session()?;
        self.pictures.get(&format!("avatar:{path}"), 256, move || async move {
            session.api().get_bytes(&path, None).await.ok()
        })
    }

    /// A picture arrived. Pictures come in bursts (a sticker drawer loads dozens), so the windows are refreshed once
    /// for the burst, not once per picture.
    pub fn pictures_changed(self: &Rc<Self>) {
        if self.pictures_pending.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        slint::Timer::single_shot(std::time::Duration::from_millis(60), move || {
            if let Some(app) = w.upgrade() {
                app.pictures_pending.set(false);
                app.refresh_pictures();
            }
        });
    }

    /// A sticker or GIF for the drawer arrived: only open drawers are drawn anew.
    pub fn drawer_pictures_changed(self: &Rc<Self>) {
        if self.drawer_pending.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        slint::Timer::single_shot(std::time::Duration::from_millis(40), move || {
            if let Some(app) = w.upgrade() {
                app.drawer_pending.set(false);
                let open: Vec<_> = app.convs.borrow().values().filter(|c| matches!(c.win.get_drawer(), 2 | 3)).cloned().collect();
                for c in open {
                    crate::emoji::pictures_arrived(&app, &c);
                }
            }
        });
    }

    fn refresh_pictures(self: &Rc<Self>) {
        self.update_me();
        self.schedule_rebuild();
        for c in self.convs.borrow().values() {
            c.pictures_changed(self);
        }
        if let Some(c) = self.call.borrow().as_ref() {
            c.refresh_tiles(self);
        }
        for r in self.rings.borrow().iter() {
            r.refresh(self);
        }
    }

    // ------------------------------------------------------------------ the list
    pub fn schedule_rebuild(self: &Rc<Self>) {
        if self.rebuild_pending.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        slint::Timer::single_shot(std::time::Duration::from_millis(30), move || {
            if let Some(app) = w.upgrade() {
                app.rebuild_pending.set(false);
                app.rebuild_list();
                crate::group::refresh(&app);
            }
        });
    }

    pub fn user(&self, id: &str) -> Option<HearthUser> {
        self.data.borrow().users.get(id).cloned()
    }

    pub fn user_name(&self, id: &str) -> String {
        self.user(id).map(|u| u.name().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Someone".into())
    }

    fn status_of(u: &HearthUser) -> &'static str {
        match u.status.as_deref() {
            Some(presence::ONLINE) => "online",
            Some(presence::BUSY) => "busy",
            Some(presence::AWAY) => "away",
            _ => "offline",
        }
    }

    pub fn direct_room_with(&self, user_id: &str) -> Option<Room> {
        let me = self.me_id();
        self.session()?.rooms().into_iter().find(|r| {
            r.is_direct() && r.other_member(&me).and_then(|m| m.id.as_deref()) == Some(user_id)
        })
    }

    pub fn rebuild_list(self: &Rc<Self>) {
        if self.main.global::<MainState>().get_tab() == 0 {
            self.rebuild_chats();
            return;
        }
        let Some(session) = self.session() else { return };
        let me = self.me_id();
        let search = self.search.borrow().trim().to_lowercase();
        let matches = |name: &str| search.is_empty() || name.to_lowercase().contains(&search);
        let collapsed: HashSet<String> = self.prefs.borrow().collapsed.iter().cloned().collect();
        let d = self.data.borrow();
        let rooms = session.visible_rooms();
        let mut rows: Vec<ListRow> = vec![];
        let mut refs: Vec<RowRef> = vec![];
        let selected = d.selected.clone();

        let mut header = |rows: &mut Vec<ListRow>, refs: &mut Vec<RowRef>, name: &str, count: String| {
            let open = !collapsed.contains(name);
            rows.push(ListRow {
                kind: "header".into(),
                id: name.into(),
                name: name.into(),
                count: count.into(),
                expanded: open,
                ..Default::default()
            });
            refs.push(RowRef::Header(name.into()));
            open
        };

        // Contacts by presence
        let mut people: Vec<&HearthUser> = d
            .contacts
            .iter()
            .filter(|id| **id != me)
            .filter_map(|id| d.users.get(id))
            .filter(|u| matches(u.name()) || u.username.as_deref().map(matches).unwrap_or(false))
            .collect();
        people.sort_by_key(|u| u.name().to_lowercase());
        for (title, st) in [("Available", "online"), ("Busy", "busy"), ("Away", "away"), ("Offline", "offline")] {
            let list: Vec<&&HearthUser> = people.iter().filter(|u| Self::status_of(u) == st).collect();
            if list.is_empty() {
                continue;
            }
            if !header(&mut rows, &mut refs, title, format!("({})", list.len())) {
                continue;
            }
            for u in list {
                let id = u.id.clone().unwrap_or_default();
                let room = rooms.iter().find(|r| r.is_direct() && r.other_member(&me).and_then(|m| m.id.as_deref()) == Some(id.as_str()));
                rows.push(ListRow {
                    kind: "contact".into(),
                    id: id.clone().into(),
                    name: u.name().into(),
                    message: u.status_message.clone().unwrap_or_default().into(),
                    status: st.into(),
                    unread: room.map(|r| r.unread).unwrap_or(0),
                    selected: selected.as_deref() == Some(id.as_str()),
                    blocked: d.blocked.contains(&id),
                    ..Default::default()
                });
                refs.push(RowRef::Contact(id));
            }
        }

        // Requests
        let incoming: Vec<&HearthUser> = d.incoming.iter().filter(|u| matches(u.name())).collect();
        if !incoming.is_empty() || !d.outgoing.is_empty() {
            let mut count = vec![];
            if !d.incoming.is_empty() {
                count.push(format!("{} in", d.incoming.len()));
            }
            if !d.outgoing.is_empty() {
                count.push(format!("{} out", d.outgoing.len()));
            }
            if header(&mut rows, &mut refs, "Requests", format!("({})", count.join(", "))) {
                for u in incoming {
                    let id = u.id.clone().unwrap_or_default();
                    rows.push(ListRow {
                        kind: "request".into(),
                        id: id.clone().into(),
                        name: u.name().into(),
                        status: "offline".into(),
                        ..Default::default()
                    });
                    refs.push(RowRef::Request(id));
                }
                for u in d.outgoing.iter().filter(|u| matches(u.name())) {
                    rows.push(ListRow {
                        kind: "sent".into(),
                        id: u.id.clone().unwrap_or_default().into(),
                        name: u.name().into(),
                        message: "Request sent".into(),
                        status: "offline".into(),
                        ..Default::default()
                    });
                    refs.push(RowRef::Request(u.id.clone().unwrap_or_default()));
                }
            }
        }
        // Blocked people, each with Unblock (Android's Contacts)
        let blocked: Vec<&(String, String)> = d.blocked_people.iter().filter(|p| matches(&p.1)).collect();
        if !blocked.is_empty() && header(&mut rows, &mut refs, "Blocked", format!("({})", blocked.len())) {
            for (id, name) in blocked {
                rows.push(ListRow { kind: "blocked".into(), id: id.into(), name: name.into(), status: "offline".into(), ..Default::default() });
                refs.push(RowRef::Blocked(id.clone()));
            }
        }
        if rows.is_empty() && !search.is_empty() {
            rows.push(ListRow { kind: "empty".into(), name: "Nobody by that name".into(), ..Default::default() });
            refs.push(RowRef::Empty);
        }
        drop(d);
        self.show_rows(rows, refs);
    }

    fn show_rows(&self, rows: Vec<ListRow>, refs: Vec<RowRef>) {
        // update in place where possible, so the list does not jump
        let same_len = self.rows_model.row_count() == rows.len();
        if same_len {
            for (i, r) in rows.into_iter().enumerate() {
                if self.rows_model.row_data(i).as_ref() != Some(&r) {
                    self.rows_model.set_row_data(i, r);
                }
            }
        } else {
            self.rows_model.set_vec(rows);
        }
        *self.rows.borrow_mut() = refs;
    }

    /// The Chats tab, as on Android: every chat newest first, its last message, time, unread count, muted bell.
    fn rebuild_chats(self: &Rc<Self>) {
        let Some(session) = self.session() else { return };
        let me = self.me_id();
        let search = self.search.borrow().trim().to_lowercase();
        let show_archived = self.main.global::<MainState>().get_show_archived();
        let now = chrono::Utc::now().timestamp_millis();
        let calls = session.active_calls();
        let mut all = session.rooms();
        all.sort_by_key(|r| std::cmp::Reverse(r.last_message.as_ref().map(|m| m.created_at).unwrap_or(r.created_at)));
        let matching: Vec<Room> = all.into_iter().filter(|r| search.is_empty() || r.title(&me).to_lowercase().contains(&search)).collect();
        let archived_count = matching.iter().filter(|r| r.archived).count();
        let typing = self.list_typing.borrow();
        let mut rows = vec![];
        let mut refs = vec![];
        for r in matching.iter().filter(|r| r.archived == show_archived) {
            let id = r.id.clone().unwrap_or_default();
            let group = !r.is_direct();
            let typers: Vec<String> = typing.get(&id).map(|t| t.keys().filter(|u| **u != me).cloned().collect()).unwrap_or_default();
            let live = calls.iter().any(|c| c.room_id.as_deref() == Some(id.as_str()) && c.participants.as_ref().map(|p| !p.is_empty()).unwrap_or(false));
            let (preview, kind) = self.preview_of(&session, r, &me, &typers, live);
            let (preview, kind) = match self.sending_in(&id).first() {
                Some((who, what)) => (sending_preview(&self.user_name(who), what, group), "typing"),
                None => (preview, kind),
            };
            let (name, status, letter_of, fill, pic) = if group {
                let t = r.title(&me);
                let online = r.members.clone().unwrap_or_default().iter().any(|m| {
                    let mid = m.id.clone().unwrap_or_default();
                    mid != me && self.user(&mid).map(|u| Self::status_of(&u) != "offline").unwrap_or(false)
                });
                (t.clone(), if online { "online" } else { "offline" }, letter(&t), name_colour(&t, None), self.avatar(r.avatar.as_deref()))
            } else {
                let other = r.other_member(&me).cloned().unwrap_or_default();
                let live_u = other.id.as_deref().and_then(|i| self.user(i)).unwrap_or(other);
                let n = live_u.name().to_string();
                (n.clone(), Self::status_of(&live_u), letter(&n), name_colour(&n, live_u.avatar_color.as_deref()), self.avatar(live_u.avatar.as_deref()))
            };
            let muted = r.is_muted(now) || r.effective_notify_level() == "none";
            rows.push(ListRow {
                kind: "chat".into(),
                id: id.clone().into(),
                name: name.into(),
                status: status.into(),
                unread: r.unread,
                preview: preview.into(),
                preview_kind: kind.into(),
                time: r.last_message.as_ref().map(|m| list_time(m.created_at)).unwrap_or_default().into(),
                muted,
                is_group: group,
                archived: r.archived,
                letter: letter_of.into(),
                fill,
                has_picture: pic.is_some(),
                picture: pic.map(|p| p.0).unwrap_or_default(),
                ..Default::default()
            });
            refs.push(RowRef::Chat(id));
        }
        drop(typing);
        if show_archived {
            rows.insert(0, ListRow { kind: "archived".into(), name: "‹ Chats".into(), ..Default::default() });
            refs.insert(0, RowRef::Archived);
        } else if archived_count > 0 {
            rows.push(ListRow { kind: "archived".into(), name: format!("Archived ({archived_count}) ›").into(), ..Default::default() });
            refs.push(RowRef::Archived);
        }
        if rows.is_empty() && !search.is_empty() {
            rows.push(ListRow { kind: "empty".into(), name: "No chats by that name".into(), ..Default::default() });
            refs.push(RowRef::Empty);
        }
        self.show_rows(rows, refs);
    }

    /// Who is sending or recording something in a chat, and what.
    pub fn sending_in(&self, room: &str) -> Vec<(String, String)> {
        self.sending.borrow().get(room).map(|s| s.iter().map(|(u, (what, _))| (u.clone(), what.clone())).collect()).unwrap_or_default()
    }

    /// The grey line under a chat's name, worded as Hearth Live Messenger for Android words it.
    fn preview_of(&self, session: &hearth_core::session::Session, r: &Room, me: &str, typers: &[String], live: bool) -> (String, &'static str) {
        if !typers.is_empty() {
            let first = self.user_name(&typers[0]);
            let first = first.split(' ').next().unwrap_or("Someone").to_string();
            return (if r.is_direct() { "typing…".into() } else { format!("{first} is typing…") }, "typing");
        }
        if live {
            return ("In a call".into(), "call");
        }
        let Some(last) = r.last_message.as_deref() else { return ("No messages yet".into(), "text") };
        let uid = last.user_id.clone().unwrap_or_default();
        let who = if uid == me {
            "You: ".to_string()
        } else if !r.is_direct() {
            let n = self.user(&uid).map(|u| u.name().to_string()).or_else(|| last.user.as_ref().map(|u| u.name().to_string())).unwrap_or_default();
            let first = n.split(' ').next().unwrap_or("").to_string();
            if first.is_empty() { String::new() } else { format!("{first}: ") }
        } else {
            String::new()
        };
        if last.deleted_at.is_some() {
            return (format!("{who}Message deleted"), "text");
        }
        let text = hearth_core::format::one_line(&session.readable(r.id_str(), last.body.as_deref()).unwrap_or_default());
        if let Some(a) = last.attachments.as_ref().and_then(|a| a.first()) {
            let mime = a.real_mime().unwrap_or_default();
            let kind = if a.filename.as_deref().map(|f| f.starts_with("sticker")).unwrap_or(false) {
                "Sticker".to_string()
            } else if mime.starts_with("image/") {
                "Photo".into()
            } else if mime.starts_with("video/") {
                "Video".into()
            } else if a.is_voice() {
                "Voice message".into()
            } else {
                a.filename.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| "File".into())
            };
            let words = if text.starts_with('[') && text.ends_with(']') { String::new() } else { text };
            return (format!("{who}{}", format!("{kind}  {words}").trim()), "text");
        }
        if last.locked {
            return ("Encrypted message".into(), "locked");
        }
        (format!("{who}{text}"), "text")
    }

    fn update_notice(&self) {
        let n = self.data.borrow().incoming.len();
        let s = self.main.global::<MainState>();
        if n > 0 {
            s.set_notice(if n == 1 { "1 contact request is waiting.".into() } else { format!("{n} contact requests are waiting.").into() });
            s.set_notice_action("Review".into());
        } else if s.get_notice_action() == "Review" {
            s.set_notice(SharedString::new());
            s.set_notice_action(SharedString::new());
        }
    }

    fn notice_act(self: &Rc<Self>) {
        let s = self.main.global::<MainState>();
        if s.get_notice_action() == "Review" {
            let mut p = self.prefs.borrow_mut();
            p.collapsed.retain(|c| c != "Requests");
            drop(p);
            self.rebuild_list();
        }
        s.set_notice(SharedString::new());
    }

    fn row_ref(&self, i: usize) -> RowRef {
        self.rows.borrow().get(i).cloned().unwrap_or(RowRef::Empty)
    }

    fn row_clicked(self: &Rc<Self>, i: usize) {
        let id = match self.row_ref(i) {
            RowRef::Contact(id) | RowRef::Group(id) | RowRef::Request(id) | RowRef::Chat(id) => id,
            _ => return,
        };
        self.data.borrow_mut().selected = Some(id);
        self.rebuild_list();
    }

    fn header_toggled(self: &Rc<Self>, i: usize) {
        if let RowRef::Header(name) = self.row_ref(i) {
            let mut p = self.prefs.borrow_mut();
            if let Some(pos) = p.collapsed.iter().position(|c| *c == name) {
                p.collapsed.remove(pos);
            } else {
                p.collapsed.push(name);
            }
            p.save();
            drop(p);
            self.rebuild_list();
        }
    }

    fn row_opened(self: &Rc<Self>, i: usize) {
        match self.row_ref(i) {
            RowRef::Contact(id) => self.open_direct(&id, false),
            RowRef::Group(id) | RowRef::Chat(id) => {
                self.open_room(&id);
            }
            _ => {}
        }
    }

    pub fn open_direct(self: &Rc<Self>, user_id: &str, then_call: bool) {
        if let Some(r) = self.direct_room_with(user_id) {
            let id = r.id.clone().unwrap_or_default();
            if let Some(c) = self.open_room(&id) {
                if then_call {
                    c.start_call(self);
                }
            }
            return;
        }
        let Some(session) = self.session() else { return };
        let user_id = user_id.to_string();
        tokio::spawn(async move {
            match session.api().open_direct_message(&user_id).await {
                Ok(room) => {
                    let id = room.id.clone().unwrap_or_default();
                    let _ = session.refresh_rooms().await;
                    ui(move |app| {
                        if let Some(c) = app.open_room(&id) {
                            if then_call {
                                c.start_call(app);
                            }
                        }
                    });
                }
                Err(e) => {
                    let msg = friendly(&e);
                    ui(move |app| app.alert("Could not open the chat", &msg));
                }
            }
        });
    }

    /// Opens (or brings forward) the conversation window for a room.
    pub fn open_room(self: &Rc<Self>, room_id: &str) -> Option<Rc<Conv>> {
        crate::notify::clear(room_id);
        if let Some(c) = self.convs.borrow().get(room_id).cloned() {
            crate::front::raise(&c.win);
            return Some(c);
        }
        let c = Conv::open(self, room_id).ok()?;
        self.convs.borrow_mut().insert(room_id.to_string(), c.clone());
        self.apply_look();
        Some(c)
    }

    pub fn conv_closed(&self, room_id: &str) {
        if let Some(c) = self.convs.borrow_mut().remove(room_id) {
            if let Some(s) = self.session() {
                s.close_room(room_id);
            }
            c.stop_timers();
            drop(c);
        }
    }

    fn row_menu(self: &Rc<Self>, i: usize, action: &str) {
        let r = self.row_ref(i);
        let Some(session) = self.session() else { return };
        match (r, action) {
            (RowRef::Request(id), "accept") => {
                tokio::spawn(async move {
                    let _ = session.api().accept_contact(&id).await;
                    ui(|app| app.reload_everything());
                });
            }
            // taking back a request I sent is the same call as ignoring one
            (RowRef::Request(id), "ignore" | "cancel") => {
                tokio::spawn(async move {
                    let _ = session.api().remove_contact(&id).await;
                    ui(|app| app.reload_everything());
                });
            }
            (RowRef::Blocked(id), "unblock") => {
                tokio::spawn(async move {
                    let _ = session.api().unblock(&id).await;
                    ui(|app| app.reload_everything());
                });
            }
            (RowRef::Contact(id), "call") => self.open_direct(&id, true),
            (RowRef::Group(id), "call") => {
                if let Some(c) = self.open_room(&id) {
                    c.start_call(self);
                }
            }
            (RowRef::Contact(id), "profile") => self.show_profile(&id),
            (RowRef::Group(id), "profile") => {
                self.open_room(&id);
            }
            (RowRef::Contact(id), "block") => {
                let blocked = self.data.borrow().blocked.contains(&id);
                if blocked {
                    tokio::spawn(async move {
                        let _ = session.api().unblock(&id).await;
                        ui(|app| app.reload_everything());
                    });
                } else {
                    let name = self.user_name(&id);
                    self.confirm(&format!("block:{id}"), &format!("Block {name}?"), "", "Block");
                }
            }
            (RowRef::Contact(id), "remove") => {
                let name = self.user_name(&id);
                self.confirm(&format!("remove:{id}"), &format!("Remove {name}?"), "", "Remove");
            }
            (RowRef::Group(id), "leave") => {
                let name = session.room(&id).map(|r| r.title(&self.me_id())).unwrap_or_default();
                self.confirm(&format!("leave:{id}"), &format!("Leave {name}?"), "", "Leave");
            }
            (RowRef::Group(id), "rename") => {
                let name = session.room(&id).map(|r| r.title(&self.me_id())).unwrap_or_default();
                self.prompt(&format!("rename:{id}"), "Rename group", "", "Group name", &name, "Save");
            }
            (RowRef::Chat(id), "mute") => {
                let room = session.room(&id).unwrap_or_default();
                let (muted, silent) = (room.is_muted(chrono::Utc::now().timestamp_millis()), room.effective_notify_level() == "none");
                tokio::spawn(async move {
                    let api = session.api().clone();
                    // the bell (and "Unmute") also stands for a chat set to "Nothing at all"
                    let r = if silent {
                        match api.set_room_notify_level(&id, "all").await {
                            Ok(_) if muted => api.set_room_muted(&id, None).await,
                            r => r,
                        }
                    } else {
                        api.set_room_muted(&id, if muted { None } else { Some(hearth_core::models::MUTED_FOREVER) }).await
                    };
                    crate::convo::room_changed(session, id, r.err()).await;
                });
            }
            (RowRef::Chat(id), "archive") => {
                let archived = session.room(&id).map(|r| r.archived).unwrap_or(false);
                tokio::spawn(async move {
                    let _ = session.api().archive_room(&id, !archived).await;
                    let _ = session.refresh_rooms().await;
                    ui(|app| app.schedule_rebuild());
                });
            }
            (RowRef::Chat(id), "profile") => {
                let direct = session.room(&id).filter(|r| r.is_direct()).and_then(|r| r.other_member(&self.me_id()).and_then(|m| m.id.clone()));
                match direct {
                    Some(uid) => self.show_profile(&uid),
                    None => {
                        self.open_room(&id);
                    }
                }
            }
            (RowRef::Chat(id), "leave") => {
                self.confirm(&format!("leave:{id}"), "Leave group?", "", "Leave");
            }
            (RowRef::Chat(id), "delete") => {
                self.confirm(&format!("deletechat:{id}"), "Delete chat?", "", "Delete");
            }
            _ => {}
        }
    }

    pub fn show_profile(&self, id: &str) {
        let Some(u) = self.user(id) else { return };
        let mut body = format!("@{}", u.username.clone().unwrap_or_default());
        if let Some(m) = u.status_message.as_deref().filter(|m| !m.is_empty()) {
            body.push_str("\n");
            body.push_str(m);
        }
        self.alert(u.name(), &body);
    }

    // ------------------------------------------------------------------ dialogs
    pub fn prompt(&self, key: &str, title: &str, body: &str, hint: &str, text: &str, confirm: &str) {
        let s = self.main.global::<MainState>();
        s.set_dialog_key(key.into());
        s.set_dialog_title(title.into());
        s.set_dialog_body(body.into());
        s.set_dialog_hint(hint.into());
        s.set_dialog_text(text.into());
        s.set_dialog_secret(false);
        s.set_dialog_hint2(SharedString::new());
        s.set_dialog_text2(SharedString::new());
        s.set_dialog_confirm(confirm.into());
        s.set_dialog_danger(false);
        s.set_dialog_busy(false);
        s.set_dialog_error(SharedString::new());
        s.set_dialog_checks(ModelRc::default());
        s.set_dialog_cancel("Cancel".into());
        s.set_dialog_progress(-2.0);
        s.set_dialog_open(true);
        let _ = self.main.show();
        crate::front::redraw_after_show(self.main.window());
    }

    pub fn confirm(&self, key: &str, title: &str, body: &str, confirm: &str) {
        self.prompt(key, title, body, "", "", confirm);
        self.main.global::<MainState>().set_dialog_danger(true);
    }

    pub fn alert(&self, title: &str, body: &str) {
        self.prompt("", title, body, "", "", "");
    }

    fn new_group(&self) {
        let d = self.data.borrow();
        let me = self.me_id();
        let mut people: Vec<(String, String)> = d
            .contacts
            .iter()
            .filter(|id| **id != me)
            .map(|id| (id.clone(), d.users.get(id).map(|u| u.name().to_string()).unwrap_or_else(|| id.clone())))
            .collect();
        people.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        drop(d);
        self.prompt("group", "New group", "", "Group name", "", "Create");
        *self.new_group_ids.borrow_mut() = people.iter().map(|p| p.0.clone()).collect();
        let checks: Vec<CheckRow> = people.into_iter().map(|(id, name)| CheckRow { id: id.into(), label: name.into(), checked: false }).collect();
        self.main.global::<MainState>().set_dialog_checks(ModelRc::new(VecModel::from(checks)));
    }

    /// New chat (the + button): pick people. One person opens your chat with them; more make a group.
    fn new_chat(&self) {
        self.new_group();
        let s = self.main.global::<MainState>();
        s.set_dialog_key("chat".into());
        s.set_dialog_title("New chat".into());
        s.set_dialog_hint("Group name (for more than one person)".into());
        s.set_dialog_confirm("Start".into());
    }

    fn dialog_done(self: &Rc<Self>, key: &str) {
        let s = self.main.global::<MainState>();
        let text = s.get_dialog_text().trim().to_string();
        if key == crate::updater::KEY {
            crate::updater::install(self);
            return;
        }
        if key == crate::backup::KEY {
            crate::backup::answered(self, true);
            return;
        }
        let Some(session) = self.session() else {
            s.set_dialog_open(false);
            return;
        };
        let (kind, arg) = key.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((key.to_string(), String::new()));
        let busy = |s: &MainState| {
            s.set_dialog_busy(true);
            s.set_dialog_error(SharedString::new());
        };
        let finish = |r: Result<(), String>| {
            ui(move |app| {
                let s = app.main.global::<MainState>();
                s.set_dialog_busy(false);
                match r {
                    Ok(()) => {
                        s.set_dialog_open(false);
                        app.reload_everything();
                    }
                    Err(e) => s.set_dialog_error(e.into()),
                }
            })
        };
        if kind == "chat" {
            let checks = s.get_dialog_checks();
            let picked: Vec<(String, String)> = (0..checks.row_count())
                .filter_map(|i| checks.row_data(i))
                .filter(|c| c.checked)
                .map(|c| (c.id.to_string(), c.label.to_string()))
                .collect();
            match picked.len() {
                0 => s.set_dialog_error("Pick someone to chat with.".into()),
                1 => {
                    s.set_dialog_open(false);
                    self.open_direct(&picked[0].0, false);
                }
                _ => {
                    if text.is_empty() {
                        let names: Vec<String> = picked.iter().map(|p| p.1.split(' ').next().unwrap_or("").to_string()).collect();
                        s.set_dialog_text(names.join(", ").into());
                    }
                    self.dialog_done("group");
                }
            }
            return;
        }
        match kind.as_str() {
            "message" => {
                busy(&s);
                let st = self.data.borrow().users.get(&self.me_id()).and_then(|u| u.status.clone()).unwrap_or_else(|| "online".into());
                let st = if st == presence::OFFLINE { presence::INVISIBLE.to_string() } else { st };
                tokio::spawn(async move {
                    let r = session.set_presence(&st, Some(&text)).await.map_err(|e| friendly(&e));
                    if r.is_ok() {
                        let _ = session.api().update_profile(&hearth_core::api::ProfileUpdate { status_message: Some(text.clone()), ..Default::default() }).await;
                    }
                    finish(r);
                    ui(|app| app.refresh_me_from_server());
                });
            }
            "name" => {
                if text.is_empty() {
                    return;
                }
                busy(&s);
                tokio::spawn(async move {
                    let r = session
                        .api()
                        .update_profile(&hearth_core::api::ProfileUpdate { display_name: Some(text), ..Default::default() })
                        .await
                        .map(|_| ())
                        .map_err(|e| friendly(&e));
                    finish(r);
                    ui(|app| app.refresh_me_from_server());
                });
            }
            "add" => {
                if text.is_empty() {
                    return;
                }
                busy(&s);
                tokio::spawn(async move {
                    let looks_like_code = text.contains('-') && text.len() >= 8;
                    let r = if looks_like_code {
                        session.api().add_contact(None, Some(&text)).await
                    } else {
                        session.api().add_contact(Some(text.trim_start_matches('@')), None).await
                    };
                    finish(r.map_err(|e| friendly(&e)));
                });
            }
            "group" => {
                if text.is_empty() {
                    s.set_dialog_error("Give the group a name.".into());
                    return;
                }
                let checks = s.get_dialog_checks();
                let ids: Vec<String> = (0..checks.row_count())
                    .filter_map(|i| checks.row_data(i))
                    .filter(|c| c.checked)
                    .map(|c| c.id.to_string())
                    .collect();
                busy(&s);
                tokio::spawn(async move {
                    let r = session.api().create_room(&text, None, Some(&ids), None).await;
                    match r {
                        Ok(room) => {
                            let id = room.id.clone().unwrap_or_default();
                            let _ = session.refresh_rooms().await;
                            finish(Ok(()));
                            ui(move |app| {
                                app.open_room(&id);
                            });
                        }
                        Err(e) => finish(Err(friendly(&e))),
                    }
                });
            }
            "rename" => {
                if text.is_empty() {
                    return;
                }
                busy(&s);
                tokio::spawn(async move {
                    let r = session.api().rename_room(&arg, &text).await.map(|_| ()).map_err(|e| friendly(&e));
                    let _ = session.refresh_rooms().await;
                    finish(r);
                });
            }
            "block" => {
                busy(&s);
                tokio::spawn(async move { finish(session.api().block(&arg).await.map_err(|e| friendly(&e))) });
            }
            "remove" => {
                busy(&s);
                tokio::spawn(async move { finish(session.api().remove_contact(&arg).await.map_err(|e| friendly(&e))) });
            }
            "deletechat" => {
                busy(&s);
                let room = arg.clone();
                tokio::spawn(async move {
                    let r = session.api().delete_room_for_me(&arg).await.map_err(|e| friendly(&e));
                    let _ = session.refresh_rooms().await;
                    finish(r);
                    ui(move |app| {
                        if let Some(c) = app.convs.borrow_mut().remove(&room) {
                            let _ = c.win.hide();
                        }
                        app.schedule_rebuild();
                    });
                });
            }
            "leave" => {
                busy(&s);
                let room = arg.clone();
                tokio::spawn(async move {
                    let r = session.api().leave_room(&arg).await.map_err(|e| friendly(&e));
                    let _ = session.refresh_rooms().await;
                    finish(r);
                    ui(move |app| {
                        if let Some(c) = app.convs.borrow_mut().remove(&room) {
                            let _ = c.win.hide();
                        }
                    });
                });
            }
            "delete" => {
                // delete:<room>:<message>
                let (room, msg) = arg.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                busy(&s);
                tokio::spawn(async move {
                    let r = session.api().delete_message(&msg).await.map_err(|e| friendly(&e));
                    let _ = room;
                    finish(r);
                });
            }
            _ => s.set_dialog_open(false),
        }
    }

    fn refresh_me_from_server(&self) {
        let Some(acc) = self.account.borrow().clone() else { return };
        tokio::spawn(async move {
            if let Ok(me) = acc.api().get_me().await {
                ui(move |app| {
                    if let Some(id) = me.id.clone() {
                        let mut d = app.data.borrow_mut();
                        let status = d.users.get(&id).and_then(|u| u.status.clone());
                        let mut me = me;
                        if me.status.is_none() {
                            me.status = status;
                        }
                        d.users.insert(id, me);
                    }
                    app.update_me();
                });
            }
        });
    }

    pub fn open_web(&self, what: &str) {
        let server = self.main.global::<MainState>().get_server().to_string();
        let base = hearth_core::account::normalize_server_url(&server).unwrap_or(server);
        let path = match what {
            "register" => "/register",
            "forgot" => "/forgot",
            "privacy" => "/privacy",
            "status" => "/status",
            other => other,
        };
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{}", base.trim_end_matches('/'), path) };
        crate::files::open(url);
    }
}

pub fn display_server(url: &str) -> String {
    url.trim_start_matches("https://").trim_end_matches('/').to_string()
}

/// One plain sentence for the person.
pub fn friendly(e: &hearth_core::error::Error) -> String {
    let s = e.to_string();
    let lower = s.to_lowercase();
    if lower.contains("401") || lower.contains("incorrect") || lower.contains("invalid credentials") {
        "The username or password is incorrect.".into()
    } else if lower.contains("dns") || lower.contains("connect") || lower.contains("timed out") || lower.contains("timeout") {
        "The server did not answer. Check the address and your connection.".into()
    } else {
        let mut s = s;
        if let Some(first) = s.get(..1) {
            s = first.to_uppercase() + &s[1..];
        }
        if !s.ends_with('.') {
            s.push('.');
        }
        s
    }
}

/// What the password box holds while a remembered password stands in for the real one: eight invisible characters,
/// so the box shows eight dots.
/// "sending a photo…" under a chat's name; in a group with who it is.
fn sending_preview(name: &str, what: &str, group: bool) -> String {
    let doing = hearth_core::sending::doing(what);
    if group { format!("{} is {doing}…", name.split(' ').next().unwrap_or("Someone")) } else { format!("{doing}…") }
}

/// Someone who stops without a word is shown as typing this long.
const TYPING_FADES: std::time::Duration = std::time::Duration::from_secs(6);
/// Seconds between looks for the server after an automatic sign-in that did not reach it.
const AUTO_RETRY: [u64; 5] = [3, 5, 10, 20, 30];

const REMEMBERED: &str = "\u{2060}\u{2060}\u{2060}\u{2060}\u{2060}\u{2060}\u{2060}\u{2060}";

/// "Hearth 1.2.4 · calls, backups, two-step on", as Hearth Live Messenger for Android shows under the server field.
pub fn server_line(info: &hearth_core::models::ServerInfo) -> String {
    let mut s = format!("{} {}", info.name.clone().or(info.software.clone()).unwrap_or_else(|| "Hearth".into()), info.version.clone().unwrap_or_default());
    let mut on = vec![];
    for (k, label) in [("calls", "calls"), ("backups", "backups"), ("twoStep", "two-step")] {
        if info.feature(k) {
            on.push(label);
        }
    }
    if !on.is_empty() {
        s.push_str(" · ");
        s.push_str(&on.join(", "));
        s.push_str(" on");
    }
    s.trim().to_string()
}

/// The time beside a chat in the list (Hearth Live Messenger for Android listTime): the clock today, "Yesterday", a weekday this week, else the date.
pub fn list_time(ms: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let Some(t) = Local.timestamp_millis_opt(ms).single() else { return String::new() };
    let day = t.date_naive();
    let today = Local::now().date_naive();
    let age = (today - day).num_days();
    if age <= 0 {
        t.format("%H:%M").to_string()
    } else if age == 1 {
        "Yesterday".into()
    } else if age < 7 {
        t.format("%A").to_string()
    } else if day.year() == today.year() {
        t.format("%-d %b").to_string()
    } else {
        t.format("%-d %b %Y").to_string()
    }
}

/// The accent swatch's tint for the palette, as Hearth Live Messenger for Android's HearthLook.paletteFor: (hue turn from Hearth blue in degrees,
/// saturation scale). Hearth blue itself is no tint.
pub fn accent_tint(index: i32, custom: &str) -> (f32, f32) {
    // the same colours as the swatches in Options (SwatchColour in options.slint); 9 is "your colour"
    const RGB: [u32; 9] = [0x2f93c4, 0x3b6fe0, 0x15998a, 0x2e9e4a, 0xe0a00e, 0xd93636, 0xd83a78, 0x7a47e0, 0x5e707d];
    if index == CUSTOM_ACCENT {
        return match parse_hex(custom) {
            Some(rgb) => tint_of(rgb),
            None => (0.0, 1.0),
        };
    }
    let Some(&rgb) = RGB.get(index.max(0) as usize) else { return (0.0, 1.0) };
    if index <= 0 {
        return (0.0, 1.0);
    }
    tint_of(rgb)
}

/// The accent index of "your colour".
pub const CUSTOM_ACCENT: i32 = 9;

/// "#rrggbb" (or "rrggbb") to 0xrrggbb.
pub fn parse_hex(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    u32::from_str_radix(t, 16).ok()
}

/// Hue (degrees), saturation and lightness (0-1) of 0xrrggbb.
pub fn hsl_of(rgb: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s, l)
}

/// 0xrrggbb of an HSL colour.
pub fn rgb_of_hsl(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| (((v + m) * 255.0).round().clamp(0.0, 255.0)) as u32;
    (to(r) << 16) | (to(g) << 8) | to(b)
}

/// "Your colour" picker: the two sliders (hue 0-359, strength 0-100) to a colour, and back. Same rule on Android.
pub fn picker_colour(hue: i32, strength: i32) -> u32 {
    rgb_of_hsl(hue as f32, 0.15 + 0.6 * strength.clamp(0, 100) as f32 / 100.0, 0.47)
}

pub fn picker_sliders(rgb: u32) -> (i32, i32) {
    let (h, s, _) = hsl_of(rgb);
    (h.round() as i32 % 360, (((s - 0.15) / 0.6) * 100.0).round().clamp(0.0, 100.0) as i32)
}

fn tint_of(rgb: u32) -> (f32, f32) {
    const HEARTH_HUE: f32 = 199.0;
    let (h, s, _) = hsl_of(rgb);
    let calm = if (50.0..=170.0).contains(&h) { 0.7 } else { 1.0 };
    (h - HEARTH_HUE, (s / 0.55).clamp(0.2, 1.0) * calm)
}

#[cfg(test)]
mod accent_tests {
    #[test]
    fn hearth_blue_is_untinted_and_others_turn() {
        assert_eq!(super::accent_tint(0, ""), (0.0, 1.0));
        let (turn, _) = super::accent_tint(5, ""); // red
        assert!(turn < -150.0, "{turn}");
        let (_, sat) = super::accent_tint(8, ""); // graphite: calm
        // "your colour": the sliders and the code agree both ways
        let c = super::picker_colour(20, 80);
        assert_eq!(super::picker_sliders(c), (20, 80));
        assert_eq!(super::accent_tint(9, "#d93636"), super::accent_tint(5, ""));
        assert!(sat < 0.5, "{sat}");
    }
}
