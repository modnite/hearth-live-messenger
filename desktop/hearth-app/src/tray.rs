//! The tray icon (Slint's SystemTrayIcon: the Windows notification area, a StatusNotifierItem on Linux) with
//! Open, status, Options, Sign out and Exit. Closing the contact list keeps Hearth running there when "Keep running"
//! is on and a tray is showing. Also the window icon for the taskbar, and on Linux the app entry the desktop uses.
use crate::app::ui;
use std::sync::atomic::{AtomicBool, Ordering};

static VISIBLE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static TRAY: std::cell::RefCell<Option<crate::HearthTray>> = const { std::cell::RefCell::new(None) };
}

/// A tray icon is showing, so hiding the contact list doesn't lose the app.
pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

pub const ICON_256: &[u8] = include_bytes!("../ui/icons/hearth-256.png");

/// The Hearth mark as RGBA at the given size.
pub fn rgba(size: u32) -> (Vec<u8>, u32, u32) {
    match image::load_from_memory(ICON_256) {
        Ok(img) => {
            let img = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
            (img.into_raw(), size, size)
        }
        Err(_) => (vec![0; (size * size * 4) as usize], size, size),
    }
}

/// The window/taskbar icon for winit.
pub fn winit_icon() -> Option<slint::winit_030::winit::window::Icon> {
    let (px, w, h) = rgba(64);
    slint::winit_030::winit::window::Icon::from_rgba(px, w, h).ok()
}

/// Starts the tray icon; call on the UI thread.
pub fn start() {
    #[cfg(target_os = "linux")]
    install_desktop_entry();
    use slint::ComponentHandle;
    let t = match crate::HearthTray::new() {
        Ok(t) => t,
        Err(e) => {
            log::warn!("tray: {e}");
            return;
        }
    };
    t.on_act(|what| {
        let what = what.to_string();
        ui(move |app| match what.as_str() {
            "open" => app.show_main(),
            "options" => crate::options::open(app, ""),
            "signout" => app.tray_sign_out(),
            "exit" => app.exit(),
            s => {
                if let Some(st) = s.strip_prefix("status:") {
                    app.tray_status(st);
                }
            }
        });
    });
    if let Err(e) = t.show() {
        log::warn!("tray: {e}");
        return;
    }
    TRAY.with(|x| *x.borrow_mut() = Some(t));
    VISIBLE.store(host_present(), Ordering::Relaxed);
}

pub fn stop() {
    TRAY.with(|x| x.borrow_mut().take());
    VISIBLE.store(false, Ordering::Relaxed);
}

/// Windows always has a notification area. On Linux the desktop must run a StatusNotifierItem host
/// (KDE, Cinnamon, XFCE, GNOME with the AppIndicator extension), or the icon would be nowhere.
#[cfg(target_os = "linux")]
fn host_present() -> bool {
    let check = || -> zbus::Result<bool> {
        let c = zbus::blocking::Connection::session()?;
        let reply = c.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &("org.kde.StatusNotifierWatcher",),
        )?;
        reply.body().deserialize::<bool>()
    };
    check().unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
fn host_present() -> bool {
    true
}

/// The app entry and icon the desktop uses for the taskbar/dock and app menu (kept up to date with where this copy runs).
#[cfg(target_os = "linux")]
fn install_desktop_entry() {
    // an AppImage runs from a new mount each time: point the entry at the AppImage file itself
    let exe = match std::env::var_os("APPIMAGE") {
        Some(p) => std::path::PathBuf::from(p),
        None => match std::env::current_exe() {
            Ok(p) => p,
            Err(_) => return,
        },
    };
    // installed from the Arch package: the package ships the entry and icon
    if exe.starts_with("/usr") {
        return;
    }
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
    let share = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let icon_dir = share.join("icons/hicolor/256x256/apps");
    let icon = icon_dir.join("hearth-live-messenger.png");
    if std::fs::read(&icon).ok().as_deref() != Some(ICON_256) {
        let _ = std::fs::create_dir_all(&icon_dir);
        let _ = std::fs::write(&icon, ICON_256);
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Hearth Live Messenger\nExec=\"{}\" %U\nIcon=hearth-live-messenger\nStartupWMClass=hearth-live-messenger\nCategories=Network;InstantMessaging;Chat;\nTerminal=false\n",
        exe.display()
    );
    let apps = share.join("applications");
    let file = apps.join("hearth-live-messenger.desktop");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(entry.as_str()) {
        let _ = std::fs::create_dir_all(&apps);
        let _ = std::fs::write(&file, entry);
    }
}
