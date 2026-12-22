//! Linux: a window that is already open only comes forward when the desktop is told a person asked for it.
//!
//! - Wayland: that takes an activation token (xdg-activation). It comes with whatever was clicked: a toast, the app
//!   menu entry of a second start, or one of our own windows, where we ask for one with the click's serial. winit
//!   only uses tokens for windows it is creating, so for open ones they go to the compositor over the same connection. Where
//!   there is no token (a tray click) or the desktop turns it down, the window is closed and opened again: a new
//!   window does come forward, and nothing else brings back a minimized one.
//! - X11: _NET_ACTIVE_WINDOW sent as a direct request of the person; as an ordinary request (winit's) window managers
//!   with focus stealing prevention only flash the taskbar.
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::platform::startup_notify::set_activation_token_env;
use slint::winit_030::winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use slint::winit_030::winit::window::{ActivationToken, Window, WindowId};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::sync::Weak;
use std::time::{Duration, Instant};

thread_local! {
    /// A token that came with the click being handled; good for one window.
    static GIVEN: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
    /// The window that got the keyboard focus last (it may have lost it since).
    static LAST: RefCell<Option<(Weak<Window>, WindowId, Instant)>> = const { RefCell::new(None) };
    static WL: RefCell<Option<wl::Conn>> = const { RefCell::new(None) };
    static WL_TRIED: Cell<bool> = const { Cell::new(false) };
}

pub fn give_token(token: Option<String>) {
    GIVEN.with(|g| *g.borrow_mut() = token.filter(|t| !t.is_empty()).map(|t| (t, Instant::now())));
}

fn take_token() -> Option<String> {
    GIVEN.with(|g| g.borrow_mut().take()).filter(|(_, at)| at.elapsed() < Duration::from_secs(10)).map(|(t, _)| t)
}

/// Keeps track of which window has the focus and of the clicks a token can be asked with.
pub fn watch(w: &slint::Window) {
    w.on_winit_window_event(|w, e| {
        if let WindowEvent::Focused(true) = e {
            use futures::FutureExt;
            if let Some(Ok(ww)) = w.winit_window().now_or_never() {
                LAST.with(|l| *l.borrow_mut() = Some((std::sync::Arc::downgrade(&ww), ww.id(), Instant::now())));
            }
        }
        if !WL_TRIED.with(|t| t.replace(true)) {
            WL.with(|c| *c.borrow_mut() = w.with_winit_window(wl::Conn::new).flatten());
        }
        WL.with(|c| {
            if let Some(c) = c.borrow_mut().as_mut() {
                c.read();
            }
        });
        EventResult::Propagate
    });
}

/// A token for another window, asked for by the one the person is using.
fn own_token() -> Option<String> {
    let from = LAST.with(|l| l.borrow().as_ref().and_then(|(w, ..)| w.upgrade())).filter(|w| w.has_focus())?;
    WL.with(|c| c.borrow_mut().as_mut()?.token(wl::surface_ptr(&from)?))
}

fn activate(w: &slint::Window, token: String) -> bool {
    let Some(Some(surface)) = w.with_winit_window(wl::surface_ptr) else { return false };
    WL.with(|c| c.borrow_mut().as_mut().is_some_and(|c| c.activate(surface, token)))
}

pub fn raise<T: ComponentHandle + 'static>(t: &T) {
    let w = t.window();
    watch(w);
    let shown = w.is_visible() && w.has_winit_window();
    // Slint creates windows with the token it finds in the environment (and clears it there)
    if !w.has_winit_window() {
        if let Some(t) = take_token().or_else(own_token) {
            set_activation_token_env(ActivationToken::from_raw(t));
        }
    }
    let _ = w.show();
    super::redraw_after_show(w);
    w.set_minimized(false);
    let asked = Instant::now();
    let weak = t.as_weak();
    match w.with_winit_window(|ww| ww.window_handle().map(|h| h.as_raw())) {
        Some(Ok(RawWindowHandle::Wayland(_))) if shown => {
            if w.with_winit_window(|ww| ww.has_focus()) == Some(true) {
                give_token(None);
                return;
            }
            let sent = take_token().or_else(own_token).is_some_and(|t| activate(w, t));
            if !sent {
                reopen(w);
                return;
            }
            slint::Timer::single_shot(Duration::from_millis(400), move || {
                let Some(t) = weak.upgrade() else { return };
                let w = t.window();
                if w.is_visible() && !focused_since(w, asked) {
                    reopen(w);
                }
            });
        }
        // a new Wayland window: it was created with the token
        Some(Ok(RawWindowHandle::Wayland(_))) => {}
        Some(_) => {
            let token = take_token();
            if shown {
                x11_front(w, token.as_deref(), false);
            }
            // just mapped: the window manager has to have it first. Already open: some (openbox) leave a window on
            // another workspace alone until asked to go there.
            slint::Timer::single_shot(Duration::from_millis(if shown { 300 } else { 150 }), move || {
                let Some(t) = weak.upgrade() else { return };
                if t.window().is_visible() && !focused_since(t.window(), asked) {
                    x11_front(t.window(), token.as_deref(), shown);
                }
            });
        }
        // about to be created, and takes the token along
        None => {}
    }
}

