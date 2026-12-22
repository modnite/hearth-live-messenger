//! New messages on the taskbar: the button of the chat's window lights up when a message arrives while that window is
//! behind others or minimized, and goes back to normal once the window is in front. A chat that isn't open has no
//! button, so the contact list's button lights up for it, until the list comes to the front or the chat is read
//! (here or on another device).
//!
//! Windows flashes the button. X11 desktops, KDE and the wlroots ones mark the window as wanting attention (on Wayland
//! through an activation token). GNOME answers that with a notification of its own, "X is ready", so there Hearth
//! asks the dock (Ubuntu's, Dash to Dock) to light up the icon, and shows the message as a normal notification because
//! plain GNOME has no taskbar or dock on screen.
use crate::app::App;
use hearth_core::models::presence;
use slint::winit_030::{winit::window::UserAttentionType, WinitWindowAccessor};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
struct Lit {
    /// Chats whose own window is lit up.
    chats: HashSet<String>,
    /// Open chats with something unread in them: read once their window comes to the front.
    unread: HashSet<String>,
    /// Chats without a window that the contact list is lit up for.
    list: HashSet<String>,
    list_lit: bool,
    /// Runs only while something is lit up or unread: notices the window coming to the front.
    watch: Option<Timer>,
}

thread_local! {
    static LIT: RefCell<Lit> = RefCell::new(Lit::default());
}

/// The window has the focus: what it shows is being read.
pub fn in_front(w: &slint::Window) -> bool {
    w.is_visible() && w.with_winit_window(|x| x.has_focus()).unwrap_or(false)
}

/// A message from someone else arrived. The caller has checked that the chat isn't muted.
pub fn message(app: &Rc<App>, room_id: &str) {
    if !app.prefs.borrow().taskbar || busy(app) {
        return;
    }
    let conv = app.convs.borrow().get(room_id).cloned();
    match conv {
        Some(c) => {
            if in_front(c.win.window()) {
                return;
            }
            light(c.win.window(), true);
            LIT.with(|l| l.borrow_mut().chats.insert(room_id.to_string()));
        }
        None => {
            // closed to the tray it has no button either; the notification is what shows then
            if !app.main.window().is_visible() || in_front(app.main.window()) {
                return;
            }
            light(app.main.window(), true);
            LIT.with(|l| {
                let mut l = l.borrow_mut();
                l.list.insert(room_id.to_string());
                l.list_lit = true;
            });
        }
    }
    dock(true);
    watch(app);
}

/// Something arrived in an open chat that is behind other windows (muted or not).
pub fn unread(app: &Rc<App>, room_id: &str) {
    LIT.with(|l| l.borrow_mut().unread.insert(room_id.to_string()));
    watch(app);
}

/// True on GNOME for a chat that is open behind other windows: the message is shown as a notification too.
pub fn wants_notification(app: &App, room_id: &str) -> bool {
    gnome() && app.prefs.borrow().taskbar && !busy(app) && app.convs.borrow().get(room_id).is_some_and(|c| !in_front(c.win.window()))
}

/// I read this chat somewhere.
pub fn read(app: &Rc<App>, room_id: &str) {
    let (list, chat) = LIT.with(|l| {
        let mut l = l.borrow_mut();
        l.unread.remove(room_id);
        (l.list.remove(room_id), l.chats.remove(room_id))
    });
    if chat {
        if let Some(c) = app.convs.borrow().get(room_id) {
            light(c.win.window(), false);
        }
    }
    if list || chat {
        check(app);
    }
}

fn busy(app: &App) -> bool {
    app.data.borrow().users.get(&app.me_id()).and_then(|u| u.status.as_deref()) == Some(presence::BUSY)
}

fn watch(app: &Rc<App>) {
    let weak = Rc::downgrade(app);
    LIT.with(|l| {
        l.borrow_mut().watch.get_or_insert_with(|| {
            let t = Timer::default();
            t.start(TimerMode::Repeated, Duration::from_millis(400), move || {
                if let Some(app) = weak.upgrade() {
                    check(&app);
                }
            });
            t
        });
    });
}

