//! Keeps the screen on while a call is going, as on Android. Dropping the [`KeepAwake`] lets it sleep again, and so
//! does the end of the app, however it ends: every request here lasts only as long as its connection or thread.
//!
//! Windows has one call for it. Linux has no single way, so every one that is there is asked:
//! - Wayland's idle-inhibit protocol on the call window (sway, Hyprland, KDE, GNOME), which counts while it is visible.
//! - The desktop over D-Bus: org.freedesktop.ScreenSaver (KDE, GNOME, XFCE, hypridle), the GNOME session manager
//!   (GNOME, Cinnamon), org.freedesktop.PowerManagement (KDE, XFCE), the desktop portal, and logind's idle action.
//! - X11's screen saver extension (plain window managers).

use std::sync::mpsc;

pub struct KeepAwake {
    _until: mpsc::Sender<()>,
    #[cfg(target_os = "linux")]
    wayland: linux::Inhibitor,
}

impl KeepAwake {
    pub fn new() -> KeepAwake {
        let (tx, rx) = mpsc::channel::<()>();
        let _ = std::thread::Builder::new().name("keep-awake".into()).spawn(move || {
            #[cfg(target_os = "linux")]
            let _held = linux::ask();
            #[cfg(windows)]
            awake(true);
            let _ = rx.recv(); // until the sender is dropped
            #[cfg(windows)]
            awake(false);
        });
        KeepAwake {
            _until: tx,
            #[cfg(target_os = "linux")]
            wayland: Default::default(),
        }
    }

    /// Wayland ties the request to a window, which may only appear a moment after the call began: call this now and
    /// then until the call ends.
    pub fn attach(&mut self, window: &slint::Window) {
        #[cfg(target_os = "linux")]
        self.wayland.attach(window);
        #[cfg(not(target_os = "linux"))]
        let _ = window;
    }
}