fn reopen(w: &slint::Window) {
    let _ = w.hide();
    let _ = w.show();
}

fn focused_since(w: &slint::Window, asked: Instant) -> bool {
    w.with_winit_window(|ww| {
        ww.has_focus() || LAST.with(|l| l.borrow().as_ref().is_some_and(|(_, id, at)| *id == ww.id() && *at >= asked))
    })
    .unwrap_or(false)
}

fn x11_front(w: &slint::Window, token: Option<&str>, go_there: bool) {
    let id = w.with_winit_window(|ww| match ww.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => Some(h.window as u32),
        Ok(RawWindowHandle::Xcb(h)) => Some(h.window.get()),
        _ => None,
    });
    let Some(Some(id)) = id else { return };
    if let Err(e) = x11_activate(id, token, go_there) {
        log::debug!("bring forward: {e}");
        w.with_winit_window(|ww| ww.focus_window());
    }
}

fn x11_activate(window: u32, token: Option<&str>, go_there: bool) -> anyhow::Result<()> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let active = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
    let supported = conn.intern_atom(false, b"_NET_SUPPORTED")?.reply()?.atom;
    let known = conn.get_property(false, root, supported, AtomEnum::ATOM, 0, 1024)?.reply()?;
    anyhow::ensure!(known.value32().is_some_and(|mut v| v.any(|a| a == active)), "no _NET_ACTIVE_WINDOW");
    let to_root = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    if go_there {
        let on = conn.intern_atom(false, b"_NET_WM_DESKTOP")?.reply()?.atom;
        let current = conn.intern_atom(false, b"_NET_CURRENT_DESKTOP")?.reply()?.atom;
        let on = conn.get_property(false, window, on, AtomEnum::CARDINAL, 0, 1)?.reply()?.value32().and_then(|mut v| v.next());
        const ALL: u32 = u32::MAX;
        if let Some(on) = on.filter(|d| *d != ALL) {
            conn.send_event(false, root, to_root, ClientMessageEvent::new(32, root, current, [on, x11rb::CURRENT_TIME, 0, 0, 0]))?;
        }
    }
    // 2: the person asked, through a tray, a toast or a click in Hearth
    let e = ClientMessageEvent::new(32, window, active, [2u32, x11rb::CURRENT_TIME, 0, 0, 0]);
    conn.send_event(false, root, to_root, e)?;
    if let Some(t) = token {
        // the start is over: no busy cursor until it times out
        let begin = conn.intern_atom(false, b"_NET_STARTUP_INFO_BEGIN")?.reply()?.atom;
        let more = conn.intern_atom(false, b"_NET_STARTUP_INFO")?.reply()?.atom;
        let text = format!("remove: ID=\"{}\"\0", t.replace('\\', "\\\\").replace('"', "\\\""));
        for (i, part) in text.as_bytes().chunks(20).enumerate() {
            let mut data = [0u8; 20];
            data[..part.len()].copy_from_slice(part);
            let e = ClientMessageEvent::new(8, window, if i == 0 { begin } else { more }, data);
            conn.send_event(false, root, EventMask::PROPERTY_CHANGE, e)?;
        }
    }
    // answered, so everything above has arrived
    conn.get_input_focus()?.reply()?;
    Ok(())
}

