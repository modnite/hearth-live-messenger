//! Automatic Away: how long since the person last touched the keyboard or mouse, anywhere on the computer
//! (not just in Hearth), the way Messenger did it.
//!
//! The server shows an Available person as Away once every device of theirs reports `presence.idle`, and
//! as Available again when one stops. Busy, Away and Appear offline chosen by hand are left alone there.
//!
//! - Windows: GetLastInputInfo.
//! - Linux on Wayland: the compositor's ext-idle-notify protocol (KDE, GNOME 47+, sway, Hyprland, …), or
//!   GNOME's own IdleMonitor over D-Bus on older GNOME, and Cinnamon's.
//! - Linux on X11: the MIT-SCREEN-SAVER extension.
//!
//! Where none of these answer, Hearth never reports idle, so the person simply stays Available.

use std::time::Duration;

/// Idle for longer than this counts as away (che: over 20 minutes).
pub const IDLE_AFTER: Duration = Duration::from_secs(20 * 60);

/// Watches the computer's input. Cheap to ask; ask every few seconds.
pub struct IdleWatch {
    #[cfg(target_os = "linux")]
    linux: linux::Watch,
}

impl IdleWatch {
    pub fn new() -> Self {
        IdleWatch {
            #[cfg(target_os = "linux")]
            linux: linux::Watch::new(),
        }
    }

    /// True once nobody has used the keyboard or mouse for over IDLE_AFTER; None when this computer can't tell.
    pub fn is_idle(&mut self) -> Option<bool> {
        #[cfg(windows)]
        {
            return windows::idle_for().map(|d| d >= IDLE_AFTER);
        }
        #[cfg(target_os = "linux")]
        {
            return self.linux.is_idle();
        }
        #[allow(unreachable_code)]
        None
    }
}

