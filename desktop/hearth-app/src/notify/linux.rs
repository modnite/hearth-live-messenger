//! Toasts through the desktop's org.freedesktop.Notifications service. Spoken directly rather than through a crate,
//! because raising a window on Wayland needs the ActivationToken signal that comes with a click.
//!
//! One toast per chat: a newer message takes the older one's place, and opening the chat takes it away. One thread
//! sends, one listens for clicks, however many toasts there are.
use super::{act, Click, Kind};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::Value;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

pub enum Cmd {
    Show { kind: Kind, room: String, who: String, body: String },
    Close { kind: Kind, room: String },
    CloseAll(Sender<()>),
}

struct Toast {
    kind: Kind,
    room: String,
    /// The service that showed it. Ids start over when a desktop restarts its service, so an id only counts from there.
    server: String,
    /// Not reported expired.
    live: bool,
    token: Option<String>,
}

type Toasts = Mutex<HashMap<u32, Toast>>;

fn toasts() -> &'static Toasts {
    static T: OnceLock<Toasts> = OnceLock::new();
    T.get_or_init(Default::default)
}

/// Hands work to the sending thread (started on first use).
pub fn send(cmd: Cmd) {
    static TX: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        let _ = std::thread::Builder::new().name("toasts".into()).spawn(move || run(rx));
        Mutex::new(tx)
    });
    let _ = tx.lock().send(cmd);
}

fn run(rx: Receiver<Cmd>) {
    let mut conn: Option<Connection> = None;
    for cmd in rx {
        match cmd {
            Cmd::Show { kind, room, who, body } => {
                if conn.is_none() {
                    conn = connect().map_err(|e| log::warn!("notifications: {e}")).ok();
                }
                let Some(c) = &conn else { continue };
                if let Err(e) = show(c, kind, &room, &who, &body) {
                    log::warn!("notification: {e}");
                    // a lost session bus connection: start over with the next toast
                    if matches!(e, zbus::Error::InputOutput(_)) {
                        conn = None;
                    }
                }
            }
            Cmd::Close { kind, room } => {
                if let Some(c) = &conn {
                    close(c, |t| t.kind == kind && t.room == room);
                }
            }
            Cmd::CloseAll(done) => {
                if let Some(c) = &conn {
                    close(c, |_| true);
                }
                let _ = done.send(());
            }
        }
    }
}

fn connect() -> zbus::Result<Connection> {
    let conn = Connection::session()?;
    let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface(NAME)?.build();
    let signals = MessageIterator::for_match_rule(rule, &conn, Some(64))?;
    std::thread::Builder::new()
        .name("toast-clicks".into())
        .spawn(move || {
            for m in signals.flatten() {
                heard(&m);
            }
        })
        .map_err(|e| zbus::Error::InputOutput(e.into()))?;
    Ok(conn)
}

