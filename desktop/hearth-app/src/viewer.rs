//! The viewer window (ui/viewer.slint), like Android's: what was shared in a chat opens inside the app instead of in another
//! program. It moves through every photo and video of the chat; PDFs and text files open in it on their own. One viewer at a time.
use crate::app::{ui, App};
use crate::blob::Blob;
use crate::media::{self, Kind, Media};
use crate::video::{Cmd, Player, State};
use crate::{DocPage, ShCell, ViewerWindow};
use hearth_core::models::MediaItem;
use hayro::hayro_syntax::Pdf;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// Longer texts open in another program.
const TEXT_MAX: usize = 1 << 20;
/// Photos and videos shown in the strip on each side of the current one.
const AROUND: usize = 14;
/// The longest side a photo is opened at: an HD one keeps every pixel, to zoom into.
const PHOTO_MAX: u32 = 4096;

struct Viewer {
    win: ViewerWindow,
    player: RefCell<Option<Player>>,
    bytes: RefCell<Option<(String, Blob)>>,
    media: RefCell<Option<Rc<Media>>>,
    item: RefCell<Option<MediaItem>>,
    /// counts what was opened, so a slow download never shows over a later one
    turn: Cell<u64>,
    pdf: RefCell<Option<Doc>>,
    clock: slint::Timer,
    /// the open photo at full size. The window gets a copy made for its size, and this one once it is zoomed into.
    photo: RefCell<Option<Pixels>>,
    zoom: Cell<f32>,
    /// waits until the window has kept its size for a moment
    fitting: slint::Timer,
}

type Pixels = SharedPixelBuffer<Rgba8Pixel>;

struct Doc {
    pdf: Arc<Pdf>,
    /// the pages' width and height in points
    sizes: Vec<(f32, f32)>,
    /// top and height of each page as laid out
    places: Vec<(f32, f32)>,
    width: f32,
    rows: Rc<VecModel<DocPage>>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Viewer>>> = const { RefCell::new(None) };
}

#[cfg(target_os = "linux")]
pub fn with_window(f: &mut impl FnMut(&slint::Window)) {
    if let Some(v) = current() {
        f(v.win.window());
    }
}

fn current() -> Option<Rc<Viewer>> {
    OPEN.with(|o| o.borrow().clone())
}