#[cfg(windows)]
mod windows {
    use std::time::Duration;
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    pub fn idle_for() -> Option<Duration> {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: info is a valid LASTINPUTINFO with cbSize set, as the call requires.
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        // Both are milliseconds since boot in a u32 that wraps every 49.7 days.
        let now = unsafe { GetTickCount() };
        Some(Duration::from_millis(now.wrapping_sub(info.dwTime) as u64))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::IDLE_AFTER;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Arc;

    const UNKNOWN: u8 = 0;
    const ACTIVE: u8 = 1;
    const IDLE: u8 = 2;

    enum Source {
        /// The ext-idle-notify thread writes here.
        Wayland(Arc<AtomicU8>),
        /// GNOME's IdleMonitor, or Cinnamon's copy of it.
        Monitor(zbus::blocking::Connection, &'static str),
        X11(x11rb::rust_connection::RustConnection, u32),
        None,
    }

    pub struct Watch {
        source: Source,
    }

    impl Watch {
        pub fn new() -> Self {
            let source = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                wayland::start().map(Source::Wayland).or_else(monitor).unwrap_or(Source::None)
            } else {
                x11().or_else(monitor).unwrap_or(Source::None)
            };
            Watch { source }
        }

        pub fn is_idle(&mut self) -> Option<bool> {
            match &self.source {
                Source::Wayland(state) => match state.load(Ordering::Relaxed) {
                    IDLE => Some(true),
                    ACTIVE => Some(false),
                    _ => None,
                },
                Source::Monitor(conn, desktop) => Some(monitor_idle_ms(conn, desktop)? >= IDLE_AFTER.as_millis() as u64),
                Source::X11(conn, root) => {
                    use x11rb::protocol::screensaver::ConnectionExt;
                    let info = conn.screensaver_query_info(*root).ok()?.reply().ok()?;
                    Some(info.ms_since_user_input as u64 >= IDLE_AFTER.as_millis() as u64)
                }
                Source::None => None,
            }
        }
    }

    fn monitor() -> Option<Source> {
        let conn = zbus::blocking::Connection::session().ok()?;
        // Only keep it if the desktop answers.
        let desktop = ["gnome.Mutter", "cinnamon.Muffin"].into_iter().find(|d| monitor_idle_ms(&conn, d).is_some())?;
        Some(Source::Monitor(conn, desktop))
    }

    fn monitor_idle_ms(conn: &zbus::blocking::Connection, desktop: &str) -> Option<u64> {
        let name = format!("org.{desktop}.IdleMonitor");
        let path = format!("/org/{}/IdleMonitor/Core", desktop.replace('.', "/"));
        let reply = conn.call_method(Some(name.as_str()), path, Some(name.as_str()), "GetIdletime", &()).ok()?;
        reply.body().deserialize().ok()
    }

    fn x11() -> Option<Source> {
        use x11rb::connection::Connection;
        use x11rb::protocol::screensaver::ConnectionExt;
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        conn.screensaver_query_info(root).ok()?.reply().ok()?;
        Some(Source::X11(conn, root))
    }

    mod wayland {
        use super::{ACTIVE, IDLE, IDLE_AFTER, UNKNOWN};
        use std::sync::atomic::{AtomicU8, Ordering};
        use std::sync::Arc;
        use wayland_client::protocol::{wl_registry, wl_seat};
        use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
        use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1, ext_idle_notifier_v1};

        struct State {
            seat: Option<wl_seat::WlSeat>,
            notifier: Option<ext_idle_notifier_v1::ExtIdleNotifierV1>,
            out: Arc<AtomicU8>,
        }

        /// Ask the compositor to say when the seat has been idle for IDLE_AFTER, and when it is used again.
        pub fn start() -> Option<Arc<AtomicU8>> {
            let conn = Connection::connect_to_env().ok()?;
            let mut queue = conn.new_event_queue();
            let qh = queue.handle();
            let out = Arc::new(AtomicU8::new(UNKNOWN));
            let mut state = State { seat: None, notifier: None, out: out.clone() };
            conn.display().get_registry(&qh, ());
            queue.roundtrip(&mut state).ok()?;
            let (seat, notifier) = (state.seat.clone()?, state.notifier.clone()?);
            // like Windows: a playing video keeps the screen on, but nobody has to be there
            if notifier.version() >= 2 {
                notifier.get_input_idle_notification(IDLE_AFTER.as_millis() as u32, &seat, &qh, ());
            } else {
                notifier.get_idle_notification(IDLE_AFTER.as_millis() as u32, &seat, &qh, ());
            }
            queue.roundtrip(&mut state).ok()?;
            // Until the compositor says idled, the person is here.
            let _ = out.compare_exchange(UNKNOWN, ACTIVE, Ordering::Relaxed, Ordering::Relaxed);
            std::thread::Builder::new()
                .name("idle-watch".into())
                .spawn(move || {
                    let _keep = conn;
                    while queue.blocking_dispatch(&mut state).is_ok() {}
                    state.out.store(UNKNOWN, Ordering::Relaxed);
                })
                .ok()?;
            Some(out)
        }

        impl Dispatch<wl_registry::WlRegistry, ()> for State {
            fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
                if let wl_registry::Event::Global { name, interface, version } = event {
                    if interface == "wl_seat" && state.seat.is_none() {
                        state.seat = Some(registry.bind(name, version.min(1), qh, ()));
                    } else if interface == "ext_idle_notifier_v1" {
                        state.notifier = Some(registry.bind(name, version.min(2), qh, ()));
                    }
                }
            }
        }

        impl Dispatch<wl_seat::WlSeat, ()> for State {
            fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }

        impl Dispatch<ext_idle_notifier_v1::ExtIdleNotifierV1, ()> for State {
            fn event(_: &mut Self, _: &ext_idle_notifier_v1::ExtIdleNotifierV1, _: ext_idle_notifier_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }

        impl Dispatch<ext_idle_notification_v1::ExtIdleNotificationV1, ()> for State {
            fn event(state: &mut Self, _: &ext_idle_notification_v1::ExtIdleNotificationV1, event: ext_idle_notification_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                match event {
                    ext_idle_notification_v1::Event::Idled => state.out.store(IDLE, Ordering::Relaxed),
                    ext_idle_notification_v1::Event::Resumed => state.out.store(ACTIVE, Ordering::Relaxed),
                    _ => {}
                }
            }
        }
    }
}
