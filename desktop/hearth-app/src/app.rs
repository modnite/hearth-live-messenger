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

#[derive(Clone, Debug)]
enum RowRef {
    Header(String),
    Contact(String),
    Group(String),
    Request(String),
    Empty,
}

#[derive(Default)]
pub struct ListData {
    pub users: HashMap<String, HearthUser>,
    pub contacts: HashSet<String>,
    pub incoming: Vec<HearthUser>,
    pub outgoing: Vec<HearthUser>,
    pub blocked: HashSet<String>,
    selected: Option<String>,
}

pub struct App {
    pub main: MainWindow,
    pub account: RefCell<Option<Arc<Account>>>,
    pub data: RefCell<ListData>,
    pub convs: RefCell<HashMap<String, Rc<Conv>>>,
    pub call: RefCell<Option<Rc<CallCtl>>>,
    pub options: RefCell<Option<Rc<crate::options::Options>>>,
    pub pictures: Pictures,
    pub prefs: RefCell<Prefs>,
    rows: RefCell<Vec<RowRef>>,
    rows_model: Rc<VecModel<ListRow>>,
    search: RefCell<String>,
    pictures_pending: Cell<bool>,
    rebuild_pending: Cell<bool>,
    events_gen: Cell<u64>,
    new_group_ids: RefCell<Vec<String>>,
}

