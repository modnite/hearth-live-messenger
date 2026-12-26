//! The tray icon (Slint's SystemTrayIcon: the Windows notification area, a StatusNotifierItem on Linux) with
//! Open, status, Options, Sign out and Exit. Closing the contact list keeps Hearth running there when "Keep running"
//! is on and a tray is showing. Also the window icon for the taskbar, and on Linux the app entry the desktop uses.
use crate::app::ui;
use std::sync::atomic::{AtomicBool, Ordering};

static VISIBLE: AtomicBool = AtomicBool::new(false);
/// The app is in one of its dark themes, so its icons are the dark ones.
static DARK: AtomicBool = AtomicBool::new(false);

/// Hearth's name to Linux desktops: its app entry, its icon and its windows all go by it.
#[cfg(target_os = "linux")]
pub const APP_ID: &str = "hearth-live-messenger";

thread_local! {
    static TRAY: std::cell::RefCell<Option<crate::HearthTray>> = const { std::cell::RefCell::new(None) };
}

/// A tray icon is showing, so hiding the contact list doesn't lose the app.
pub fn visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

pub const ICON_256: &[u8] = include_bytes!("../ui/icons/hearth-256.png");
const ICON_256_DARK: &[u8] = include_bytes!("../ui/icons/hearth-256-dark.png");

pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// The icon that goes with the theme.
pub fn icon_now() -> &'static [u8] {
    if dark() { ICON_256_DARK } else { ICON_256 }
}

/// The theme changed: the tray takes the icon that goes with it, and so does every window opened from now on.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
    TRAY.with(|x| {
        if let Some(t) = x.borrow().as_ref() {
            t.set_dark(dark);
        }
    });
}

/// Gives an open window's taskbar button the icon of the theme. Slint only changes the small one in its title bar.
#[cfg(windows)]
pub fn dress(w: &slint::Window) {
    use slint::winit_030::{winit::platform::windows::WindowExtWindows, WinitWindowAccessor};
    w.with_winit_window(|x| x.set_taskbar_icon(winit_icon()));
}
#[cfg(not(windows))]
pub fn dress(_: &slint::Window) {}

/// The Hearth mark as RGBA at the given size.
pub fn rgba(size: u32) -> (Vec<u8>, u32, u32) {
    match image::load_from_memory(icon_now()) {
        Ok(img) => {
            let img = img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
            (img.into_raw(), size, size)
        }
        Err(_) => (vec![0; (size * size * 4) as usize], size, size),
    }
}