fn clock(s: f32) -> String {
    let s = s.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Opens something shared in a chat.
pub fn open(app: &Rc<App>, room: &str, m: MediaItem) {
    let v = window();
    let list = v.media.borrow().as_ref().filter(|l| l.room == room).cloned().unwrap_or_else(|| media::of(room));
    *v.media.borrow_mut() = Some(list.clone());
    crate::front::raise(&v.win);
    v.show(app, m);
    list.refresh(app);
}

/// Opens bytes that are already here (the demo uses it).
pub fn open_bytes(name: String, bytes: Vec<u8>) {
    let v = window();
    let a = hearth_core::models::Attachment { filename: Some(name.clone()), mime: mime_guess::from_path(&name).first().map(|m| m.to_string()), ..Default::default() };
    let kind = media::kind(&a);
    crate::front::raise(&v.win);
    v.win.set_who(name.clone().into());
    let turn = v.blank(kind);
    v.show_bytes(turn, name, bytes.into(), kind);
}

pub fn close() {
    if let Some(v) = current() {
        v.close();
    }
}

/// The chat's list grew or shrank.
pub fn list_changed(app: &Rc<App>, room: &str) {
    let Some(v) = current() else { return };
    let Some(list) = v.media.borrow().clone().filter(|l| l.room == room) else { return };
    if v.item.borrow().is_none() || !v.win.window().is_visible() {
        return;
    }
    v.place(app);
    // opened from further back in the chat than what is loaded: go on until it turns up
    if v.at().is_none() && !list.failed.get() {
        list.load(app);
    }
}

pub fn thumb_ready(app: &App, room: &str, id: &str) {
    let Some(v) = current() else { return };
    let Some(list) = v.media.borrow().clone().filter(|l| l.room == room) else { return };
    let line = v.line();
    let items = list.items.borrow();
    let strip = v.win.get_strip();
    for (j, c) in strip.iter().enumerate() {
        let Some(m) = line.get(c.item as usize).and_then(|&k| items.get(k)) else { continue };
        if m.attachment.id.as_deref() == Some(id) {
            strip.set_row_data(j, crate::shared::cell(app, room, c.item as usize, m));
        }
    }
}

fn window() -> Rc<Viewer> {
    if let Some(v) = current() {
        return v;
    }
    let v = Rc::new(Viewer {
        win: ViewerWindow::new().expect("viewer window"),
        player: RefCell::new(None),
        bytes: RefCell::new(None),
        media: RefCell::new(None),
        item: RefCell::new(None),
        turn: Cell::new(0),
        pdf: RefCell::new(None),
        clock: slint::Timer::default(),
        photo: RefCell::new(None),
        zoom: Cell::new(1.0),
        fitting: slint::Timer::default(),
    });
    wire(&v);
    OPEN.with(|o| *o.borrow_mut() = Some(v.clone()));
    v
}

impl Viewer {
    fn close(&self) {
        self.blank(Kind::Photo);
        *self.item.borrow_mut() = None;
        *self.media.borrow_mut() = None;
        self.win.set_strip(ModelRc::default());
        let _ = self.win.hide();
    }

    /// Empties the window, ready for something of this kind.
    fn blank(&self, kind: Kind) -> u64 {
        self.player.borrow_mut().take();
        self.clock.stop();
        self.fitting.stop();
        *self.photo.borrow_mut() = None;
        *self.bytes.borrow_mut() = None;
        *self.pdf.borrow_mut() = None;
        let w = &self.win;
        w.set_is_video(kind == Kind::Video);
        w.set_loading(true);
        w.set_error("".into());
        w.set_playing(false);
        w.set_position(0.0);
        w.set_pos_text("0:00".into());
        w.set_len_text("0:00".into());
        w.set_picture(Image::default());
        w.set_frames(ModelRc::default());
        w.set_doc("".into());
        w.set_pages(ModelRc::default());
        w.set_doc_pages(0);
        w.invoke_fit();
        self.turn.set(self.turn.get() + 1);
        self.turn.get()
    }

    fn show(self: &Rc<Self>, app: &Rc<App>, m: MediaItem) {
        let Some(s) = app.session() else { return };
        let Some(room) = self.media.borrow().as_ref().map(|l| l.room.clone()) else { return };
        let kind = media::kind(&m.attachment);
        let name = media::safe_name(m.attachment.filename.as_deref().unwrap_or(match kind {
            Kind::Video => "video.mp4",
            Kind::Pdf => "file.pdf",
            Kind::Text => "file.txt",
            _ => "picture.jpg",
        }));
        let turn = self.blank(kind);
        use chrono::TimeZone;
        let day = chrono::Local.timestamp_millis_opt(m.created_at).single().unwrap_or_else(chrono::Local::now);
        let who = crate::shared::who(app, &m);
        if kind.document() {
            self.win.set_who(name.clone().into());
            self.win.set_when(format!("{who}, {}", day.format("%-d %B %Y")).into());
        } else {
            self.win.set_who(who.into());
            self.win.set_when(day.format("%-d %B %Y, %H:%M").to_string().into());
        }
        let a = m.attachment.clone();
        *self.item.borrow_mut() = Some(m);
        self.place(app);
        tokio::spawn(async move {
            let got = crate::blob::fetch(&s, &room, &a, |_, _| {}).await;
            ui(move |_| {
                let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
                match got {
                    Ok(Some(bytes)) => v.show_bytes(turn, name, bytes, kind),
                    Ok(None) => v.fail("This was sent encrypted, and this computer doesn't have the key yet."),
                    Err(_) => v.fail("It could not be downloaded."),
                }
            });
        });
    }

    fn fail(&self, why: &str) {
        self.win.set_loading(false);
        self.win.set_error(why.into());
    }

    /// Where the chat's photos and videos are in its list.
    fn line(&self) -> Vec<usize> {
        let Some(l) = self.media.borrow().clone() else { return vec![] };
        let items = l.items.borrow();
        (0..items.len()).filter(|&i| media::kind(&items[i].attachment).visual()).collect()
    }

    /// Where the shown item is among everything loaded.
    fn at(&self) -> Option<usize> {
        let id = self.item.borrow().as_ref()?.attachment.id.clone();
        let l = self.media.borrow().clone()?;
        let at = l.items.borrow().iter().position(|m| m.attachment.id == id);
        at
    }

    /// The strip and the arrows around the shown photo or video.
    fn place(&self, app: &App) {
        let visual = self.item.borrow().as_ref().is_some_and(|m| media::kind(&m.attachment).visual());
        let line = self.line();
        let at = self.at().filter(|_| visual).and_then(|k| line.iter().position(|&i| i == k));
        let (Some(at), Some(l)) = (at, self.media.borrow().clone()) else {
            self.win.set_strip(ModelRc::default());
            self.win.set_has_newer(false);
            self.win.set_has_older(false);
            return;
        };
        self.win.set_has_newer(at > 0);
        self.win.set_has_older(at + 1 < line.len());
        self.win.set_current(at as i32);
        let cells: Vec<ShCell> = {
            let items = l.items.borrow();
            (at.saturating_sub(AROUND)..(at + AROUND + 1).min(line.len())).map(|i| crate::shared::cell(app, &l.room, i, &items[line[i]])).collect()
        };
        self.win.set_strip(ModelRc::new(VecModel::from(cells)));
        if at + AROUND >= line.len() && !l.failed.get() {
            l.load(app);
        }
    }

    fn go(self: &Rc<Self>, app: &Rc<App>, to: usize) {
        let m = self.line().get(to).and_then(|&k| self.media.borrow().as_ref().and_then(|l| l.items.borrow().get(k).cloned()));
        if let Some(m) = m {
            self.show(app, m);
        }
    }

    fn show_bytes(self: &Rc<Self>, turn: u64, name: String, bytes: Blob, kind: Kind) {
        *self.bytes.borrow_mut() = Some((name, bytes.clone()));
        match kind {
            Kind::Video => self.start_video(turn, bytes),
            Kind::Pdf => self.start_pdf(turn, bytes.to_vec()),
            Kind::Text => self.start_text(bytes),
            _ => {
                let room = self.room();
                tokio::spawn(async move {
                    let got = tokio::task::spawn_blocking(move || {
                        let moving = Some(&bytes).filter(|b| b.starts_with(b"GIF8") || b.starts_with(b"RIFF")).and_then(|b| crate::pictures::decode(b, 1024)).filter(|d| d.frames.len() > 1).map(|d| (d.frames, d.frame_ms));
                        let photo = decode_photo(&bytes, PHOTO_MAX).map(|p| (fitted(&p, room), p));
                        (photo, moving)
                    })
                    .await;
                    let (photo, moving) = got.unwrap_or_default();
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
                        v.win.set_loading(false);
                        match photo {
                            Some((small, photo)) => {
                                v.win.set_picture(Image::from_rgba8(small.unwrap_or_else(|| photo.clone())));
                                *v.photo.borrow_mut() = Some(photo);
                                if v.room() != room || v.zoom.get() > 1.0 {
                                    v.refit();
                                }
                            }
                            None => v.win.set_error("This picture can't be shown here.".into()),
                        }
                        if let Some((frames, ms)) = moving {
                            v.win.set_frame_ms(ms);
                            v.win.set_frames(ModelRc::new(VecModel::from(frames.into_iter().map(Image::from_rgba8).collect::<Vec<_>>())));
                            let (w, start) = (v.win.as_weak(), std::time::Instant::now());
                            v.clock.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(40), move || {
                                if let Some(w) = w.upgrade() {
                                    w.global::<crate::Anim>().set_clock(start.elapsed().as_millis() as i32);
                                }
                            });
                        }
                    });
                });
            }
        }
    }

    /// The space for a photo or video, in the screen's own pixels.
    fn room(&self) -> (u32, u32) {
        let (size, one) = (self.win.window().size(), self.win.window().scale_factor());
        (size.width.max(1), (self.win.get_room_h() * one).round().max(1.0) as u32)
    }

    /// Another window size or zoom: the full photo while zoomed in, else a copy made for this size.
    fn refit(&self) {
        let Some(photo) = self.photo.borrow().clone() else { return };
        if self.zoom.get() > 1.0 {
            self.fitting.stop();
            return self.win.set_picture(Image::from_rgba8(photo));
        }
        let turn = self.turn.get();
        self.fitting.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(80), move || {
            let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
            let (photo, room) = (photo.clone(), v.room());
            tokio::task::spawn_blocking(move || {
                let small = fitted(&photo, room).unwrap_or(photo);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(v) = current().filter(|v| v.turn.get() == turn && v.zoom.get() <= 1.0 && v.room() == room) {
                        v.win.set_picture(Image::from_rgba8(small));
                    }
                });
            });
        });
    }

    fn start_video(&self, turn: u64, bytes: Blob) {
        let player = Player::start(bytes, self.room(), true, move |frame: Option<SharedPixelBuffer<Rgba8Pixel>>, st: State| {
            let _ = slint::invoke_from_event_loop(move || {
                let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
                let w = &v.win;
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
        *self.player.borrow_mut() = Some(player);
    }

    fn start_text(&self, bytes: Blob) {
        if bytes.len() > TEXT_MAX {
            return self.fail("This text is too long to show here.");
        }
        let text = String::from_utf8_lossy(&bytes).replace('\r', "");
        let lines: Vec<&str> = text.trim_start_matches('\u{feff}').split('\n').collect();
        let rows: Vec<DocPage> = lines.chunks(40).map(|c| DocPage { text: c.join("\n").into(), ..Default::default() }).collect();
        self.win.set_pages(ModelRc::new(VecModel::from(rows)));
        self.win.set_doc("text".into());
        self.win.set_loading(false);
    }

    fn start_pdf(&self, turn: u64, bytes: Vec<u8>) {
        tokio::spawn(async move {
            // a broken file must not take the app with it
            let got = tokio::task::spawn_blocking(move || {
                let pdf = Pdf::new(bytes).ok()?;
                let sizes: Vec<(f32, f32)> = pdf.pages().iter().map(|p| p.render_dimensions()).collect();
                let good = !sizes.is_empty() && sizes.iter().all(|(w, h)| *w >= 1.0 && *h >= 1.0 && w.is_finite() && h.is_finite());
                good.then(|| (Arc::new(pdf), sizes))
            })
            .await
            .ok()
            .flatten();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
                let Some((pdf, sizes)) = got else { return v.fail("This PDF can't be shown here.") };
                let rows = Rc::new(VecModel::default());
                v.win.set_pages(ModelRc::from(rows.clone()));
                v.win.set_doc_pages(sizes.len() as i32);
                v.win.set_doc_page(1);
                *v.pdf.borrow_mut() = Some(Doc { pdf, sizes, places: vec![], width: 0.0, rows });
                v.win.set_doc("pdf".into());
                v.win.set_loading(false);
                let size = v.win.window().size().to_logical(v.win.window().scale_factor());
                v.doc_moved(size.width, size.height - 64.0, 0.0);
            });
        });
    }

    /// Lays the pages out for this width and draws the ones in view.
    fn doc_moved(&self, width: f32, height: f32, top: f32) {
        let mut doc = self.pdf.borrow_mut();
        let Some(d) = doc.as_mut() else { return };
        let w = (width - 28.0).clamp(50.0, 1000.0);
        if (w - d.width).abs() > 0.5 {
            d.width = w;
            let mut y = 14.0;
            d.places = d
                .sizes
                .iter()
                .map(|(pw, ph)| {
                    let h = w * (ph / pw).min(20.0);
                    let at = (y, h);
                    y += h + 12.0;
                    at
                })
                .collect();
            d.rows.set_vec(vec![]);
            self.win.set_doc_height(y + 2.0);
        }
        let first = d.places.partition_point(|(y, h)| y + h < top);
        let last = d.places.partition_point(|(y, _)| *y < top + height);
        let middle = d.places.partition_point(|(y, h)| y + h < top + height / 2.0);
        self.win.set_doc_page(middle.min(d.sizes.len() - 1) as i32 + 1);
        let want = first.saturating_sub(1)..(last + 1).min(d.sizes.len());
        for i in (0..d.rows.row_count()).rev() {
            if d.rows.row_data(i).is_some_and(|r| !want.contains(&(r.page as usize))) {
                d.rows.remove(i);
            }
        }
        for page in want {
            if d.rows.iter().any(|r| r.page as usize == page) {
                continue;
            }
            let (y, h) = d.places[page];
            d.rows.push(DocPage { y, h, page: page as i32, ..Default::default() });
            let (pw, ph) = d.sizes[page];
            let px = (w * self.win.window().scale_factor() / pw).min(4000.0 / ph).min(4000.0 / pw);
            let (pdf, turn) = (d.pdf.clone(), self.turn.get());
            tokio::spawn(async move {
                let Ok(Some(buf)) = tokio::task::spawn_blocking(move || draw_page(&pdf, page, px)).await else { return };
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(v) = current().filter(|v| v.turn.get() == turn) else { return };
                    let doc = v.pdf.borrow();
                    let Some(d) = doc.as_ref() else { return };
                    for i in 0..d.rows.row_count() {
                        if let Some(mut r) = d.rows.row_data(i).filter(|r| r.page as usize == page) {
                            r.picture = Image::from_rgba8_premultiplied(buf.clone());
                            r.has = true;
                            d.rows.set_row_data(i, r);
                        }
                    }
                });
            });
        }
    }
}