fn heard(m: &zbus::Message) {
    let h = m.header();
    let from = h.sender().map(|s| s.to_string()).unwrap_or_default();
    let body = m.body();
    let clicked = match h.member().map(|m| m.as_str()).unwrap_or_default() {
        // arrives just before the click it belongs to
        "ActivationToken" => {
            if let Ok((id, token)) = body.deserialize::<(u32, String)>() {
                if let Some(t) = toasts().lock().get_mut(&id).filter(|t| t.server == from) {
                    t.token = Some(token);
                }
            }
            return;
        }
        "ActionInvoked" => {
            let Ok((id, action)) = body.deserialize::<(u32, String)>() else { return };
            let click = match action.as_str() {
                "default" => Click::Open,
                "read" => Click::Read,
                "answer" => Click::Answer,
                "decline" => Click::Decline,
                _ => return,
            };
            (id, click)
        }
        "NotificationReplied" => {
            let Ok((id, text)) = body.deserialize::<(u32, String)>() else { return };
            (id, Click::Reply(text))
        }
        "NotificationClosed" => {
            let Ok((id, reason)) = body.deserialize::<(u32, u32)>() else { return };
            let mut all = toasts().lock();
            if all.get(&id).is_none_or(|t| t.server != from) {
                return;
            }
            // expired: some desktops still take clicks on it in their list
            const EXPIRED: u32 = 1;
            if reason == EXPIRED {
                all.get_mut(&id).unwrap().live = false;
            } else {
                all.remove(&id);
            }
            return;
        }
        _ => return,
    };
    let (id, click) = clicked;
    let hit = toasts().lock().get_mut(&id).filter(|t| t.server == from).map(|t| (t.room.clone(), t.token.take()));
    if let Some((room, token)) = hit {
        act(room, click, token);
    }
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(c: &Connection, method: &str, body: &B) -> zbus::Result<zbus::Message> {
    c.call_method(Some(NAME), PATH, Some(NAME), method, body)
}

fn show(c: &Connection, kind: Kind, room: &str, who: &str, body: &str) -> zbus::Result<()> {
    // asked each time: the desktop may have swapped its notification service since
    let caps: Vec<String> = call(c, "GetCapabilities", &())?.body().deserialize()?;
    let can = |cap: &str| caps.iter().any(|c| c == cap);
    let body = if can("body-markup") { escape(body) } else { body.to_string() };
    // a service without buttons may show a dialog instead of a toast when given some
    let actions = if can("actions") { actions(kind, can("inline-reply")) } else { vec![] };
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("desktop-entry", Value::from(crate::tray::APP_ID));
    // Hearth plays its own sounds
    hints.insert("suppress-sound", Value::from(true));
    let (category, urgency, timeout) = match kind {
        Kind::Call => ("call.incoming", 2u8, 0i32),
        Kind::Message => ("im.received", 1, -1),
        Kind::Update => ("", 1, -1),
    };
    if !category.is_empty() {
        hints.insert("category", Value::from(category));
    }
    hints.insert("urgency", Value::from(urgency));
    if kind == Kind::Call {
        // stays until the ring is over, also after a click on it
        hints.insert("resident", Value::from(true));
    }
    let replaces = toasts().lock().iter().find(|(_, t)| t.live && t.kind == kind && t.room == room).map(|(id, _)| *id).unwrap_or(0);
    let args = ("Hearth Live Messenger", replaces, crate::tray::icon_for_toasts(), who, body, actions, hints, timeout);
    let reply = call(c, "Notify", &args)?;
    let id: u32 = reply.body().deserialize()?;
    let server = reply.header().sender().map(|s| s.to_string()).unwrap_or_default();
    let mut all = toasts().lock();
    if all.len() >= 200 {
        all.retain(|_, t| t.live);
    }
    all.insert(id, Toast { kind, room: room.to_string(), server, live: true, token: None });
    Ok(())
}

fn actions(kind: Kind, reply: bool) -> Vec<&'static str> {
    let mut a = vec!["default", "Open"];
    match kind {
        Kind::Message => {
            if reply {
                a.extend(["inline-reply", "Reply"]);
            }
            a.extend(["read", "Mark as read"]);
        }
        Kind::Call => a.extend(["answer", "Answer", "decline", "Decline"]),
        Kind::Update => {}
    }
    a
}

fn close(c: &Connection, which: impl Fn(&Toast) -> bool) {
    let ids: Vec<u32> = {
        let mut all = toasts().lock();
        let ids = all.iter().filter(|(_, t)| which(t)).map(|(id, _)| *id).collect::<Vec<_>>();
        ids.into_iter().filter(|id| all.remove(id).is_some()).collect()
    };
    for id in ids {
        let _ = call(c, "CloseNotification", &(id,));
    }
}

/// A body is markup to services that say so: the text a person typed has to arrive as text.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_is_not_markup() {
        assert_eq!(escape("a < b && <b>c</b>"), "a &lt; b &amp;&amp; &lt;b&gt;c&lt;/b&gt;");
    }

    #[test]
    fn reply_only_where_the_desktop_can_take_it() {
        assert_eq!(actions(Kind::Message, false), ["default", "Open", "read", "Mark as read"]);
        assert!(actions(Kind::Message, true).contains(&"inline-reply"));
        assert!(actions(Kind::Call, true).contains(&"decline"));
        assert_eq!(actions(Kind::Update, true).len(), 2);
    }
}
