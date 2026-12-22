//! The clipboard: copied text goes out through Slint's own clipboard, which keeps serving it; pictures and formatted text
//! come in through the platform clipboard crate, and on Wayland from the compositor (that crate would ask XWayland, which
//! hands nothing to a Wayland window, or is not there at all). Files dragged onto a chat arrive the same way.

/// Text copied from a page or a document, with its bullets, bold and links kept as message formatting; `None` when it has none.
pub fn formatted() -> Option<String> {
    #[cfg(target_os = "linux")]
    if let Some(offer) = wayland::selection() {
        return hearth_core::format::from_html(&text(offer.read(offer.first(&["text/html"])?)?));
    }
    let html = arboard::Clipboard::new().ok()?.get().html().ok()?;
    hearth_core::format::from_html(&html)
}

/// A copied picture as PNG, when there is one and no text with it (a page or a document often copies both).
pub fn picture() -> Option<Vec<u8>> {
    #[cfg(target_os = "linux")]
    if let Some(offer) = wayland::selection() {
        let kind = offer.first(&["image/png", "image/jpeg", "image/webp", "image/gif"])?;
        if let Some(plain) = offer.first(&["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]) {
            if !text(offer.read(plain)?).trim().is_empty() {
                return None;
            }
        }
        let bytes = offer.read(kind)?;
        if kind == "image/png" {
            return bytes.starts_with(b"\x89PNG").then_some(bytes);
        }
        let p = image::load_from_memory(&bytes).ok()?.to_rgba8();
        return png(&p, p.width(), p.height());
    }
    let mut c = arboard::Clipboard::new().ok()?;
    if c.get_text().is_ok_and(|t| !t.trim().is_empty()) {
        return None;
    }
    let p = c.get_image().ok()?;
    png(&p.bytes, p.width as u32, p.height as u32)
}

fn png(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = vec![];
    image::codecs::png::PngEncoder::new(&mut out).write_image(rgba, w, h, image::ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

pub fn set_text(_window: &slint::Window, text: &str) {
    // A clipboard opened just for this would take the text away with it on Linux, where the owner has to keep serving it.
    #[cfg(target_os = "linux")]
    slint::private_unstable_api::re_exports::WindowInner::from_pub(_window)
        .context()
        .platform()
        .set_clipboard_text(text, slint::platform::Clipboard::DefaultClipboard);
    #[cfg(not(target_os = "linux"))]
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(text.to_string());
    }
}

/// Text as programs hand it over: UTF-8, or UTF-16 with a byte order mark (Firefox's HTML).
#[cfg(target_os = "linux")]
fn text(b: Vec<u8>) -> String {
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    match b.get(..2) {
        Some([0xff, 0xfe]) => wide(u16::from_le_bytes),
        Some([0xfe, 0xff]) => wide(u16::from_be_bytes),
        _ => String::from_utf8_lossy(&b).trim_end_matches('\0').to_string(),
    }
}

/// Reads what other programs copied or drag over the app over the app's own Wayland connection, with the core protocol every compositor has.
#[cfg(target_os = "linux")]
pub mod wayland {
    use parking_lot::Mutex;
    use slint::winit_030::winit::event_loop::ActiveEventLoop;
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::winit::event::WindowEvent;
    use slint::winit_030::winit::window::{Window, WindowId};
    use slint::winit_030::{CustomApplicationHandler, EventResult};
    use std::io::Read;
    use std::os::fd::AsFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use wayland_client::backend::Backend;
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_data_device, wl_data_device_manager, wl_data_offer, wl_registry, wl_seat};
    use wayland_client::protocol::wl_data_device_manager::DndAction;
    use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};

    /// A program that does not hand over what it offered is given up after this long.
    const WAIT: std::time::Duration = std::time::Duration::from_secs(3);

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    /// What the second listener is made with.
    static LATE: Mutex<Option<(wl_data_device_manager::WlDataDeviceManager, wl_seat::WlSeat, QueueHandle<State>)>> = parking_lot::const_mutex(None);
    static NOW: Mutex<Option<Offer>> = parking_lot::const_mutex(None);

    /// What is on the clipboard: the kinds of data it can be had as.
    #[derive(Clone, Default)]
    pub struct Offer {
        from: Option<(Connection, wl_data_offer::WlDataOffer)>,
        kinds: Vec<String>,
    }

    impl Offer {
        /// The first of `wanted` that is offered.
        pub fn first<'a>(&self, wanted: &[&'a str]) -> Option<&'a str> {
            wanted.iter().copied().find(|w| self.kinds.iter().any(|k| k == w))
        }

        pub fn read(&self, kind: &str) -> Option<Vec<u8>> {
            let (conn, offer) = self.from.as_ref()?;
            let (mut from, to) = std::io::pipe().ok()?;
            offer.receive(kind.into(), to.as_fd());
            conn.flush().ok()?;
            drop(to);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut b = vec![];
                let _ = tx.send(from.read_to_end(&mut b).ok().map(|_| b));
            });
            rx.recv_timeout(WAIT).ok().flatten().filter(|b| !b.is_empty())
        }
    }

    /// The clipboard on Wayland (with no kinds when it is empty), `None` on X11.
    pub fn selection() -> Option<Offer> {
        ACTIVE.load(Ordering::Relaxed).then(|| NOW.lock().clone().unwrap_or_default())
    }

    thread_local!(static DROPPED: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(vec![]) });

    /// Has the listener start with the app's connection. With several of an app's listeners KDE tells only the first about files
    /// dragged over it, and GNOME only one end of a list that it turns around at each change of focus. So there is one before
    /// Slint's own clipboard, and `Watch` adds one after it.
    pub fn listen_first() {
        let _ = smithay_clipboard::HOOKS.set(smithay_clipboard::Hooks { start, text: plain });
    }

    /// Copied text, for Slint's text fields.
    fn plain() -> std::io::Result<String> {
        let offer = selection().unwrap_or_default();
        let kind = offer.first(&["text/plain;charset=utf-8", "UTF8_STRING", "text/plain;charset=UTF-8", "text/plain", "STRING", "TEXT"]);
        let b = kind.and_then(|k| offer.read(k)).ok_or(std::io::ErrorKind::NotFound)?;
        Ok(super::text(b).replace("\r\n", "\n"))
    }

    pub struct Watch;

    impl CustomApplicationHandler for Watch {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) -> EventResult {
            if let Some((manager, seat, qh)) = LATE.lock().take() {
                manager.get_data_device(&seat, &qh, ());
            }
            // the listener uses the connection until the process ends
            std::mem::forget(event_loop.owned_display_handle());
            EventResult::Propagate
        }

        // Dropped files on X11, one at a time (winit has none on Wayland).
        fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, _: Option<&Window>, _: Option<&slint::Window>, event: &WindowEvent) -> EventResult {
            if let WindowEvent::DroppedFile(f) = event {
                let first = DROPPED.with_borrow_mut(|l| {
                    l.push(f.clone());
                    l.len() == 1
                });
                if first {
                    slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
                        let l = DROPPED.take();
                        crate::files::dropped(l, move |w| w.id() == id);
                    });
                }
            }
            EventResult::Propagate
        }
    }

    /// Safety: `display` is the event loop's `wl_display`, which `Watch` keeps open.
    unsafe fn start(display: *mut std::ffi::c_void) {
        let conn = Connection::from_backend(unsafe { Backend::from_foreign_display(display.cast()) });
        match connect(&conn) {
            Ok((mut queue, mut state)) => {
                ACTIVE.store(true, Ordering::Relaxed);
                std::thread::spawn(move || {
                    let e = loop {
                        if let Err(e) = queue.blocking_dispatch(&mut state) {
                            break e;
                        }
                    };
                    log::warn!("clipboard: {e}");
                });
            }
            Err(e) => log::warn!("clipboard: {e}"),
        }
    }

    fn connect(conn: &Connection) -> anyhow::Result<(EventQueue<State>, State)> {
        let (globals, queue) = registry_queue_init::<State>(conn)?;
        let qh = queue.handle();
        let manager: wl_data_device_manager::WlDataDeviceManager = globals.bind(&qh, 3..=3, ())?;
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ())?;
        manager.get_data_device(&seat, &qh, ());
        conn.flush()?;
        *LATE.lock() = Some((manager, seat, qh));
        Ok((queue, State { conn: conn.clone(), new: vec![], drag: None, spare: vec![] }))
    }

    struct State {
        conn: Connection,
        /// Announced, not yet said to be the clipboard (or a drag).
        new: Vec<(wl_data_offer::WlDataOffer, Vec<String>)>,
        drag: Option<Drag>,
        /// The same drag as told to the other listener.
        spare: Vec<wl_data_offer::WlDataOffer>,
    }

    /// Files (or anything else) held over one of the app's windows.
    struct Drag {
        to: wl_data_device::WlDataDevice,
        offer: wl_data_offer::WlDataOffer,
        kinds: Vec<String>,
        surface: usize,
        /// The compositor agreed that dropping copies.
        copies: bool,
    }

    const FILES: &str = "text/uri-list";

    /// Reads a drop on its own thread: the program it comes from may need this one to answer meanwhile.
    fn dropped(conn: Connection, d: Drag) {
        std::thread::spawn(move || {
            let l = Offer { from: Some((conn.clone(), d.offer.clone())), kinds: d.kinds }.read(FILES);
            d.offer.finish();
            d.offer.destroy();
            let _ = conn.flush();
            let l = crate::files::from_uris(&super::text(l.unwrap_or_default()));
            let on = d.surface;
            crate::files::dropped(l, move |w| {
                matches!(w.window_handle().map(|h| h.as_raw()), Ok(RawWindowHandle::Wayland(h)) if h.surface.as_ptr() as usize == on)
            });
        });
    }

    impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
        fn event(state: &mut Self, to: &wl_data_device::WlDataDevice, event: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            use wl_data_device::Event;
            match event {
                Event::DataOffer { id } => state.new.push((id, vec![])),
                Event::Selection { id } => {
                    let now = id.and_then(|id| state.new.iter().position(|(o, _)| *o == id)).map(|i| state.new.swap_remove(i));
                    let old = std::mem::replace(&mut *NOW.lock(), now.map(|(o, kinds)| Offer { from: Some((state.conn.clone(), o)), kinds }));
                    if let Some((_, o)) = old.and_then(|o| o.from) {
                        o.destroy();
                    }
                }
                Event::Enter { serial, id: Some(id), surface, .. } => {
                    let Some(i) = state.new.iter().position(|(o, _)| *o == id) else { return };
                    let (offer, kinds) = state.new.swap_remove(i);
                    if state.drag.is_some() {
                        state.spare.push(offer);
                        return;
                    }
                    let files = kinds.iter().any(|k| k == FILES);
                    offer.accept(serial, files.then(|| FILES.into()));
                    let how = if files { DndAction::Copy } else { DndAction::empty() };
                    offer.set_actions(how, how);
                    state.drag = Some(Drag { to: to.clone(), offer, kinds, surface: surface.id().as_ptr() as usize, copies: false });
                }
                Event::Leave | Event::Drop => {
                    if let Some(d) = state.drag.take_if(|d| d.to == *to) {
                        if d.copies && matches!(event, Event::Drop) {
                            dropped(state.conn.clone(), d);
                        } else {
                            d.offer.destroy();
                        }
                        state.spare.drain(..).for_each(|o| o.destroy());
                    }
                }
                _ => {}
            }
        }
        event_created_child!(State, wl_data_device::WlDataDevice, [
            wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
        ]);
    }

    impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
        fn event(state: &mut Self, offer: &wl_data_offer::WlDataOffer, event: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
            match event {
                wl_data_offer::Event::Offer { mime_type } => {
                    if let Some((_, kinds)) = state.new.iter_mut().find(|(o, _)| o == offer) {
                        kinds.push(mime_type);
                    }
                }
                wl_data_offer::Event::Action { dnd_action } => {
                    if let Some(d) = state.drag.as_mut().filter(|d| d.offer == *offer) {
                        d.copies = dnd_action == WEnum::Value(DndAction::Copy);
                    }
                }
                _ => {}
            }
        }
    }

    macro_rules! ignore {
        ($($t:ty, $d:ty);*) => {$(
            impl Dispatch<$t, $d> for State {
                fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &$d, _: &Connection, _: &QueueHandle<Self>) {}
            }
        )*};
    }
    ignore!(wl_seat::WlSeat, (); wl_data_device_manager::WlDataDeviceManager, (); wl_registry::WlRegistry, GlobalListContents);
}