/// The photo shrunk to just fill this space, or `None` when it is no bigger.
fn fitted(photo: &Pixels, (w, h): (u32, u32)) -> Option<Pixels> {
    use image::imageops;
    let (pw, ph) = (photo.width() as f32, photo.height() as f32);
    let k = (w as f32 / pw).min(h as f32 / ph);
    if k >= 1.0 {
        return None;
    }
    let (w, h) = (((pw * k).round() as u32).max(1), ((ph * k).round() as u32).max(1));
    let from = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(photo.width(), photo.height(), photo.as_bytes())?;
    // a big step is averaged first, which is much quicker
    let out = if k < 0.4 {
        imageops::resize(&imageops::thumbnail(&from, w * 2, h * 2), w, h, imageops::FilterType::CatmullRom)
    } else {
        imageops::resize(&from, w, h, imageops::FilterType::CatmullRom)
    };
    Some(SharedPixelBuffer::clone_from_slice(out.as_raw(), w, h))
}

fn draw_page(pdf: &Pdf, page: usize, scale: f32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    use hayro::{hayro_interpret::InterpreterSettings, vello_cpu::color::palette::css::WHITE, PixmapSettings, RenderCache, RenderSettings};
    let pages = pdf.pages();
    let look = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
    let map = hayro::render(pages.get(page)?, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &look);
    Some(SharedPixelBuffer::clone_from_slice(map.data_as_u8_slice(), map.width() as u32, map.height() as u32))
}

