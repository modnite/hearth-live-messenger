//! Someone is calling: the ring window, its sound and its notification, from the first ring until it is answered,
//! declined or over. The call itself (calls.rs) only starts once the call is answered, so ringing needs no camera,
//! microphone or call engine.
use crate::app::App;
use crate::pictures::{letter, name_colour};
use crate::*;
use slint::ComponentHandle;
use std::rc::Rc;
use std::time::Duration;

pub struct Ring {
    pub win: RingWindow,
    pub room_id: String,
    from_id: String,
    from_name: String,
    /// A call nobody picks up stops ringing by itself, also if the server never says so (45 s, as on Android).
    _timeout: slint::Timer,
}

/// The server says a call rings here.
pub fn incoming(app: &Rc<App>, room_id: &str, from_id: &str, from_name: &str) {
    crate::calls::step("a call is ringing");
    if find(app, room_id).is_some() || crate::calls::is_in(app, room_id) {
        return;
    }
    crate::sounds::ring(true);
    crate::notify::call(room_id, from_name);
    let win = match RingWindow::new() {
        Ok(w) => w,
        Err(e) => {
            log::error!("ring window: {e}");
            return;
        }
    };
    let (a, room) = (Rc::downgrade(app), room_id.to_string());
    win.on_answer(move || {
        if let Some(app) = a.upgrade() {
            answer(&app, &room);
        }
    });
    let (a, room) = (Rc::downgrade(app), room_id.to_string());
    win.on_decline(move || {
        if let Some(app) = a.upgrade() {
            decline(&app, &room);
        }
    });
    let (a, room) = (Rc::downgrade(app), room_id.to_string());
    win.window().on_close_requested(move || {
        if let Some(app) = a.upgrade() {
            decline(&app, &room);
        }
        slint::CloseRequestResponse::HideWindow
    });
    let timeout = slint::Timer::default();
    let (a, room) = (Rc::downgrade(app), room_id.to_string());
    timeout.start(slint::TimerMode::SingleShot, Duration::from_secs(45), move || {
        if let Some(app) = a.upgrade() {
            stop(&app, &room);
        }
    });
    let ring = Rc::new(Ring { win, room_id: room_id.into(), from_id: from_id.into(), from_name: from_name.into(), _timeout: timeout });
    ring.refresh(app);
    app.rings.borrow_mut().push(ring.clone());
    app.apply_theme();
    if let Err(e) = ring.win.show() {
        log::error!("ring window: {e}");
    }
    crate::front::call_attention(&ring.win);
}

impl Ring {
    /// Who calls, with their picture, and who is in the call already (IncomingCallView on Android).
    pub fn refresh(&self, app: &App) {
        let me = app.me_id();
        let room = app.session().and_then(|s| s.room(&self.room_id));
        let caller = app.user(&self.from_id);
        let (title, fill, picture) = match room.filter(|r| !r.is_direct()) {
            Some(r) => {
                let t = r.title(&me);
                (t.clone(), name_colour(&t, None), app.avatar(r.avatar.as_deref()))
            }
            None => (
                self.from_name.clone(),
                name_colour(&self.from_name, caller.as_ref().and_then(|u| u.avatar_color.as_deref())),
                app.avatar(caller.as_ref().and_then(|u| u.avatar.as_deref())),
            ),
        };
        let others: Vec<String> = app
            .session()
            .and_then(|s| s.active_calls().into_iter().find(|c| c.room_id.as_deref() == Some(self.room_id.as_str())))
            .and_then(|c| c.participants)
            .unwrap_or_default()
            .iter()
            .filter(|id| **id != self.from_id && **id != me)
            .map(|id| app.user_name(id))
            .collect();
        let mut line = format!("{} is calling", self.from_name);
        if !others.is_empty() {
            line = format!("{line} \u{00B7} {} in the call", others.join(", "));
        }
        self.win.set_letter(letter(&title).into());
        self.win.set_heading(title.into());
        self.win.set_line(line.into());
        self.win.set_fill(fill);
        self.win.set_has_picture(picture.is_some());
        self.win.set_picture(picture.map(|p| p.0).unwrap_or_default());
    }
}

fn find(app: &App, room_id: &str) -> Option<Rc<Ring>> {
    app.rings.borrow().iter().find(|r| r.room_id == room_id).cloned()
}

pub fn rings(app: &App, room_id: &str) -> bool {
    find(app, room_id).is_some()
}

/// Takes the ring away: its window, sound and notification. False when nothing rang for this chat.
pub fn stop(app: &App, room_id: &str) -> bool {
    let Some(ring) = find(app, room_id) else { return false };
    app.rings.borrow_mut().retain(|r| r.room_id != room_id);
    let _ = ring.win.hide();
    crate::notify::call_over(room_id);
    if app.rings.borrow().is_empty() {
        crate::sounds::ring(false);
    }
    // it can be one of its own buttons that got us here: let the window go only after that click is done
    slint::Timer::single_shot(Duration::ZERO, move || drop(ring));
    true
}

/// Sign-out: nothing rings any more.
pub fn stop_all(app: &App) {
    let rooms: Vec<String> = app.rings.borrow().iter().map(|r| r.room_id.clone()).collect();
    for r in rooms {
        stop(app, &r);
    }
}

/// Answer, from the ring window, the notification or the chat's Call button.
pub fn answer(app: &Rc<App>, room_id: &str) {
    crate::calls::step("answering");
    if stop(app, room_id) {
        crate::calls::accept(app, room_id);
    }
}

pub fn decline(app: &Rc<App>, room_id: &str) {
    if !stop(app, room_id) {
        return;
    }
    if let Some(s) = app.session() {
        let room = room_id.to_string();
        tokio::spawn(async move {
            let _ = s.call_decline(&room).await;
        });
    }
}
