//! Desktop notifications for messages and calls that arrive while their chat window is closed. Clicking one opens
//! that chat. On Windows they are Hearth's own toasts (name and icon registered under Hearth's app id), not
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

/// The Hearth icon as a file, for the toast (written to the data folder once).
#[cfg(windows)]
pub fn icon_file() -> Option<std::path::PathBuf> {
    let p = hearth_core::store::data_dir().join("hearth-icon.png");
    if std::fs::read(&p).ok().as_deref() != Some(crate::tray::ICON_256) {
        std::fs::write(&p, crate::tray::ICON_256).ok()?;
    }
    Some(p)
}

/// A toast's click: its chat, or (UPDATE) the update popup.
fn open_chat(room_id: String) {
    crate::app::ui(move |app| {
        if room_id == UPDATE {
            crate::updater::offer(app, true);
        } else {
            app.open_room(&room_id);
        }
    });
}

const UPDATE: &str = "\u{0}update";

/// "Hearth 2.1.3 is available": clicking it shows the update popup.
pub fn update(version: &str) {
    message(UPDATE, &format!("Hearth {version} is available"), "Click to update");
}

pub fn message(room_id: &str, who: &str, body: &str) {
    let room_id = room_id.to_string();
    let who = who.to_string();
    let body: String = body.chars().take(160).collect();
    std::thread::spawn(move || show(room_id, who, body));
}

/// A call rings: stays up, with Answer and Decline, until call_over.
pub fn call(room_id: &str, who: &str) {
    #[cfg(windows)]
    if crate::ring_toast::show(room_id, who) {
        return;
    }
    message(room_id, who, "is calling you");
}

/// The ring ended (answered, declined, given up): its notification goes too.
pub fn call_over(room_id: &str) {
    #[cfg(windows)]
    crate::ring_toast::hide(room_id);
    #[cfg(not(windows))]
    let _ = room_id;
}

#[cfg(windows)]
fn show(room_id: String, who: String, body: String) {
    use tauri_winrt_notification::{IconCrop, Toast};
    let mut t = Toast::new(AUMID).title(&who).text1(&body).sound(None);
    if let Some(icon) = icon_file() {
        t = t.icon(&icon, IconCrop::Square, "");
    }
    let t = t.on_activated(move |_| {
        open_chat(room_id.clone());
        Ok(())
    });
    if t.show().is_ok() {
        // the click is only heard while the toast lives in this process: keep it for the time it can sit in the
        // notification centre's recent list
        std::thread::sleep(std::time::Duration::from_secs(15 * 60));
    }
    drop(t);
}

#[cfg(not(windows))]
fn show(room_id: String, who: String, body: String) {
    let n = notify_rust::Notification::new()
        .appname("Hearth Live Messenger")
        .icon("hearth-live-messenger")
        .summary(&who)
        .body(&body)
        .action("default", "Open")
        .show();
    if let Ok(h) = n {
        h.wait_for_action(|a| {
            if a == "default" {
                open_chat(room_id.clone());
            }
        });
    }
}