pub fn run() -> anyhow::Result<()> {
    let main = MainWindow::new()?;
    crate::startup::mark("window built");
    let prefs = Prefs::load();
    let rows_model = Rc::new(VecModel::<ListRow>::default());
    main.global::<MainState>().set_rows(ModelRc::from(rows_model.clone()));
    let app = Rc::new(App {
        main,
        account: RefCell::new(None),
        data: RefCell::new(ListData::default()),
        convs: RefCell::new(HashMap::new()),
        call: RefCell::new(None),
        options: RefCell::new(None),
        pictures: Pictures::default(),
        prefs: RefCell::new(prefs),
        rows: RefCell::new(vec![]),
        rows_model,
        search: RefCell::new(String::new()),
        rebuild_pending: Cell::new(false),
        pictures_pending: Cell::new(false),
        events_gen: Cell::new(0),
        new_group_ids: RefCell::new(vec![]),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    app.apply_look();
    app.wire();
    app.load_saved();
    app.main.show()?;
    crate::startup::mark("window shown");
    crate::startup::watch_first_frame(app.main.window());
    crate::tray::start();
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
    crate::tray::stop();
    // the window closed: leave any call cleanly, sign the socket off
    if let Some(c) = app.call.borrow().clone() {
        c.leave_now();
    }
    APP.with(|a| *a.borrow_mut() = None);
    Ok(())
}

impl App {
    pub fn session(&self) -> Option<hearth_core::session::Session> {
        self.account.borrow().as_ref().map(|a| a.session().clone())
    }

    pub fn me_id(&self) -> String {
        self.account.borrow().as_ref().and_then(|a| a.me()).and_then(|u| u.id).unwrap_or_default()
    }

    pub fn apply_look(&self) {
        let p = self.prefs.borrow();
        let apply = |h: H, t: T| {
            h.set_mode(p.theme);
            t.set_compact(p.compact);
            t.set_tiles(p.tiles);
        };
        apply(self.main.global::<H>(), self.main.global::<T>());
        for c in self.convs.borrow().values() {
            apply(c.win.global::<H>(), c.win.global::<T>());
        }
        if let Some(o) = self.options.borrow().as_ref() {
            apply(o.win.global::<H>(), o.win.global::<T>());
        }
        if let Some(c) = self.call.borrow().as_ref() {
            apply(c.win.global::<H>(), c.win.global::<T>());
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
        cb!(on_dialog_done, |app, key| app.dialog_done(&key));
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
        s.set_remember_me(saved.remember_username);
        s.set_remember_password(saved.remember_password);
        s.set_sign_in_automatically(saved.sign_in_automatically);
        // --server <address> or HEARTH_URL wins over the saved one
        let args: Vec<String> = std::env::args().collect();
        let forced = args.iter().position(|a| a == "--server").and_then(|i| args.get(i + 1).cloned()).or_else(|| std::env::var("HEARTH_URL").ok());
        if let Some(server) = forced.clone() {
            s.set_server(display_server(&server).into());
        }
        self.check_server();
        if saved.sign_in_automatically && saved.has_remembered_device() && forced.as_deref().map(|f| saved.server_url.as_deref().map(|s| s.contains(display_server(f).as_str())).unwrap_or(false)).unwrap_or(true) {
            if let Some(server) = saved.server_url {
                self.auto_sign_in(server);
            }
        }
    }

    // ------------------------------------------------------------------ sign-in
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
                AutoSignInStatus::SignedIn => ui(move |app| app.signed_in(account)),
                AutoSignInStatus::Skipped => ui(|app| app.main.global::<MainState>().set_signing_in(false)),
                AutoSignInStatus::Expired => ui(|app| app.sign_in_failed("Sign in again, please.".into())),
                AutoSignInStatus::Failed => {
                    let msg = r.error.map(|e| friendly(&e)).unwrap_or_else(|| "The server did not answer.".into());
                    ui(move |app| app.sign_in_failed(msg))
                }
            }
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
                Ok(_) => ui(move |app| app.signed_in(account)),
                Err(e) if e.needs_two_factor() => ui(|app| {
                    let s = app.main.global::<MainState>();
                    s.set_signing_in(false);
                    s.set_ask_two_step(true);
                }),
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

    fn signed_in(self: &Rc<Self>, account: Arc<Account>) {
        let s = self.main.global::<MainState>();
        let status = s.get_sign_in_as().to_string();
        *self.account.borrow_mut() = Some(account.clone());
        s.set_signing_in(false);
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
        let acc = account.clone();
        tokio::spawn(async move {
            if let Err(e) = acc.session().start().await {
                log::warn!("session start: {e}");
            }
            let st = if status == "offline" { presence::INVISIBLE.to_string() } else { status };
            let msg = acc.me().and_then(|u| u.status_message);
            let _ = acc.session().set_presence(&st, msg.as_deref()).await;
            ui(|app| app.reload_everything());
        });
    }

    /// The tray's Open: bring the contact list back.
    pub fn show_main(&self) {
        let _ = self.main.show();
        self.main.window().set_minimized(false);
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
        if let Some(c) = self.call.borrow_mut().take() {
            c.leave_now();
        }
        for (_, c) in self.convs.borrow_mut().drain() {
            let _ = c.win.hide();
        }
        if let Some(o) = self.options.borrow_mut().take() {
            let _ = o.win.hide();
        }
        self.events_gen.set(self.events_gen.get() + 1);
        if let Some(acc) = self.account.borrow_mut().take() {
            tokio::spawn(async move { acc.sign_out().await });
        }
        *self.data.borrow_mut() = ListData::default();
        self.rows_model.set_vec(vec![]);
        self.pictures.clear();
        let s = self.main.global::<MainState>();
        s.set_signed_in(false);
        s.set_sign_in_automatically(false);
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
                        d.blocked = b.into_iter().filter_map(|u| u.id).collect();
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
                self.update_me();
                self.schedule_rebuild();
            }
            MessageAdded(m) => {
                let room = m.room_id.clone().unwrap_or_default();
                let mine = m.user_id.as_deref() == Some(self.me_id().as_str());
                if let Some(c) = self.convs.borrow().get(&room).cloned() {
                    c.message_added(self, m);
                } else if !mine && !m.is_system_text() {
                    self.toast_message(&room, &m);
                }
                self.schedule_rebuild();
            }
            MessageUpdated(m) => {
                let room = m.room_id.clone().unwrap_or_default();
                if let Some(c) = self.convs.borrow().get(&room).cloned() {
                    c.message_updated(self, m);
                }
            }
            MessageRemoved { room_id, message_id } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.message_removed(self, &message_id);
                }
            }
            RoomChanged(_) | RoomRemoved { .. } | RoomsReloaded(_) => {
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
            }
            TypingChanged { room_id, user_id, typing } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.typing(self, &user_id, typing);
                }
            }
            Nudged { room_id, from_user_id } => {
                let c = self.open_room(&room_id);
                if let Some(c) = c {
                    c.nudged(self, &from_user_id);
                }
            }
            PinsChanged { room_id, pinned } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.pins_changed(self, pinned);
                }
            }
            ReadChanged { room_id, .. } => {
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.refresh_read_line(self);
                }
            }
            ConnectionChanged(st) => {
                use hearth_core::realtime::ConnectionState as C;
                self.show_connection(st);
                if matches!(st, C::Open) {
                    self.reload_everything();
                }
            }
            Demoted(_) | Faulted(_) => {
                let s = self.main.global::<MainState>();
                s.set_notice("The server signed this computer out. Sign in again.".into());
                s.set_notice_action(SharedString::new());
            }
            Resynced(_) => {
                for c in self.convs.borrow().values() {
                    c.reload(self);
                }
            }
            CallStateChanged(c) => self.call_state_changed(c),
            IncomingCall { room_id, from_user_id: _, from_name } => crate::calls::incoming(self, &room_id, &from_name),
            RingStopped { room_id } => crate::calls::ring_stopped(self, &room_id),
            CallAccepted { .. } | CallDeclined { .. } => {}
            CallEnded { room_id } => {
                crate::calls::ring_stopped(self, &room_id);
                if let Some(c) = self.convs.borrow().get(&room_id).cloned() {
                    c.call_changed(self);
                }
            }
            StickersChanged => {}
        }
    }

    fn show_connection(&self, st: hearth_core::realtime::ConnectionState) {
        use hearth_core::realtime::ConnectionState as C;
        {
                let s = self.main.global::<MainState>();
                let server = s.get_server();
                let (text, sq) = match st {
                    C::Open => (format!("Connected · {}", server), "online"),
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
        if let Some(ctl) = self.call.borrow().clone() {
            ctl.server_state(self, &c);
        }
        self.schedule_rebuild();
    }

    fn toast_message(&self, room_id: &str, m: &hearth_core::models::Message) {
        if !self.prefs.borrow().notify {
            return;
        }
        let who = m.user.as_ref().map(|u| u.name().to_string()).unwrap_or_default();
        let body = self
            .session()
            .and_then(|s| s.readable(room_id, m.body.as_deref()))
            .unwrap_or_else(|| if m.has_attachments() { "Sent a file".into() } else { String::new() });
        crate::notify::message(&who, &body);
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

    fn refresh_pictures(self: &Rc<Self>) {
        self.update_me();
        self.schedule_rebuild();
        for c in self.convs.borrow().values() {
            c.pictures_changed(self);
        }
        if let Some(c) = self.call.borrow().as_ref() {
            c.refresh_tiles(self);
        }
    }

    // ------------------------------------------------------------------ the list
    fn schedule_rebuild(self: &Rc<Self>) {
        if self.rebuild_pending.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        slint::Timer::single_shot(std::time::Duration::from_millis(30), move || {
            if let Some(app) = w.upgrade() {
                app.rebuild_pending.set(false);
                app.rebuild_list();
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

        // Groups
        let groups: Vec<&Room> = rooms.iter().filter(|r| !r.is_direct() && !r.archived && matches(&r.title(&me))).collect();
        if !groups.is_empty() {
            if header(&mut rows, &mut refs, "Groups", format!("({})", groups.len())) {
                for r in groups {
                    let id = r.id.clone().unwrap_or_default();
                    let live = session.active_calls().iter().any(|c| c.room_id.as_deref() == Some(id.as_str()) && c.participants.as_ref().map(|p| !p.is_empty()).unwrap_or(false));
                    rows.push(ListRow {
                        kind: "group".into(),
                        id: id.clone().into(),
                        name: r.title(&me).into(),
                        message: if live { "In a call".into() } else { SharedString::new() },
                        status: "online".into(),
                        count: if r.unread > 0 { format!("{} new", r.unread).into() } else { SharedString::new() },
                        unread: r.unread,
                        selected: selected.as_deref() == Some(id.as_str()),
                        expanded: false,
                        ..Default::default()
                    });
                    refs.push(RowRef::Group(id));
                }
            }
        }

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
                        kind: "contact".into(),
                        id: u.id.clone().unwrap_or_default().into(),
                        name: u.name().into(),
                        message: "Request sent".into(),
                        status: "offline".into(),
                        ..Default::default()
                    });
                    refs.push(RowRef::Empty);
                }
            }
        }
        if rows.is_empty() && !search.is_empty() {
            rows.push(ListRow { kind: "empty".into(), name: "Nobody by that name".into(), ..Default::default() });
            refs.push(RowRef::Empty);
        }
        drop(d);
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
            RowRef::Contact(id) | RowRef::Group(id) | RowRef::Request(id) => id,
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
            RowRef::Group(id) => {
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
        if let Some(c) = self.convs.borrow().get(room_id).cloned() {
            let _ = c.win.show();
            c.win.window().set_minimized(false);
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
            (RowRef::Request(id), "ignore") => {
                tokio::spawn(async move {
                    let _ = session.api().remove_contact(&id).await;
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
            (RowRef::Contact(_), "rename") => {}
            _ => {}
        }
    }

    fn show_profile(&self, id: &str) {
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
        s.set_dialog_hint2(SharedString::new());
        s.set_dialog_text2(SharedString::new());
        s.set_dialog_confirm(confirm.into());
        s.set_dialog_danger(false);
        s.set_dialog_busy(false);
        s.set_dialog_error(SharedString::new());
        s.set_dialog_checks(ModelRc::default());
        s.set_dialog_open(true);
        let _ = self.main.show();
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

    fn dialog_done(self: &Rc<Self>, key: &str) {
        let s = self.main.global::<MainState>();
        let text = s.get_dialog_text().trim().to_string();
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
        match kind.as_str() {
            "message" => {
                busy(&s);
                let st = self.data.borrow().users.get(&self.me_id()).and_then(|u| u.status.clone()).unwrap_or_else(|| "online".into());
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
        let _ = open::that_detached(url);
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

/// "Hearth 1.2.4 · calls, backups, two-step on", as Ember shows under the server field.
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