/// Holds for the thread that asks, until it says otherwise or ends.
#[cfg(windows)]
fn awake(on: bool) {
    use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use slint::winit_030::winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
    use slint::winit_030::WinitWindowAccessor;
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::protocol::{wl_registry, wl_surface};
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
    use wayland_protocols::wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1 as manager, zwp_idle_inhibitor_v1 as inhibitor};
    use zbus::proxy::MethodFlags;
    use zbus::zvariant::OwnedFd;

    const APP: &str = "hearth-live-messenger";
    const WHY: &str = "In a call";

    /// What is held; each part ends when its connection closes.
    pub struct Held {
        _desktop: Option<Bus>,
        _logind: Option<OwnedFd>,
        _x11: Option<x11rb::rust_connection::RustConnection>,
    }

    pub fn ask() -> Held {
        let desktop = desktop();
        let (_logind, _x11) = (logind(), x11());
        log::info!("keep awake: {:?}, logind {}, x11 {}", desktop.as_ref().map(|d| &d.1), _logind.is_some(), _x11.is_some());
        Held { _desktop: desktop.map(|d| d.0), _logind, _x11 }
    }

    type Bus = zbus::blocking::Connection;

    fn desktop() -> Option<(Bus, Vec<&'static str>)> {
        let bus = Bus::session().ok()?;
        let mut held = Vec::new();
        for (name, path, iface) in [
            ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver"),
            ("org.freedesktop.PowerManagement", "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit"),
        ] {
            if inhibit::<_, u32>(&bus, name, path, iface, &(APP, WHY)) {
                held.push(name);
            }
        }
        // 4: no suspending, 8: no idling
        if inhibit::<_, u32>(&bus, "org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager", &(APP, 0u32, WHY, 4u32 | 8)) {
            held.push("org.gnome.SessionManager");
        }
        let options = std::collections::HashMap::from([("reason", zbus::zvariant::Value::from(WHY))]);
        if inhibit::<_, zbus::zvariant::OwnedObjectPath>(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Inhibit", &("", 4u32 | 8, options)) {
            held.push("portal");
        }
        Some((bus, held))
    }

    /// Never starts a service that is not running.
    fn inhibit<B: serde::Serialize + zbus::zvariant::DynamicType, R: serde::de::DeserializeOwned + zbus::zvariant::Type>(bus: &Bus, name: &'static str, path: &str, iface: &'static str, body: &B) -> bool {
        let call = || -> zbus::Result<bool> {
            let running: bool = bus.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &(name,))?.body().deserialize()?;
            if !running {
                return Ok(false);
            }
            let proxy = zbus::blocking::Proxy::new(bus, name, path, iface)?;
            proxy.call_with_flags::<_, _, R>("Inhibit", MethodFlags::NoAutoStart.into(), body)?;
            Ok(true)
        };
        call().unwrap_or_else(|e| {
            log::info!("keep awake: {name}: {e}");
            false
        })
    }

    fn logind() -> Option<OwnedFd> {
        let bus = Bus::system().ok()?;
        let reply = bus.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), "Inhibit", &("idle", "Hearth Live Messenger", WHY, "block")).ok()?;
        reply.body().deserialize().ok()
    }

    fn x11() -> Option<x11rb::rust_connection::RustConnection> {
        use x11rb::protocol::screensaver::ConnectionExt;
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let (conn, _) = x11rb::connect(None).ok()?;
        conn.screensaver_query_version(1, 1).ok()?.reply().ok()?;
        conn.screensaver_suspend(1).ok()?.check().ok()?;
        Some(conn)
    }

    // ---------------------------------------------------------------- Wayland

    struct Nothing;

    impl Dispatch<wl_registry::WlRegistry, wayland_client::globals::GlobalListContents> for Nothing {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &wayland_client::globals::GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<manager::ZwpIdleInhibitManagerV1, ()> for Nothing {
        fn event(_: &mut Self, _: &manager::ZwpIdleInhibitManagerV1, _: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }
    impl Dispatch<inhibitor::ZwpIdleInhibitorV1, ()> for Nothing {
        fn event(_: &mut Self, _: &inhibitor::ZwpIdleInhibitorV1, _: inhibitor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    }

    type Hold = (Connection, EventQueue<Nothing>, inhibitor::ZwpIdleInhibitorV1);

    #[derive(Default)]
    pub struct Inhibitor {
        hold: Option<Hold>,
        done: bool,
    }

    impl Inhibitor {
        pub fn attach(&mut self, window: &slint::Window) {
            if !self.done {
                if let Some(hold) = wayland(window) {
                    self.hold = hold;
                    self.done = true;
                }
            }
        }
    }

    impl Drop for Inhibitor {
        fn drop(&mut self) {
            if let Some((conn, _, i)) = self.hold.take() {
                i.destroy();
                let _ = conn.flush();
            }
        }
    }

    /// The protocol wants the window's own surface, so this borrows winit's connection.
    /// None: there is no window yet. Some(None): not Wayland, or a compositor without the protocol.
    fn wayland(window: &slint::Window) -> Option<Option<Hold>> {
        window.with_winit_window(|w| {
            if w.is_visible() == Some(false) {
                return None;
            }
            let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(s)) = (w.display_handle().ok()?.as_raw(), w.window_handle().ok()?.as_raw()) else { return Some(None) };
            Some(hold(d, s))
        })?
    }

    fn hold(d: WaylandDisplayHandle, s: WaylandWindowHandle) -> Option<Hold> {
        // SAFETY: winit's display lives as long as the app, and the surface is alive here (the handle was just given out).
        let (conn, surface) = unsafe {
            let conn = Connection::from_backend(Backend::from_foreign_display(d.display.as_ptr().cast()));
            let id = ObjectId::from_ptr(wl_surface::WlSurface::interface(), s.surface.as_ptr().cast()).ok()?;
            let surface = wl_surface::WlSurface::from_id(&conn, id).ok()?;
            (conn, surface)
        };
        let (globals, queue) = wayland_client::globals::registry_queue_init::<Nothing>(&conn).ok()?;
        let m: manager::ZwpIdleInhibitManagerV1 = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
        let i = m.create_inhibitor(&surface, &queue.handle(), ());
        m.destroy();
        conn.flush().ok()?;
        log::info!("keep awake: the call window holds the screen on");
        Some((conn, queue, i))
    }
}