/// The window/taskbar icon for winit.
pub fn winit_icon() -> Option<slint::winit_030::winit::window::Icon> {
    use slint::winit_030::winit::window::Icon;
    static ICONS: [std::sync::OnceLock<Option<Icon>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    ICONS[dark() as usize]
        .get_or_init(|| {
            let (px, w, h) = rgba(64);
            Icon::from_rgba(px, w, h).ok()
        })
        .clone()
}

/// Starts the tray icon; call on the UI thread.
pub fn start() {
    #[cfg(target_os = "linux")]
    {
        // not in the way of the first window: this writes files and talks to the desktop
        let _ = std::thread::Builder::new().name("tray-host".into()).spawn(|| {
            install_desktop_entry();
            if let Err(e) = host::follow() {
                log::warn!("tray: {e}");
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    show();
}

fn show() {
    use slint::ComponentHandle;
    let t = match crate::HearthTray::new() {
        Ok(t) => t,
        Err(e) => {
            log::warn!("tray: {e}");
            return;
        }
    };
    t.set_dark(dark());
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
    VISIBLE.store(true, Ordering::Relaxed);
}

pub fn stop() {
    TRAY.with(|x| x.borrow_mut().take());
    VISIBLE.store(false, Ordering::Relaxed);
}

/// Windows always has a notification area. On Linux the desktop must run a StatusNotifierItem host
/// (KDE, Cinnamon, XFCE, waybar, GNOME with the AppIndicator extension), or the icon would be nowhere. The panel can
/// come up after Hearth does (at login) and can go away and come back (a panel restart), so the icon follows it.
#[cfg(target_os = "linux")]
mod host {
    use crate::app::ui;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;
    use zbus::blocking::{Connection, MessageIterator};

    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    /// Counts the changes, so a late check knows whether the panel came back meanwhile.
    static CHANGES: AtomicU32 = AtomicU32::new(0);

    pub fn follow() -> zbus::Result<()> {
        let conn = Connection::session()?;
        let signal = || zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
        let bus = zbus::blocking::fdo::DBusProxy::new(&conn)?;
        bus.add_match_rule(signal().interface("org.freedesktop.DBus")?.member("NameOwnerChanged")?.arg(0, WATCHER)?.build())?;
        // hosts coming and going at a watcher that stays (KDE's runs apart from the panel)
        bus.add_match_rule(signal().interface(WATCHER)?.build())?;
        let heard = MessageIterator::from(&conn);
        let mut here = present(&conn);
        if here {
            ui(|_| super::show());
        }
        for m in heard.flatten() {
            if m.message_type() != zbus::message::Type::Signal || present(&conn) == here {
                continue;
            }
            here = !here;
            let change = CHANGES.fetch_add(1, Ordering::Relaxed) + 1;
            if here {
                ui(|_| super::show());
                continue;
            }
            ui(|_| super::stop());
            // gone for good, with the contact list closed: nothing would lead back to Hearth
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(15));
                if CHANGES.load(Ordering::Relaxed) == change {
                    ui(|app| {
                        let _ = slint::ComponentHandle::show(&app.main);
                    });
                }
            });
        }
        Ok(())
    }

    fn present(c: &Connection) -> bool {
        let ask = || -> zbus::Result<bool> {
            let of = (WATCHER, "IsStatusNotifierHostRegistered");
            let r = c.call_method(Some(WATCHER), "/StatusNotifierWatcher", Some("org.freedesktop.DBus.Properties"), "Get", &of)?;
            let v: zbus::zvariant::OwnedValue = r.body().deserialize()?;
            Ok(bool::try_from(v)?)
        };
        ask().unwrap_or(false)
    }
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
    let Some(share) = data_home() else { return };
    let icon = icon_file(&share);
    if std::fs::read(&icon).ok().as_deref() != Some(ICON_256) {
        let _ = icon.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&icon, ICON_256);
        // desktops look at the theme folder's own time to see that there is a new icon
        if let Ok(d) = std::fs::File::open(share.join("icons/hicolor")) {
            let _ = d.set_modified(std::time::SystemTime::now());
        }
    }
    let entry = desktop_entry(&exe.to_string_lossy());
    let apps = share.join("applications");
    let file = apps.join(format!("{APP_ID}.desktop"));
    if std::fs::read_to_string(&file).ok().as_deref() != Some(entry.as_str()) {
        let _ = std::fs::create_dir_all(&apps);
        let _ = std::fs::write(&file, entry);
    }
}

#[cfg(target_os = "linux")]
fn data_home() -> Option<std::path::PathBuf> {
    let set = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    set.or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
}

#[cfg(target_os = "linux")]
fn icon_file(share: &std::path::Path) -> std::path::PathBuf {
    share.join(format!("icons/hicolor/256x256/apps/{APP_ID}.png"))
}

/// The icon a toast names: the file this copy installed (a desktop that is already running may not find a new name
/// yet), else the package's icon by name.
#[cfg(target_os = "linux")]
pub fn icon_for_toasts() -> String {
    match data_home().map(|s| icon_file(&s)).filter(|p| p.is_file()) {
        Some(p) => p.to_string_lossy().into_owned(),
        None => APP_ID.into(),
    }
}

/// The same entry as packaging/linux/hearth-live-messenger.desktop, for this copy's path.
#[cfg(target_os = "linux")]
fn desktop_entry(exe: &str) -> String {
    // quoted for Exec, then once more as a string value (backslashes double), then % for its own codes
    let quoted: String = exe.chars().flat_map(|c| matches!(c, '"' | '`' | '$' | '\\').then_some('\\').into_iter().chain([c])).collect();
    let exec = quoted.replace('\\', "\\\\").replace('%', "%%");
    format!(
        "[Desktop Entry]\nType=Application\nName=Hearth Live Messenger\nExec=\"{exec}\" %U\nIcon={APP_ID}\nStartupWMClass={APP_ID}\nStartupNotify=true\nCategories=Network;InstantMessaging;Chat;\nTerminal=false\n"
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn any_path_survives_the_entry() {
        let e = super::desktop_entry(r#"/home/a b/50% $x`"\y.AppImage"#);
        assert!(e.contains(r#"Exec="/home/a b/50%% \\$x\\`\\"\\\\y.AppImage" %U"#), "{e}");
    }
}