/// Puts out every button that has been seen to, and stops watching once none is left.
fn check(app: &Rc<App>) {
    let off = !app.prefs.borrow().taskbar || app.session().is_none();
    let convs = app.convs.borrow();
    let mut seen = vec![];
    let (dark, done) = LIT.with(|l| {
        let mut l = l.borrow_mut();
        l.chats.retain(|room| {
            let Some(c) = convs.get(room) else { return false };
            let keep = !off && !in_front(c.win.window());
            if !keep {
                light(c.win.window(), false);
            }
            keep
        });
        l.unread.retain(|room| {
            let Some(c) = convs.get(room) else { return false };
            let keep = !in_front(c.win.window());
            if !keep {
                seen.push(c.clone());
            }
            keep
        });
        // a chat opened since then has its own window now
        l.list.retain(|room| !convs.contains_key(room));
        let main = app.main.window();
        if off || !main.is_visible() || in_front(main) {
            l.list.clear();
        }
        if l.list.is_empty() && std::mem::take(&mut l.list_lit) {
            light(main, false);
        }
        let dark = l.chats.is_empty() && l.list.is_empty();
        (dark, dark && l.unread.is_empty())
    });
    drop(convs);
    if !seen.is_empty() {
        for c in seen {
            c.mark_read(app);
        }
        app.schedule_rebuild();
    }
    if dark {
        dock(false);
    }
    if done {
        // not dropped here: this may be running inside the timer's own callback
        let t = LIT.with(|l| l.borrow_mut().watch.take());
        if let Some(t) = t {
            t.stop();
            slint::Timer::single_shot(Duration::ZERO, move || drop(t));
        }
    }
}

fn light(w: &slint::Window, on: bool) {
    if gnome() {
        return;
    }
    w.with_winit_window(|x| x.request_user_attention(on.then_some(UserAttentionType::Informational)));
}

#[cfg(not(target_os = "linux"))]
fn gnome() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn gnome() -> bool {
    use std::sync::OnceLock;
    static GNOME: OnceLock<bool> = OnceLock::new();
    *GNOME.get_or_init(|| is_gnome(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()))
}

/// GNOME itself, not the desktops that also name it but have a taskbar of their own.
#[cfg(target_os = "linux")]
fn is_gnome(desktop: &str) -> bool {
    let has = |n: &str| desktop.split(':').any(|d| d.eq_ignore_ascii_case(n));
    has("GNOME") && !has("Budgie") && !has("GNOME-Flashback")
}

#[cfg(not(target_os = "linux"))]
fn dock(_on: bool) {}

/// The dock's icon on GNOME. The connection stays open, because docks forget an app's state when it goes away.
#[cfg(target_os = "linux")]
fn dock(on: bool) {
    use std::collections::HashMap;
    use std::sync::{mpsc, OnceLock};
    static TX: OnceLock<mpsc::Sender<bool>> = OnceLock::new();
    if !gnome() {
        return;
    }
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<bool>();
        std::thread::spawn(move || {
            let Ok(bus) = zbus::blocking::Connection::session() else { return };
            let mut last = false;
            for on in rx {
                if std::mem::replace(&mut last, on) == on {
                    continue;
                }
                let props = HashMap::from([("urgent", zbus::zvariant::Value::from(on))]);
                let r = bus.emit_signal(
                    None::<&str>,
                    "/com/canonical/unity/launcherentry/hearth",
                    "com.canonical.Unity.LauncherEntry",
                    "Update",
                    &("application://hearth-live-messenger.desktop", props),
                );
                if let Err(e) = r {
                    log::warn!("dock: {e}");
                }
            }
        });
        tx
    });
    let _ = tx.send(on);
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::is_gnome;

    #[test]
    fn which_desktops_count_as_gnome() {
        assert!(is_gnome("GNOME"));
        assert!(is_gnome("ubuntu:GNOME"));
        assert!(!is_gnome("KDE"));
        assert!(!is_gnome("Budgie:GNOME"));
        assert!(!is_gnome("GNOME-Flashback:GNOME"));
        assert!(!is_gnome(""));
    }
}
