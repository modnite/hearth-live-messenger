//! Desktop notifications for messages and calls that arrive while their chat window is closed. Clicking one opens
//! that chat; a message can be marked read (and, where the desktop has a text box in toasts, answered) and a call
//! answered or declined right there. On Windows they are Hearth's own toasts (name and icon registered under Hearth's app id), not
//! PowerShell's.

/// Hearth's Windows app id: toasts, taskbar grouping and the Start-menu entry all use it.
pub const AUMID: &str = "Hearth.LiveMessenger";

/// Call once at start-up, before any window: takes Hearth's app id and registers its toast name and icon.
pub fn register() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let wide: Vec<u16> = AUMID.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
        let icon = icon_file();
        if let Ok((key, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{AUMID}"))
        {
            let _ = key.set_value("DisplayName", &"Hearth Live Messenger");
            if let Some(p) = icon {
                let _ = key.set_value("IconUri", &p.to_string_lossy().into_owned());
            }
        }
    }
}

/// The Hearth icon as a file, for the toast (written to the data folder when the theme calls for another).
#[cfg(windows)]
pub fn icon_file() -> Option<std::path::PathBuf> {
    let p = hearth_core::store::data_dir().join("hearth-icon.png");
    if std::fs::read(&p).ok().as_deref() != Some(crate::tray::icon_now()) {
        std::fs::write(&p, crate::tray::icon_now()).ok()?;
    }
    Some(p)
}

/// What the person did with a toast.
pub enum Click {
    Open,
    Read,
    /// Linux only: the text typed into the toast.
    #[cfg_attr(windows, allow(dead_code))]
    Reply(String),
    #[cfg_attr(windows, allow(dead_code))]
    Answer,
    #[cfg_attr(windows, allow(dead_code))]
    Decline,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Kind {
    Message,
    Call,
    Update,
}

/// `token` lets a window come to the front on Wayland (see front.rs).
pub(crate) fn act(room_id: String, click: Click, token: Option<String>) {
    crate::app::ui(move |app| {
        crate::front::give_token(token);
        match click {
            Click::Open if room_id == UPDATE => {
                #[cfg(target_os = "linux")]
                app.show_main();
                crate::updater::offer(app, true)
            }
            Click::Open => {
                app.open_room(&room_id);
            }
            Click::Read => {
                clear(&room_id);
                let Some(s) = app.session() else { return };
                s.note_read(&room_id);
                app.schedule_rebuild();
                tokio::spawn(async move {
                    let _ = s.api().mark_read(&room_id).await;
                });
            }
            Click::Reply(text) => reply(app, room_id, text),
            Click::Answer => crate::calls::answer_ring(app, &room_id),
            Click::Decline => crate::calls::decline_ring(app, &room_id),
        }
    });
}

/// Sends what was typed into a toast. When that fails, the chat opens with the text in its box.
fn reply(app: &std::rc::Rc<crate::app::App>, room_id: String, text: String) {
    clear(&room_id);
    let text = text.trim().to_string();
    let Some(s) = app.session().filter(|_| !text.is_empty()) else { return };
    s.note_read(&room_id);
    app.schedule_rebuild();
    tokio::spawn(async move {
        let _ = s.api().mark_read(&room_id).await;
        match s.send_message(&room_id, &text, None).await {
            Ok(_) => crate::sounds::play(crate::sounds::Kind::Out),
            Err(e) => {
                let msg = crate::app::friendly(&e);
                crate::app::ui(move |app| {
                    if let Some(c) = app.open_room(&room_id) {
                        c.not_sent(&text, &msg);
                    }
                });
            }
        }
    });
}

const UPDATE: &str = "\u{0}update";

/// "Hearth 2.1.3 is available": clicking it shows the update popup.
pub fn update(version: &str) {
    raise_toast(Kind::Update, UPDATE, &format!("Hearth {version} is available"), "Click to update");
}

pub fn message(room_id: &str, who: &str, body: &str) {
    #[cfg(windows)]
    if crate::win_toast::message(room_id, who, &body.chars().take(160).collect::<String>()) {
        return;
    }
    raise_toast(Kind::Message, room_id, who, body);
}

/// Stays up, with Answer and Decline, until `call_over`.
pub fn call(room_id: &str, who: &str) {
    #[cfg(windows)]
    if crate::win_toast::show(room_id, who) {
        return;
    }
    raise_toast(Kind::Call, room_id, who, "is calling you");
}

fn raise_toast(kind: Kind, room_id: &str, who: &str, body: &str) {
    let room = room_id.to_string();
    let who = who.to_string();
    let body: String = body.chars().take(160).collect();
    #[cfg(windows)]
    std::thread::spawn(move || show(kind, room, who, body));
    #[cfg(target_os = "linux")]
    linux::send(linux::Cmd::Show { kind, room, who, body });
}

/// The ring is over (answered, declined, stopped): its toast goes away.
pub fn call_over(_room_id: &str) {
    #[cfg(windows)]
    crate::win_toast::hide(_room_id);
    #[cfg(target_os = "linux")]
    linux::send(linux::Cmd::Close { kind: Kind::Call, room: _room_id.to_string() });
}

/// The chat was opened or read: its message toast goes away.
pub fn clear(_room_id: &str) {
    #[cfg(windows)]
    crate::win_toast::clear(_room_id);
    #[cfg(target_os = "linux")]
    linux::send(linux::Cmd::Close { kind: Kind::Message, room: _room_id.to_string() });
}

/// Signed out or closing: nothing is left behind that a click could no longer answer.
pub fn clear_all() {
    #[cfg(windows)]
    crate::win_toast::clear_all();
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        linux::send(linux::Cmd::CloseAll(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_millis(300));
    }
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(windows)]
fn show(kind: Kind, room_id: String, who: String, body: String) {
    use tauri_winrt_notification::{IconCrop, Toast};
    let mut t = Toast::new(AUMID).title(&who).text1(&body).sound(None);
    if let Some(icon) = icon_file() {
        t = t.icon(&icon, IconCrop::Square, "");
    }
    if kind == Kind::Message {
        t = t.add_button("Mark as read", "read");
    }
    let t = t.on_activated(move |action| {
        let click = if action.as_deref() == Some("read") { Click::Read } else { Click::Open };
        act(room_id.clone(), click, None);
        Ok(())
    });
    if t.show().is_ok() {
        // the click is only heard while the toast lives in this process: keep it for the time it can sit in the
        // notification centre's recent list
        std::thread::sleep(std::time::Duration::from_secs(15 * 60));
    }
    drop(t);
}
