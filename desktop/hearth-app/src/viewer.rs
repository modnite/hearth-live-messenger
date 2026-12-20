//! The photo and video viewer window (ui/viewer.slint), like Android's: a photo or a video opens inside the app instead of in
//! another program. One viewer at a time; opening another photo shows it in the same window.
use crate::app::App;
use crate::video::{Cmd, Player, State};
use crate::ViewerWindow;
use hearth_core::models::Attachment as CoreAttachment;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::rc::Rc;

struct Viewer {
    win: ViewerWindow,
    player: RefCell<Option<Player>>,
    bytes: RefCell<Option<(String, Vec<u8>)>>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Viewer>>> = const { RefCell::new(None) };
}

fn clock(s: f32) -> String {
    let s = s.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Opens a photo or a video from a chat in the viewer.
pub fn open(app: &App, room: &str, a: CoreAttachment, video: bool) {
    let Some(s) = app.session() else { return };
    let name = a.filename.clone().unwrap_or_else(|| if video { "video.mp4".into() } else { "picture.jpg".into() });
    let weak = window(video).win.as_weak();
    let room = room.to_string();
    tokio::spawn(async move {
        match s.download_attachment(&room, &a).await {
            Ok(Some(bytes)) => {
                let _ = slint::invoke_from_event_loop(move || show_bytes(name, bytes, video));
            }
            _ => {
                let _ = weak.upgrade_in_event_loop(|w| {
                    w.set_loading(false);
                    w.set_error("It could not be downloaded.".into());
                });
            }
        }
    });
}

/// Opens bytes that are already here (the demo uses it).
pub fn open_bytes(name: String, bytes: Vec<u8>, video: bool) {
    window(video);
    show_bytes(name, bytes, video);
}

/// The viewer window, emptied and shown, waiting for its photo or video.
fn window(video: bool) -> Rc<Viewer> {
    let v = OPEN.with(|o| o.borrow().clone()).unwrap_or_else(|| {
        let v = Rc::new(Viewer { win: ViewerWindow::new().expect("viewer window"), player: RefCell::new(None), bytes: RefCell::new(None) });
        wire(&v);
        OPEN.with(|o| *o.borrow_mut() = Some(v.clone()));
        v
    });
    v.player.borrow_mut().take();
    *v.bytes.borrow_mut() = None;
    v.win.set_is_video(video);
    v.win.set_loading(true);
    v.win.set_error("".into());
    v.win.set_playing(false);
    v.win.set_position(0.0);
    v.win.set_pos_text("0:00".into());
    v.win.set_len_text("0:00".into());
    v.win.set_picture(Image::default());
    v.win.window().set_minimized(false);
    let _ = v.win.show();
    v
}

fn show_bytes(name: String, bytes: Vec<u8>, video: bool) {
    let Some(v) = OPEN.with(|o| o.borrow().clone()) else { return };
    if video {
        start_video(&v, name, bytes);
        return;
    }
    let keep = bytes.clone();
    tokio::spawn(async move {
        let decoded = tokio::task::spawn_blocking(move || decode_photo(&bytes)).await.ok().flatten();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(v) = OPEN.with(|o| o.borrow().clone()) else { return };
            *v.bytes.borrow_mut() = Some((name, keep));
            v.win.set_loading(false);
            match decoded {
                Some(buf) => v.win.set_picture(Image::from_rgba8(buf)),
                None => v.win.set_error("This picture can't be shown here.".into()),
            }
        });
    });
}

/// A photo upright (as the camera's orientation tag says), no bigger than 2560 px on its long side.
fn decode_photo(bytes: &[u8]) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(orientation);
    if img.width().max(img.height()) > 2560 {
        img = img.resize(2560, 2560, image::imageops::FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

fn start_video(v: &Rc<Viewer>, name: String, bytes: Vec<u8>) {
    let size = v.win.window().size();
    let weak = v.win.as_weak();
    let player = Player::start(bytes.clone(), (size.width, size.height), move |frame: Option<SharedPixelBuffer<Rgba8Pixel>>, st: State| {
        let _ = weak.upgrade_in_event_loop(move |w| {
            w.set_loading(false);
            if let Some(e) = st.error {
                w.set_error(e.into());
                return;
            }
            if let Some(f) = frame {
                w.set_picture(Image::from_rgba8(f));
            }
            w.set_playing(st.playing);
            w.set_position(if st.length > 0.0 { (st.position / st.length).clamp(0.0, 1.0) } else { 0.0 });
            w.set_pos_text(clock(st.position).into());
            w.set_len_text(clock(st.length).into());
        });
    });
    *v.player.borrow_mut() = Some(player);
    *v.bytes.borrow_mut() = Some((name, bytes));
}

fn wire(v: &Rc<Viewer>) {
    let w = Rc::downgrade(v);
    let close = move || {
        if let Some(v) = w.upgrade() {
            v.player.borrow_mut().take();
            let _ = v.win.hide();
        }
    };
    v.win.on_close_viewer(close.clone());
    v.win.window().on_close_requested(move || {
        close();
        slint::CloseRequestResponse::HideWindow
    });
    let w = Rc::downgrade(v);
    v.win.on_toggle_play(move || {
        if let Some(v) = w.upgrade() {
            if let Some(p) = v.player.borrow().as_ref() {
                p.send(Cmd::Toggle);
            }
        }
    });
    let w = Rc::downgrade(v);
    v.win.on_seek(move |f| {
        if let Some(v) = w.upgrade() {
            if let Some(p) = v.player.borrow().as_ref() {
                p.send(Cmd::Seek(f));
            }
            v.win.set_position(f);
        }
    });
    let w = Rc::downgrade(v);
    v.win.on_shown_size(move |_, _| {
        if let Some(v) = w.upgrade() {
            if let Some(p) = v.player.borrow().as_ref() {
                let s = v.win.window().size();
                p.send(Cmd::Size(s.width, s.height));
            }
        }
    });
    let w = Rc::downgrade(v);
    v.win.on_open_elsewhere(move || {
        let Some(v) = w.upgrade() else { return };
        let Some((name, bytes)) = v.bytes.borrow().clone() else { return };
        let dir = hearth_core::store::data_dir().join("downloads");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        if std::fs::write(&path, bytes).is_ok() {
            let _ = open::that_detached(path);
        }
    });
}
