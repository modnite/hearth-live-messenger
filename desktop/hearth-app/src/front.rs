//! Bringing windows to the front, and one Hearth at a time.
//!
//! `raise` is what every "open X" path uses when X may already be open: show it, restore it if minimized and give it
//! the focus (on Windows winit gets past the foreground lock). `claim` keeps a single running Hearth: a second start
//! (the pinned taskbar icon, the Start menu, a desktop shortcut) asks the running one to bring its contact list
//! forward and quits. The installer asks it to quit the same way before it replaces the files.
use slint::winit_030::WinitWindowAccessor;
use slint::ComponentHandle;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::watch;

/// Shows and raises a chat, call, viewer or Settings window. On Windows each of these gets a taskbar button of its
/// own, so one click on it brings that window forward (grouped under the contact list's button, a click only
/// showed thumbnails).
pub fn raise<T: ComponentHandle + 'static>(t: &T) {
    #[cfg(windows)]
    {
        let _ = t.window().show();
        own_button(t.window());
    }
    raise_main(t);
}

/// Slint 1.19 drops a waiting repaint when `show()` is called on a window that is already up, and the window then
/// stays as it was until it is resized. Asking again after `show()` gets it painted.
pub fn redraw_after_show(w: &slint::Window) {
    w.request_redraw();
}

/// The contact list: it keeps the process's own taskbar identity, so it groups with the pinned Hearth icon.
pub fn raise_main<T: ComponentHandle + 'static>(t: &T) {
    #[cfg(target_os = "linux")]
    linux::raise(t);
    #[cfg(not(target_os = "linux"))]
    {
        let w = t.window();
        let _ = w.show();
        redraw_after_show(w);
        w.set_minimized(false);
        w.with_winit_window(|ww| {
            ww.set_minimized(false);
            ww.focus_window();
        });
    }
}

/// The desktop's proof that the person asked for the window opened or raised next (Linux; nothing elsewhere).
pub fn give_token(_token: Option<String>) {
    #[cfg(target_os = "linux")]
    linux::give_token(_token);
}

/// An incoming call's window: above every other window and in the middle of the screen, with its taskbar button
/// flashing. It doesn't ask for the keyboard, so typing in another app isn't interrupted on Windows. Wayland leaves the place and the
/// order of windows to the desktop; there the call notification is what always shows.
pub fn call_attention<C: slint::ComponentHandle + 'static>(c: &C) {
    if !attention(c.window()) {
        // the window is made on the next turn of the event loop
        let weak = c.as_weak();
        slint::Timer::single_shot(Duration::from_millis(50), move || {
            if let Some(c) = weak.upgrade() {
                attention(c.window());
            }
        });
    }
}

fn attention(w: &slint::Window) -> bool {
    use slint::winit_030::winit::{dpi::PhysicalPosition, window::{UserAttentionType, WindowLevel}};
    #[cfg(windows)]
    own_button(w);
    w.with_winit_window(|ww| {
        if let Some(m) = ww.current_monitor().or_else(|| ww.primary_monitor()) {
            let (at, size, win) = (m.position(), m.size(), ww.outer_size());
            ww.set_outer_position(PhysicalPosition::new(
                at.x + (size.width as i32 - win.width as i32) / 2,
                at.y + (size.height as i32 - win.height as i32) / 2,
            ));
        }
        ww.set_window_level(WindowLevel::AlwaysOnTop);
        ww.request_user_attention(Some(UserAttentionType::Critical));
    })
    .is_some()
}

/// Whether the app's windows are Wayland windows (winit's own rule). Those can't ask to stay above the others.
pub fn wayland() -> bool {
    cfg!(target_os = "linux") && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()))
}

/// Keeps a call window that was just opened above the others, when that is switched on. X11 forgets the wish when it
/// comes before the window manager has the window, so it is said again once the window is up.
pub fn keep_call_on_top(c: &crate::CallWindow) {
    use slint::winit_030::winit::window::WindowLevel;
    for ms in [150, 1000] {
        let weak = c.as_weak();
        slint::Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(c) = weak.upgrade().filter(|c| c.get_on_top() && c.get_can_stay_on_top()) {
                c.window().with_winit_window(|ww| ww.set_window_level(WindowLevel::AlwaysOnTop));
            }
        });
    }
}

/// Gives the window its own AppUserModelID, which takes it out of the contact list's taskbar group.
#[cfg(windows)]
fn own_button(w: &slint::Window) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_PreventPinning};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    w.with_winit_window(|ww| {
        let Ok(h) = ww.window_handle() else { return };
        let RawWindowHandle::Win32(h) = h.as_raw() else { return };
        let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
        let id = format!("Hearth.LiveMessenger.Window.{:x}", h.hwnd.get());
        let r: windows::core::Result<()> = (|| unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)?;
            let cur = store.GetValue(&PKEY_AppUserModel_ID)?;
            if cur.to_string() == id {
                return Ok(());
            }
            store.SetValue(&PKEY_AppUserModel_PreventPinning, &PROPVARIANT::from(true))?;
            store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(id.as_str()))?;
            store.Commit()
        })();
        if let Err(e) = r {
            log::warn!("taskbar button: {e}");
        }
    });
}

fn port_file() -> std::path::PathBuf {
    hearth_core::store::data_dir().join("instance.port")
}

/// What the app menu or dock gave this start to come forward with.
#[cfg(target_os = "linux")]
fn start_token() -> Option<String> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let var = if wayland { "XDG_ACTIVATION_TOKEN" } else { "DESKTOP_STARTUP_ID" };
    std::env::var(var).ok().filter(|t| !t.is_empty() && !t.contains('\n'))
}

/// True when this is the only Hearth running. Otherwise the running one was asked to come forward.
pub fn claim() -> bool {
    if let Some(port) = std::fs::read_to_string(port_file()).ok().and_then(|s| s.trim().parse::<u16>().ok()) {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
            // let the running Hearth take the foreground (Windows only lets the process the person started do that)
            #[cfg(windows)]
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
            }
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            #[allow(unused_mut)]
            let mut ask = String::from("show\n");
            // in one piece with "show": an older running copy reads the first line and answers it
            #[cfg(target_os = "linux")]
            if let Some(t) = start_token() {
                ask += &format!("token {t}\n");
            }
            if s.write_all(ask.as_bytes()).is_ok() {
                let mut line = String::new();
                if BufReader::new(&s).read_line(&mut line).is_ok() && line.trim() == "hearth" {
                    return false;
                }
            }
        }
    }
    let Ok(l) = TcpListener::bind(("127.0.0.1", 0)) else { return true };
    let Ok(addr) = l.local_addr() else { return true };
    let _ = std::fs::create_dir_all(hearth_core::store::data_dir());
    let _ = std::fs::write(port_file(), addr.port().to_string());
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            let mut r = BufReader::new(&s);
            if r.read_line(&mut line).is_err() {
                continue;
            }
            // came along with the first line, or not at all
            let token = std::str::from_utf8(r.buffer()).ok().and_then(|t| t.trim().strip_prefix("token ")).map(str::to_string);
            match line.trim() {
                "show" => {
                    let _ = s.write_all(b"hearth\n");
                    crate::app::ui(move |app| {
                        give_token(token);
                        app.show_main()
                    });
                }
                // the installer, before it replaces the files
                "quit" => {
                    let _ = s.write_all(b"hearth\n");
                    crate::app::ui(|app| app.exit());
                }
                _ => {}
            }
        }
    });
    true
}