/// xdg-activation on winit's own Wayland connection (its surfaces mean nothing on another one).
mod wl {
    use super::*;
    use std::ffi::c_void;
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_surface::WlSurface, wl_touch};
    use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
    use wayland_protocols::xdg::activation::v1::client::{xdg_activation_token_v1, xdg_activation_v1};

    pub struct Conn {
        conn: Connection,
        queue: EventQueue<State>,
        state: State,
    }

    #[derive(Default)]
    struct State {
        activation: Option<xdg_activation_v1::XdgActivationV1>,
        seat: Option<wl_seat::WlSeat>,
        keyboard: Option<wl_keyboard::WlKeyboard>,
        pointer: Option<wl_pointer::WlPointer>,
        touch: Option<wl_touch::WlTouch>,
        /// The last key, button or touch (or the focus arriving): proof that the person is using our window.
        serial: Option<u32>,
        token: Option<String>,
    }

    pub fn surface_ptr(w: &Window) -> Option<*mut c_void> {
        match w.window_handle().ok()?.as_raw() {
            RawWindowHandle::Wayland(h) => Some(h.surface.as_ptr()),
            _ => None,
        }
    }

    impl Conn {
        /// None on X11, or when the compositor has no xdg-activation.
        pub fn new(w: &Window) -> Option<Conn> {
            let RawDisplayHandle::Wayland(d) = w.display_handle().ok()?.as_raw() else { return None };
            // SAFETY: winit's wl_display, which lives as long as the event loop; everything here runs on its thread.
            let conn = Connection::from_backend(unsafe { Backend::from_foreign_display(d.display.as_ptr().cast()) });
            let mut queue = conn.new_event_queue();
            conn.display().get_registry(&queue.handle(), ());
            let mut state = State::default();
            // the globals, then what the seat has, then the keyboard's current focus
            for _ in 0..3 {
                queue.roundtrip(&mut state).ok()?;
            }
            state.activation.as_ref()?;
            Some(Conn { conn, queue, state })
        }

        pub fn read(&mut self) {
            let _ = self.queue.dispatch_pending(&mut self.state);
        }

        fn surface(&self, ptr: *mut c_void) -> Option<WlSurface> {
            // SAFETY: the caller took it from a live winit window.
            let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), ptr.cast()) }.ok()?;
            WlSurface::from_id(&self.conn, id).ok()
        }

        pub fn token(&mut self, from: *mut c_void) -> Option<String> {
            self.read();
            let (surface, serial) = (self.surface(from)?, self.state.serial?);
            let t = self.state.activation.as_ref()?.get_activation_token(&self.queue.handle(), ());
            t.set_serial(serial, self.state.seat.as_ref()?);
            t.set_surface(&surface);
            t.set_app_id(crate::tray::APP_ID.into());
            t.commit();
            self.state.token = None;
            let _ = self.queue.roundtrip(&mut self.state);
            t.destroy();
            self.state.token.take()
        }

        pub fn activate(&mut self, surface: *mut c_void, token: String) -> bool {
            let (Some(s), Some(a)) = (self.surface(surface), &self.state.activation) else { return false };
            a.activate(token, &s);
            self.conn.flush().is_ok()
        }
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for State {
        fn event(state: &mut Self, registry: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            if let wl_registry::Event::Global { name, interface, .. } = e {
                if interface == "wl_seat" && state.seat.is_none() {
                    state.seat = Some(registry.bind(name, 1, qh, ()));
                } else if interface == "xdg_activation_v1" {
                    state.activation = Some(registry.bind(name, 1, qh, ()));
                }
            }
        }
    }

    impl Dispatch<wl_seat::WlSeat, ()> for State {
        fn event(state: &mut Self, seat: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = e else { return };
            if has.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if has.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if has.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                state.touch = Some(seat.get_touch(qh, ()));
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
        fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            use wl_keyboard::{Event, KeyState};
            match e {
                Event::Enter { serial, .. } => state.serial = Some(serial),
                Event::Key { serial, state: WEnum::Value(KeyState::Pressed), .. } => state.serial = Some(serial),
                _ => {}
            }
        }
    }

    impl Dispatch<wl_pointer::WlPointer, ()> for State {
        fn event(state: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let wl_pointer::Event::Button { serial, state: WEnum::Value(wl_pointer::ButtonState::Pressed), .. } = e {
                state.serial = Some(serial);
            }
        }
    }

    impl Dispatch<wl_touch::WlTouch, ()> for State {
        fn event(state: &mut Self, _: &wl_touch::WlTouch, e: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let wl_touch::Event::Down { serial, .. } = e {
                state.serial = Some(serial);
            }
        }
    }

    impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for State {
        fn event(state: &mut Self, _: &xdg_activation_token_v1::XdgActivationTokenV1, e: xdg_activation_token_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            if let xdg_activation_token_v1::Event::Done { token } = e {
                state.token = Some(token);
            }
        }
    }

    delegate_noop!(State: ignore xdg_activation_v1::XdgActivationV1);
}