/// A photo upright (as the camera's orientation tag says), no bigger than [side] px on its long side.
pub fn decode_photo(bytes: &[u8], side: u32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    if img.width().max(img.height()) > side {
        img = if side < 1000 { img.thumbnail(side, side) } else { img.resize(side, side, image::imageops::FilterType::CatmullRom) };
    }
    img.apply_orientation(orientation);
    let rgba = img.to_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

fn wire(v: &Rc<Viewer>) {
    // one window for the whole run, so these may hold it only weakly
    macro_rules! on {
        ($set:ident, |$v:ident $(, $a:ident)*| $body:expr) => {{
            let w = Rc::downgrade(v);
            v.win.$set(move |$($a),*| {
                if let Some($v) = w.upgrade() { $body; }
            });
        }};
    }
    on!(on_close_viewer, |v| v.close());
    let w = Rc::downgrade(v);
    v.win.window().on_close_requested(move || {
        if let Some(v) = w.upgrade() {
            v.close();
        }
        slint::CloseRequestResponse::HideWindow
    });
    on!(on_toggle_play, |v| if let Some(p) = v.player.borrow().as_ref() {
        p.send(Cmd::Toggle)
    });
    on!(on_seek, |v, f| {
        if let Some(p) = v.player.borrow().as_ref() {
            p.send(Cmd::Seek(f));
        }
        v.win.set_position(f);
    });
    on!(on_shown_size, |v, _w, _h| {
        v.refit();
        if let Some(p) = v.player.borrow().as_ref() {
            let (w, h) = v.room();
            p.send(Cmd::Size(w, h));
        }
    });
    on!(on_zoomed, |v, by| {
        // the full photo goes in once, not at every step
        if (v.zoom.replace(by) > 1.0) != (by > 1.0) {
            v.refit();
        }
    });
    on!(on_doc_moved, |v, w, h, y| v.doc_moved(w, h, y));
    on!(on_step, |_v, by| ui(move |app| {
        if let Some(v) = current() {
            // counted from what is shown by now, so quick turns of the wheel all count; it stops at either end
            let now = v.win.get_current();
            let to = (now + by).clamp(0, (v.line().len() as i32 - 1).max(0));
            if to != now {
                v.go(app, to as usize)
            }
        }
    }));
    v.win.on_pick(|to| {
        ui(move |app| {
            if let Some(v) = current() {
                v.go(app, to as usize)
            }
        });
    });
    on!(on_show_in_chat, |v| {
        let Some(room) = v.media.borrow().as_ref().map(|l| l.room.clone()) else { return };
        let Some(id) = v.item.borrow().as_ref().and_then(|m| m.message_id.clone()) else { return };
        v.close();
        ui(move |app| {
            if let Some(c) = app.open_room(&room) {
                c.jump(app, &id);
            }
        });
    });
    on!(on_save, |v| {
        let Some((name, bytes)) = v.bytes.borrow().clone() else { return };
        save_as(name, bytes);
    });
    on!(on_open_elsewhere, |v| {
        let Some((name, bytes)) = v.bytes.borrow().clone() else { return };
        if crate::convo::runs(&crate::media::safe_name(&name)) {
            // a program under a picture's or document's type: it can be saved, never started
            save_as(name, bytes);
            return;
        }
        let dir = hearth_core::store::data_dir().join("downloads");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        if std::fs::write(&path, bytes).is_ok() {
            crate::files::open(path);
        }
    });
}

fn save_as(name: String, bytes: Blob) {
    tokio::spawn(async move {
        if let Some(f) = crate::files::save(&name, Default::default()).await {
            if let Err(e) = std::fs::write(f, bytes) {
                let why = e.to_string();
                ui(move |app| app.alert("It could not be saved", &why));
            }
        }
    });
}
