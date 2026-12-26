//! The send window (ui/send.slint), the same as Android's SendScreen: what was picked or pasted waits here for a caption, and photos can be
//! cropped, drawn on, written on and partly hidden, videos cut and silenced. The original files are never touched.
use crate::app::{friendly, ui};
use crate::blob::Blob;
use crate::photo_draw as pd;
use crate::photo_edit::*;
use crate::video::{Cmd, Player, State};
use crate::{SendCell, SendWindow};
use hearth_core::api::UploadSource;
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tiny_skia::Pixmap;

/// The shortest part of a video that can be sent, in seconds (Android's LeastClip).
const LEAST: f64 = 0.5;
/// Pictures in a video's film strip.
const FILM: usize = 10;
/// Shapes of a crop, longer side to shorter.
const RATIOS: [Option<f32>; 4] = [None, Some(1.0), Some(4.0 / 3.0), Some(16.0 / 9.0)];

#[derive(Clone)]
enum Source {
    File(PathBuf),
    Bytes(Arc<Vec<u8>>),
    /// made for sending, and deleted once nothing needs it any more
    Made(Arc<Made>),
}

struct Made(PathBuf);

impl Made {
    fn new() -> std::io::Result<Made> {
        let dir = crate::blob::folder();
        std::fs::create_dir_all(&dir)?;
        Ok(Made(dir.join(format!("send-{}-{}.mp4", std::process::id(), next_id()))))
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Source {
    fn read(&self) -> std::io::Result<Blob> {
        match self {
            Source::File(p) => Blob::read(p),
            Source::Bytes(b) => Ok(b.clone().into()),
            Source::Made(m) => Blob::read(&m.0),
        }
    }
}

/// One thing to send, as it was picked.
pub struct Pick {
    source: Source,
    name: String,
    mime: String,
}

pub fn files(l: Vec<PathBuf>) -> Vec<Pick> {
    l.into_iter()
        .map(|p| Pick {
            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "File".into()),
            mime: mime_guess::from_path(&p).first_or_octet_stream().to_string(),
            source: Source::File(p),
        })
        .collect()
}

pub fn pasted(png: Vec<u8>) -> Pick {
    Pick { source: Source::Bytes(Arc::new(png)), name: "picture.png".into(), mime: "image/png".into() }
}

/// Asks for files.
pub async fn choose(photos: bool) -> Vec<Pick> {
    let mut ask = crate::files::Ask { title: if photos { "Send photos and videos" } else { "Send a file" }, ..Default::default() };
    if photos {
        ask.kinds = ("Photos and videos", &["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "mp4", "mov", "webm", "mkv", "avi", "m4v", "wmv", "flv", "mpg", "mpeg", "mts", "m2ts", "ogv", "3gp"]);
    }
    files(crate::files::pick_many(ask).await)
}

struct Film {
    look: crate::video_cut::Look,
    from: f64,
    to: f64,
    mute: bool,
    shots: Vec<Image>,
}

impl Film {
    fn cut(&self) -> bool {
        self.from > self.look.keys[0] || self.to < self.look.length || self.mute
    }
}

struct Item {
    id: u64,
    source: Source,
    name: String,
    mime: String,
    photo: bool,
    video: bool,
    /// a small copy for the strip, also of a video
    small: Option<pd::Picture>,
    live: PhotoEdit,
    history: History,
    film: Option<Film>,
}

impl Item {
    fn new(p: Pick) -> Item {
        let photo = matches!(p.mime.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/bmp");
        let live = PhotoEdit::new(1.0, 1.0);
        Item { id: next_id(), photo, video: p.mime.starts_with("video/"), source: p.source, name: p.name, mime: p.mime, small: None, history: History::new(live.clone()), live, film: None }
    }
    /// A picture that moves keeps its movement: it goes as it is.
    fn editable(&self) -> bool {
        self.photo && self.mime != "image/gif" && self.small.is_some()
    }
    fn changed(&self) -> bool {
        self.photo && !self.live.untouched() || self.film.as_ref().is_some_and(Film::cut)
    }
}

fn next_id() -> u64 {
    thread_local!(static NEXT: Cell<u64> = const { Cell::new(0) });
    NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Crop,
    Draw,
    Text,
    Hide,
}

/// What the pressed button does until it is let go.
enum Act {
    Nothing,
    Crop { grip: (i32, i32), from: Area, locked: Option<f32> },
    Ink { points: Vec<Pt>, first: bool },
    /// a new cover; let go without moving it picks the one under the pointer
    Cover { hit: Option<usize>, first: bool },
    SizeCover { corner: Pt },
    MoveCover { was: Vec<Pt> },
    SizeWords { was: Words, middle: Pt },
    MoveWords { was: Words, at: Pt, again: bool },
    /// beside every word: new ones, or the picked ones are let go
    Beside,
}

/// The tool at work on the photo on screen.
struct Desk {
    tool: Tool,
    before: History,
    colour: usize,
    pen: i32,
    ink: i32,
    words: i32,
    boxed: bool,
    hide: HideKind,
    ratio: usize,
    picked: Option<usize>,
    typing: bool,
    zoom: Affine,
    act: Act,
    start: Pt,
    moved: bool,
}

struct Lot {
    items: Vec<Item>,
    at: usize,
    /// a larger copy of the photo on screen, and whose it is
    large: Option<(u64, pd::Picture)>,
    desk: Option<Desk>,
    player: Option<Player>,
}

struct Sender {
    id: u64,
    room: String,
    win: SendWindow,
    lot: RefCell<Lot>,
    /// the canvas in real pixels
    size: Cell<(f32, f32)>,
    drawing: Cell<bool>,
    seeking: slint::Timer,
}

thread_local! {
    static OPEN: RefCell<Vec<Rc<Sender>>> = const { RefCell::new(vec![]) };
}

#[cfg(target_os = "linux")]
pub fn with_windows(f: &mut impl FnMut(&slint::Window)) {
    OPEN.with(|o| o.borrow().iter().for_each(|s| f(s.win.window())));
}

fn find(id: u64) -> Option<Rc<Sender>> {
    OPEN.with(|o| o.borrow().iter().find(|s| s.id == id).cloned())
}

/// Opens what was picked for this chat, or adds it to what already waits there.
pub fn open(room: &str, to: &str, picks: Vec<Pick>, hd: bool) {
    if picks.is_empty() {
        return;
    }
    let there = OPEN.with(|o| o.borrow().iter().find(|s| s.room == room).cloned());
    let s = there.unwrap_or_else(|| {
        let s = Rc::new(Sender {
            id: next_id(),
            room: room.into(),
            win: SendWindow::new().expect("send window"),
            lot: RefCell::new(Lot { items: vec![], at: 0, large: None, desk: None, player: None }),
            size: Cell::new((0.0, 0.0)),
            drawing: Cell::new(false),
            seeking: slint::Timer::default(),
        });
        s.win.set_to(to.into());
        s.win.set_hd(hd);
        s.win.set_colours(ModelRc::new(VecModel::from(COLOURS.iter().map(|c| slint_colour(*c, 255)).collect::<Vec<_>>())));
        wire(&s);
        OPEN.with(|o| o.borrow_mut().push(s.clone()));
        s
    });
    s.add(picks);
    crate::front::raise(&s.win);
    s.win.invoke_to_caption();
}

/// Files dropped on the open send window that `is` picks; false when they fell on another window.
pub fn dropped(l: &[PathBuf], is: impl Fn(&slint::winit_030::winit::window::Window) -> bool) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    let Some(s) = OPEN.with(|o| o.borrow().iter().find(|s| s.win.window().with_winit_window(&is) == Some(true)).cloned()) else { return false };
    if !l.is_empty() {
        s.add(files(l.to_vec()));
    }
    true
}

fn slint_colour(c: Rgb, a: u8) -> slint::Color {
    slint::Color::from_argb_u8(a, (c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn clock(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as u64;
    let s = tenths / 10;
    format!("{}:{:02}", s / 60, s % 60) + &if s < 10 { format!(".{}", tenths % 10) } else { String::new() }
}

/// Does slow work away from the window, then shows it in the window if that is still open.
fn later<T: Send + 'static>(id: u64, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&Rc<Sender>, T) + Send + 'static) {
    tokio::task::spawn_blocking(move || {
        let got = work();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(s) = find(id) {
                then(&s, got);
            }
        });
    });
}

impl Sender {
    fn add(self: &Rc<Self>, picks: Vec<Pick>) {
        let first = {
            let mut lot = self.lot.borrow_mut();
            let first = lot.items.len();
            for p in picks {
                let item = Item::new(p);
                let (id, source, photo, video) = (item.id, item.source.clone(), item.photo, item.video);
                lot.items.push(item);
                if photo || video {
                    later(
                        self.id,
                        move || match (&source, video) {
                            (Source::File(p), true) => std::fs::File::open(p).ok().and_then(|f| {
                                let len = f.metadata().ok()?.len();
                                crate::video::still(std::io::BufReader::new(f), len, 480).ok().map(|s| s.0)
                            }),
                            _ => source.read().ok().and_then(|b| crate::viewer::decode_photo(&b, 480)),
                        },
                        move |s, got| s.got_small(id, got),
                    );
                }
            }
            first
        };
        self.end_tool(true);
        self.show(first);
    }

    fn got_small(self: &Rc<Self>, id: u64, got: Option<SharedPixelBuffer<Rgba8Pixel>>) {
        let shown = {
            let mut lot = self.lot.borrow_mut();
            let at = lot.at;
            let Some(i) = lot.items.iter().position(|x| x.id == id) else { return };
            let x = &mut lot.items[i];
            x.small = got.as_ref().and_then(pd::Picture::new);
            match &x.small {
                Some(p) => {
                    x.live = PhotoEdit::new(p.w, p.h);
                    x.history = History::new(x.live.clone());
                }
                // it can't be shown here, but it can still be sent
                None => (x.photo, x.video) = (false, false),
            }
            at == i
        };
        self.strip();
        if shown {
            self.controls();
            self.draw();
        }
    }

    /// Puts item number `i` on screen.
    fn show(self: &Rc<Self>, i: usize) {
        self.seeking.stop();
        let (id, source, photo, video) = {
            let mut lot = self.lot.borrow_mut();
            lot.at = i.min(lot.items.len().saturating_sub(1));
            lot.player = None;
            lot.large = None;
            let Some(x) = lot.items.get(lot.at) else { return };
            (x.id, x.source.clone(), x.photo, x.video)
        };
        self.win.set_canvas(Image::default());
        self.win.set_playing(false);
        self.strip();
        self.controls();
        self.draw();
        let me = self.id;
        if photo {
            later(
                me,
                move || source.read().ok().and_then(|b| crate::viewer::decode_photo(&b, 1920)),
                move |s, got| {
                    {
                        let mut lot = s.lot.borrow_mut();
                        if lot.items.get(lot.at).is_none_or(|x| x.id != id) {
                            return;
                        }
                        lot.large = got.as_ref().and_then(pd::Picture::new).map(|p| (id, p));
                    }
                    s.draw();
                },
            );
        } else if video {
            later(
                me,
                move || {
                    let b = source.read().ok()?;
                    let look = crate::video_cut::look(&b).ok();
                    Some((b, look))
                },
                move |s, got| {
                    if let Some((b, look)) = got {
                        s.start_video(id, b, look)
                    }
                },
            );
        }
    }

    fn start_video(self: &Rc<Self>, id: u64, bytes: Blob, look: Option<crate::video_cut::Look>) {
        let me = self.id;
        let new = {
            let mut lot = self.lot.borrow_mut();
            let at = lot.at;
            let Some(x) = lot.items.get_mut(at).filter(|x| x.id == id && x.video) else { return };
            let new = x.film.is_none();
            if let (true, Some(look)) = (new, look) {
                x.film = Some(Film { from: look.keys[0], to: look.length, mute: false, shots: vec![], look });
            }
            new && x.film.is_some()
        };
        let (w, h) = self.size.get();
        if new {
            let b = bytes.clone();
            let side = (46.0 * self.win.window().scale_factor()) as u32;
            tokio::task::spawn_blocking(move || {
                let r = crate::video::film(&b, FILM, side, |p| {
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(s) = find(me) else { return };
                        if let Some(f) = s.lot.borrow_mut().items.iter_mut().find(|x| x.id == id).and_then(|x| x.film.as_mut()) {
                            f.shots.push(Image::from_rgba8(p));
                        }
                        s.controls();
                    });
                });
                if let Err(e) = r {
                    log::warn!("film strip: {e}");
                }
            });
        }
        let player = Player::start(bytes, (w.max(320.0) as u32, h.max(240.0) as u32), false, move |frame, st: State| {
            let _ = slint::invoke_from_event_loop(move || {
                let Some(s) = find(me) else { return };
                let length = {
                    let lot = s.lot.borrow();
                    let Some(x) = lot.items.get(lot.at).filter(|x| x.id == id) else { return };
                    x.film.as_ref().map_or(1.0, |f| f.look.length)
                };
                if let Some(f) = frame {
                    s.win.set_canvas(Image::from_rgba8(f));
                }
                s.win.set_playing(st.playing);
                s.win.set_position((st.position as f64 / length).clamp(0.0, 1.0) as f32);
            });
        });
        if let Some(f) = self.lot.borrow().items.iter().find(|x| x.id == id).and_then(|x| x.film.as_ref()) {
            player.send(Cmd::Range(f.from, f.to));
            player.send(Cmd::Mute(f.mute));
            if f.from > f.look.keys[0] {
                player.send(Cmd::Seek((f.from / f.look.length) as f32));
            }
        }
        self.lot.borrow_mut().player = Some(player);
        self.controls();
    }

    /// The small pictures along the bottom.
    fn strip(&self) {
        let lot = self.lot.borrow();
        let side = (48.0 * self.win.window().scale_factor()) as u32;
        let cells: Vec<SendCell> = lot
            .items
            .iter()
            .map(|x| SendCell { picture: x.small.as_ref().map(|p| pd::thumb(p, &x.live, side)).unwrap_or_default(), has: x.small.is_some(), file: !x.photo && !x.video })
            .collect();
        self.win.set_strip(ModelRc::new(VecModel::from(cells)));
        self.win.set_current(lot.at as i32);
    }

    /// Everything around the photo, as it stands.
    fn controls(&self) {
        let lot = self.lot.borrow();
        let w = &self.win;
        let Some(x) = lot.items.get(lot.at) else { return };
        w.set_kind(if x.photo { "photo" } else if x.video { "video" } else { "file" }.into());
        w.set_name(x.name.as_str().into());
        w.set_loading((x.photo || x.video) && x.small.is_none());
        w.set_can_edit(x.editable());
        w.set_show_hd(lot.items.iter().any(|x| x.photo && x.mime != "image/gif" || x.video));
        w.set_can_undo(x.history.can_undo());
        w.set_can_redo(x.history.can_redo());
        w.set_can_cut(x.film.is_some());
        if let Some(f) = &x.film {
            let l = f.look.length;
            w.set_has_sound(f.look.sound);
            w.set_muted(f.mute);
            w.set_from(if f.from <= f.look.keys[0] { 0.0 } else { (f.from / l) as f32 });
            w.set_until((f.to / l) as f32);
            w.set_kept_text(clock(f.to - f.from).into());
            w.set_whole_text(if f.from > f.look.keys[0] || f.to < l { clock(l).into() } else { Default::default() });
            w.set_film(ModelRc::new(VecModel::from(f.shots.clone())));
        }
        let Some(d) = &lot.desk else {
            w.set_typing(false);
            w.set_tool("".into());
            return;
        };
        w.set_tool(match d.tool { Tool::Crop => "crop", Tool::Draw => "draw", Tool::Text => "text", Tool::Hide => "hide" }.into());
        w.set_colour(d.colour as i32);
        w.set_pen(d.pen);
        w.set_size(if d.tool == Tool::Text { d.words } else { d.ink });
        w.set_boxed(d.boxed as i32);
        w.set_hiding(d.hide as i32);
        w.set_ratio(d.ratio as i32);
        w.set_angle(x.live.angle);
        if let (true, Some(m)) = (d.typing, words(&x.live, d.picked)) {
            let view = self.view(&x.live, d);
            let one = w.window().scale_factor();
            let at = (view * x.live.to_frame()).map(m.at);
            w.set_typed_x(at.x / one);
            w.set_typed_y(at.y / one);
            w.set_typed_size(m.size * view.size() / one);
            w.set_typed_widest(x.live.frame_w() * x.live.crop.w() * view.size() * crate::photo_words::WIDEST / one);
            w.set_typed_colour(slint_colour(if m.boxed { words_on(m.color) } else { m.color }, 255));
            w.set_typed_box(slint_colour(m.color, if m.boxed { 255 } else { 0 }));
            if w.get_typed() != m.text.as_str() {
                w.set_typed(m.text.as_str().into());
            }
        }
        w.set_typing(d.typing);
    }

    /// From the frame's space to the canvas.
    fn view(&self, e: &PhotoEdit, d: &Desk) -> Affine {
        let (w, h) = self.size.get();
        if d.tool == Tool::Crop {
            let m = 14.0 * self.win.window().scale_factor();
            Affine::shift(m, m) * pd::fit(e, Area::FULL, (w - 2.0 * m).max(1.0), (h - 2.0 * m).max(1.0))
        } else {
            d.zoom * pd::fit(e, e.crop, w, h)
        }
    }

    /// Draws the photo again soon, once for however much was asked at the same time.
    fn draw(self: &Rc<Self>) {
        if self.drawing.replace(true) {
            return;
        }
        let me = Rc::downgrade(self);
        slint::Timer::single_shot(Duration::from_millis(4), move || {
            if let Some(s) = me.upgrade() {
                s.drawing.set(false);
                s.draw_now();
            }
        });
    }

    fn draw_now(&self) {
        let lot = self.lot.borrow();
        let Some(x) = lot.items.get(lot.at).filter(|x| x.photo) else { return };
        let Some(p) = lot.large.as_ref().filter(|l| l.0 == x.id).map(|l| &l.1).or(x.small.as_ref()) else { return };
        let (w, h) = self.size.get();
        let Some(mut on) = Pixmap::new(w as u32, h as u32) else { return };
        let unit = self.win.window().scale_factor();
        let e = &x.live;
        match &lot.desk {
            None => pd::draw_kept(&mut on, p, e, pd::fit(e, e.crop, w, h), None),
            Some(d) if d.tool == Tool::Crop => pd::draw_crop(&mut on, p, e, self.view(e, d), unit),
            Some(d) => {
                let view = self.view(e, d);
                pd::draw_kept(&mut on, p, e, view, d.picked.filter(|_| d.typing));
                if let Some(a) = handles(e, d, view, unit) {
                    pd::draw_pick(&mut on, a, unit);
                }
            }
        }
        self.win.set_canvas(pd::shown(&on));
    }

    fn after(self: &Rc<Self>) {
        self.controls();
        self.draw();
    }

    /// Works on the photo on screen with the open tool.
    fn with(self: &Rc<Self>, f: impl FnOnce(&mut Item, &mut Desk)) {
        {
            let mut lot = self.lot.borrow_mut();
            let Lot { items, at, desk, .. } = &mut *lot;
            let (Some(x), Some(d)) = (items.get_mut(*at), desk.as_mut()) else { return };
            f(x, d);
        }
        self.after();
    }

    fn open_tool(self: &Rc<Self>, name: &str) {
        {
            let mut lot = self.lot.borrow_mut();
            let at = lot.at;
            let Some(x) = lot.items.get(at).filter(|x| x.editable()) else { return };
            let tool = match name { "crop" => Tool::Crop, "draw" => Tool::Draw, "text" => Tool::Text, _ => Tool::Hide };
            lot.desk = Some(Desk {
                tool,
                before: x.history.clone(),
                colour: if tool == Tool::Text { 0 } else { 2 },
                pen: 0,
                ink: 25,
                words: 30,
                boxed: false,
                hide: HideKind::Pixels,
                ratio: 0,
                picked: None,
                typing: false,
                zoom: Affine::shift(0.0, 0.0),
                act: Act::Nothing,
                start: pt(0.0, 0.0),
                moved: false,
            });
        }
        // the canvas may get another size first
        self.controls();
        let me = Rc::downgrade(self);
        slint::Timer::single_shot(Duration::from_millis(30), move || {
            if let Some(s) = me.upgrade() {
                s.with(|x, d| {
                    if d.tool == Tool::Text && !d.typing && !x.live.marks.iter().any(|m| matches!(m, Mark::Words(_))) {
                        let e = &x.live;
                        let middle = e.to_frame().inverse().map(pt(e.crop.mid().x * e.frame_w(), e.crop.mid().y * e.frame_h()));
                        type_at(x, d, middle);
                    }
                });
            }
        });
    }

    /// ✓ keeps what the tool did, ✕ goes back to how the photo was.
    fn end_tool(self: &Rc<Self>, keep: bool) {
        {
            let mut lot = self.lot.borrow_mut();
            let Lot { items, at, desk, .. } = &mut *lot;
            let (Some(x), Some(mut d)) = (items.get_mut(*at), desk.take()) else { return };
            if keep {
                end_typing(x, &mut d);
                x.history.push(x.live.clone());
            } else {
                x.history = d.before;
                x.live = x.history.now().clone();
            }
        }
        self.strip();
        self.after();
    }

    fn pointer(self: &Rc<Self>, what: i32, x: f32, y: f32) {
        let one = self.win.window().scale_factor();
        let at = pt(x * one, y * one);
        let view = {
            let lot = self.lot.borrow();
            let (Some(x), Some(d)) = (lot.items.get(lot.at), &lot.desk) else { return };
            self.view(&x.live, d)
        };
        self.with(|x, d| match what {
            0 => press(x, d, view, at, one),
            1 => {
                d.moved |= at.far(d.start) > 3.0 * one;
                if d.moved {
                    drag(x, d, view, at);
                }
            }
            _ => release(x, d, view),
        });
    }

    fn wheel(self: &Rc<Self>, by: f32, x: f32, y: f32) {
        let one = self.win.window().scale_factor();
        let (w, h) = self.size.get();
        self.with(|_, d| {
            let s = (d.zoom.a * if by > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(1.0, 6.0);
            let k = s / d.zoom.a;
            let to = |at: f32, e: f32, side: f32| (at + (e - at) * k).clamp(side - side * s, 0.0);
            d.zoom = Affine { a: s, b: 0.0, c: 0.0, d: s, e: to(x * one, d.zoom.e, w), f: to(y * one, d.zoom.f, h) };
        });
    }

    fn drop_item(self: &Rc<Self>, i: usize) {
        let to = {
            let mut lot = self.lot.borrow_mut();
            if lot.items.len() < 2 || i >= lot.items.len() {
                return;
            }
            lot.items.remove(i);
            if lot.at > i || lot.at >= lot.items.len() { lot.at - 1 } else { lot.at }
        };
        self.show(to);
    }

    /// The video on screen: changes its part or its sound, and has the player follow.
    fn film(self: &Rc<Self>, f: impl FnOnce(&mut Film, &Player)) {
        {
            let mut lot = self.lot.borrow_mut();
            let Lot { items, at, player, .. } = &mut *lot;
            let (Some(x), Some(p)) = (items.get_mut(*at).and_then(|x| x.film.as_mut()), player.as_ref()) else { return };
            f(x, p);
        }
        self.controls();
    }

    /// Shows the picture at this place, not more often than the player can follow.
    fn seek(self: &Rc<Self>, to: f32) {
        self.win.set_position(to);
        if self.seeking.running() {
            return;
        }
        let me = Rc::downgrade(self);
        self.seeking.start(slint::TimerMode::SingleShot, Duration::from_millis(90), move || {
            if let Some(s) = me.upgrade() {
                if let Some(p) = &s.lot.borrow().player {
                    p.send(Cmd::Seek(s.win.get_position()));
                }
            }
        });
    }

    fn cut_moved(self: &Rc<Self>, which: i32, to: f32) {
        let mut show = None;
        self.film(|f, p| {
            let l = f.look.length;
            let t = to as f64 * l;
            let least = LEAST.min(l);
            if which == 0 {
                // a copied video starts on a key frame: the nearest one
                let near = f.look.keys.iter().copied().filter(|k| *k <= (f.to - least).max(f.look.keys[0])).min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()));
                if let Some(k) = near.filter(|k| *k != f.from) {
                    f.from = k;
                    show = Some(k);
                }
            } else {
                f.to = t.clamp((f.from + least).min(l), l);
                show = Some((f.to - 0.05).max(f.from));
            }
            if let Some(s) = &mut show {
                *s /= l;
            }
            p.send(Cmd::Range(f.from, f.to));
        });
        if let Some(s) = show {
            if self.win.get_playing() {
                self.toggle();
            }
            self.seek(s as f32);
        }
    }

    fn toggle(&self) {
        if let Some(p) = &self.lot.borrow().player {
            p.send(Cmd::Toggle);
        }
    }

    fn leave(self: &Rc<Self>) {
        let tool = self.lot.borrow().desk.is_some();
        if tool {
            self.end_tool(false);
        } else if self.lot.borrow().items.iter().any(Item::changed) {
            self.win.set_asking(true);
        } else {
            self.close();
        }
    }

    fn close(&self) {
        self.lot.borrow_mut().player = None;
        self.seeking.stop();
        let _ = self.win.hide();
        let id = self.id;
        // not while one of its own callbacks still runs
        slint::Timer::single_shot(Duration::ZERO, move || OPEN.with(|o| o.borrow_mut().retain(|s| s.id != id)));
    }

    fn send(self: &Rc<Self>) {
        self.end_tool(true);
        let hd = self.win.get_hd();
        let caption = self.win.get_caption().trim().to_string();
        let items: Vec<Going> = std::mem::take(&mut self.lot.borrow_mut().items)
            .into_iter()
            .map(|x| {
                let how = match &x.film {
                    Some(f) if f.cut() => How::Cut(f.from, f.to, f.mute, hd),
                    _ if x.photo && !x.live.untouched() => How::Edited(Box::new(x.live.clone()), hd),
                    _ if x.photo => How::Photo(hd),
                    _ if x.video => How::Video(hd),
                    _ => How::AsIs,
                };
                Going { source: x.source, name: x.name, mime: x.mime, how }
            })
            .collect();
        self.close();
        let room = self.room.clone();
        ui(move |app| {
            let Some(s) = app.session() else { return };
            tokio::spawn(async move {
                for (i, g) in items.into_iter().enumerate() {
                    let name = g.name.clone();
                    let words = Some(caption.as_str()).filter(|c| i == 0 && !c.is_empty());
                    let (to, what) = (room.clone(), name.clone());
                    // Seen by the others from here on: a video can take a while to be made smaller before any of it goes out.
                    let size = match &g.source {
                        Source::File(p) => std::fs::metadata(p).map_or(0, |m| m.len()),
                        Source::Made(m) => std::fs::metadata(&m.0).map_or(0, |m| m.len()),
                        Source::Bytes(b) => b.len() as u64,
                    };
                    let _seen = s.sending(&room, hearth_core::sending::kind_of(&g.name, &g.mime, size as i64));
                    let made = tokio::task::spawn_blocking(move || {
                        let at = Cell::new(None);
                        let made = g.make(&|done| {
                            let now = (done * 100.0) as u32;
                            if at.replace(Some(now)) != Some(now) {
                                notice(&to, format!("Compressing {what}: {now}%"));
                            }
                        });
                        if at.get().is_some() {
                            notice(&to, String::new());
                        }
                        made
                    })
                    .await.unwrap_or_else(|_| Err("it could not be prepared.".into()));
                    // A big file goes in pieces, and says how far it is.
                    let shown = std::sync::atomic::AtomicBool::new(false);
                    let progress = |done: u64, size: u64| {
                        shown.store(true, std::sync::atomic::Ordering::Relaxed);
                        notice(&room, format!("Sending {name}: {}%", done * 100 / size.max(1)));
                    };
                    let r = match made {
                        Ok((source, name, mime)) => {
                            // a file made for this has to stay until it is sent
                            let _made = match &source {
                                Source::Made(m) => Some(m.clone()),
                                _ => None,
                            };
                            let content: UploadSource = match source {
                                Source::File(p) => p.into(),
                                Source::Made(m) => m.0.clone().into(),
                                Source::Bytes(b) => Arc::unwrap_or_clone(b).into(),
                            };
                            s.send_file_with(&room, content, &name, &mime, words, &progress).await.map_err(|e| friendly(&e))
                        }
                        Err(e) => Err(e),
                    };
                    if shown.into_inner() {
                        notice(&room, String::new());
                    }
                    match r {
                        Ok(_) => crate::sounds::play(crate::sounds::Kind::Out),
                        Err(why) => notice(&room, format!("{name} was not sent: {why}")),
                    }
                }
            });
        });
    }
}

/// The strip above the chat's messages.
fn notice(room: &str, words: String) {
    let room = room.to_string();
    ui(move |app| {
        if let Some(c) = app.convs.borrow().get(&room).cloned() {
            c.win.set_notice(words.into());
        }
    });
}

enum How {
    AsIs,
    Photo(bool),
    Edited(Box<PhotoEdit>, bool),
    Video(bool),
    Cut(f64, f64, bool, bool),
}

struct Going {
    source: Source,
    name: String,
    mime: String,
    how: How,
}

impl Going {
    /// What really goes: its bytes, name and kind. An edit that fails is an error, never the original instead: something may have been cut off
    /// or covered for a reason.
    fn make(self, compressing: &dyn Fn(f64)) -> Result<(Source, String, String), String> {
        let read = || self.source.read().map_err(|_| "it can't be read any more.".to_string());
        let jpeg = |b: Vec<u8>| {
            let stem = self.name.rsplit_once('.').map_or(self.name.as_str(), |n| n.0);
            (Source::Bytes(Arc::new(b)), format!("{stem}.jpg"), "image/jpeg".to_string())
        };
        match &self.how {
            How::AsIs => {}
            How::Photo(hd) => {
                if let Some(b) = pd::shrink(&read()?, *hd) {
                    return Ok(jpeg(b));
                }
            }
            How::Edited(e, hd) => return pd::render(&read()?, e, *hd).map(jpeg).ok_or_else(|| "it could not be edited.".into()),
            // One that can't be opened, or comes out no smaller, goes as it is.
            How::Video(hd) => {
                let b = read()?;
                if let Some(m) = self.smaller(&b, *hd, None, false, compressing) {
                    return Ok(m);
                }
            }
            How::Cut(from, to, mute, hd) => {
                let b = read()?;
                if let Some(m) = self.smaller(&b, *hd, Some((*from, *to)), *mute, compressing) {
                    return Ok(m);
                }
                let b = crate::video_cut::cut(&b, *from, *to, *mute).map_err(|e| {
                    log::warn!("cut: {e:#}");
                    "it could not be cut.".to_string()
                })?;
                return Ok((Source::Bytes(Arc::new(b)), self.name, self.mime));
            }
        }
        Ok((self.source, self.name, self.mime))
    }

    /// A video brought down to the chosen quality, as Android does it (MediaCompressor.kt). None when that would not help or did not work.
    fn smaller(&self, b: &[u8], hd: bool, part: Option<(f64, f64)>, mute: bool, compressing: &dyn Fn(f64)) -> Option<(Source, String, String)> {
        match crate::video::shrinks(b, hd) {
            Ok(true) => {}
            Ok(false) => return None,
            Err(e) => {
                log::warn!("compress {}: {e:#}", self.mime);
                return None;
            }
        }
        let made = Made::new().map_err(|e| log::warn!("compress: {e}")).ok()?;
        if let Err(e) = crate::video::shrink(b, hd, part, mute, &made.0, compressing) {
            log::warn!("compress {}: {e:#}", self.mime);
            return None;
        }
        let size = std::fs::metadata(&made.0).map_or(0, |m| m.len());
        if size == 0 || (part.is_none() && size >= b.len() as u64) {
            return None;
        }
        let stem = self.name.rsplit_once('.').map_or(self.name.as_str(), |n| n.0);
        Some((Source::Made(Arc::new(made)), format!("{stem}.mp4"), "video/mp4".into()))
    }
}

// ---------------------------------------------------------------- the tools, the same rules as Android's EditDesk.kt

fn words(e: &PhotoEdit, i: Option<usize>) -> Option<&Words> {
    match e.marks.get(i?)? {
        Mark::Words(w) => Some(w),
        _ => None,
    }
}

fn words_area(e: &PhotoEdit, m: &Words, view: Affine) -> Area {
    crate::photo_words::space(m, (view * e.to_frame()).map(m.at), view.size(), e.frame_w() * e.crop.w() * view.size())
}

/// The outline of what is picked; its lower right corner is the resize knob.
fn handles(e: &PhotoEdit, d: &Desk, view: Affine, unit: f32) -> Option<Area> {
    match (e.marks.get(d.picked?)?, d.tool) {
        (Mark::Words(w), Tool::Text) if !d.typing && !w.text.trim().is_empty() => Some(words_area(e, w, view).grown(3.0 * unit)),
        (Mark::Hide { corners, .. }, Tool::Hide) => {
            let to = view * e.to_frame();
            Some(Area::around(&corners.iter().map(|p| to.map(*p)).collect::<Vec<_>>()))
        }
        _ => None,
    }
}

fn type_at(x: &mut Item, d: &mut Desk, at: Pt) {
    let size = word_size(d.words) * x.live.reach();
    x.live.marks.push(Mark::Words(Words { at, text: String::new(), size, color: COLOURS[d.colour], boxed: d.boxed }));
    d.picked = Some(x.live.marks.len() - 1);
    d.typing = true;
}

/// Words left empty are taken off again.
fn end_typing(x: &mut Item, d: &mut Desk) {
    if !d.typing {
        return;
    }
    d.typing = false;
    if words(&x.live, d.picked).is_none_or(|w| w.text.trim().is_empty()) {
        take_off(x, d);
    }
    x.history.push(x.live.clone());
}

fn take_off(x: &mut Item, d: &mut Desk) {
    if let Some(i) = d.picked.take().filter(|i| *i < x.live.marks.len()) {
        x.live.marks.remove(i);
    }
}

fn change_words(x: &mut Item, d: &Desk, f: impl FnOnce(&mut Words)) -> bool {
    match d.picked.and_then(|i| x.live.marks.get_mut(i)) {
        Some(Mark::Words(w)) => {
            f(w);
            true
        }
        _ => false,
    }
}

/// A mark that grows with the drag: new at first, then the same one again.
fn stroke(x: &mut Item, d: &mut Desk, m: Mark, first: bool) {
    if first {
        x.live.marks.push(m);
        d.picked = Some(x.live.marks.len() - 1);
    } else if let Some(old) = d.picked.and_then(|i| x.live.marks.get_mut(i)) {
        *old = m;
    }
}

fn press(x: &mut Item, d: &mut Desk, view: Affine, at: Pt, unit: f32) {
    d.start = at;
    d.moved = false;
    d.act = Act::Nothing;
    if d.typing {
        // a click beside the words only ends the typing
        end_typing(x, d);
        return;
    }
    let grab = 16.0 * unit;
    let e = &x.live;
    let to = view * e.to_frame();
    let picked = handles(e, d, view, unit);
    let knob = |a: &Area| at.far(pt(a.r, a.b)) < grab;
    d.act = match d.tool {
        Tool::Crop => {
            let c = pd::crop_area(e, view);
            let side = |v: f32, lo: f32, hi: f32| {
                let (l, h) = ((v - lo).abs(), (v - hi).abs());
                if l.min(h) < grab { Some(if l < h { -1 } else { 1 }) } else if v > lo && v < hi { Some(0) } else { None }
            };
            match (side(at.x, c.l, c.r), side(at.y, c.t, c.b)) {
                (Some(gx), Some(gy)) => Act::Crop { grip: (gx, gy), from: e.crop, locked: e.locked(RATIOS[d.ratio]) },
                _ => Act::Nothing,
            }
        }
        Tool::Draw => Act::Ink { points: vec![to.inverse().map(at)], first: true },
        Tool::Hide => match (picked, d.picked.and_then(|i| e.marks.get(i))) {
            (Some(a), Some(_)) if knob(&a) => Act::SizeCover { corner: pt(a.l, a.t) },
            (Some(a), Some(Mark::Hide { corners, .. })) if a.has(at) => Act::MoveCover { was: corners.clone() },
            _ => {
                let hit = e.marks.iter().rposition(|m| matches!(m, Mark::Hide { corners, .. } if Area::around(&corners.iter().map(|p| to.map(*p)).collect::<Vec<_>>()).has(at)));
                Act::Cover { hit, first: true }
            }
        },
        Tool::Text => match (picked, words(e, d.picked)) {
            (Some(a), Some(w)) if knob(&a) => Act::SizeWords { was: w.clone(), middle: a.mid() },
            _ => match e.marks.iter().rposition(|m| matches!(m, Mark::Words(w) if words_area(e, w, view).grown(grab / 3.0).has(at))) {
                None => Act::Beside,
                Some(i) => {
                    let again = d.picked == Some(i);
                    d.picked = Some(i);
                    let w = words(e, d.picked).cloned().expect("just found");
                    d.colour = COLOURS.iter().position(|c| *c == w.color).unwrap_or(d.colour);
                    d.boxed = w.boxed;
                    d.words = word_place(w.size / e.reach());
                    Act::MoveWords { at: to.map(w.at), was: w, again }
                }
            },
        },
    };
}

fn drag(x: &mut Item, d: &mut Desk, view: Affine, at: Pt) {
    let to = view * x.live.to_frame();
    let back = to.inverse();
    let (dx, dy) = (at.x - d.start.x, at.y - d.start.y);
    let cover = |a: Pt, b: Pt| corners(a, b).into_iter().map(|p| back.map(p)).collect::<Vec<_>>();
    match std::mem::replace(&mut d.act, Act::Nothing) {
        Act::Crop { grip, from, locked } => {
            x.live.crop = drag_crop(from, grip, dx / (x.live.frame_w() * view.size()), dy / (x.live.frame_h() * view.size()), locked);
            d.act = Act::Crop { grip, from, locked };
        }
        Act::Ink { mut points, first } => {
            points.push(back.map(at));
            let m = ink(x, d, &points, &back, at);
            stroke(x, d, m, first);
            d.act = Act::Ink { points, first: false };
        }
        Act::Cover { hit, first } => {
            let m = Mark::Hide { corners: cover(d.start, at), kind: d.hide };
            stroke(x, d, m, first);
            d.act = Act::Cover { hit, first: false };
        }
        Act::SizeCover { corner } => {
            if let Some(Mark::Hide { corners, .. }) = d.picked.and_then(|i| x.live.marks.get_mut(i)) {
                *corners = cover(corner, at);
            }
            d.act = Act::SizeCover { corner };
        }
        Act::MoveCover { was } => {
            if let Some(Mark::Hide { corners, .. }) = d.picked.and_then(|i| x.live.marks.get_mut(i)) {
                *corners = was.iter().map(|p| to.map(*p)).map(|p| back.map(pt(p.x + dx, p.y + dy))).collect();
            }
            d.act = Act::MoveCover { was };
        }
        Act::SizeWords { was, middle } => {
            let reach = x.live.reach();
            let size = (was.size * at.far(middle) / d.start.far(middle).max(1.0)).clamp(word_size(0) * reach, word_size(100) * reach);
            d.words = word_place(size / reach);
            change_words(x, d, |w| w.size = size);
            d.act = Act::SizeWords { was, middle };
        }
        Act::MoveWords { was, at: from, again } => {
            change_words(x, d, |w| w.at = back.map(pt(from.x + dx, from.y + dy)));
            d.act = Act::MoveWords { was, at: from, again };
        }
        other => d.act = other,
    }
}

fn ink(x: &Item, d: &Desk, points: &[Pt], back: &Affine, at: Pt) -> Mark {
    let width = ink_width(d.ink) * x.live.reach();
    // boxes and rings lie straight on the screen, also on a photo that was straightened
    let (lines, closed) = match d.pen {
        2 => (arrow(points[0], back.map(at), width), false),
        3 => (vec![corners(d.start, at).into_iter().map(|p| back.map(p)).collect()], true),
        4 => (vec![ring(d.start, at).into_iter().map(|p| back.map(p)).collect()], true),
        _ => (vec![points.to_vec()], false),
    };
    Mark::Ink { lines, closed, width, color: COLOURS[d.colour], marker: d.pen == 1 }
}

fn release(x: &mut Item, d: &mut Desk, view: Affine) {
    let back = (view * x.live.to_frame()).inverse();
    match std::mem::replace(&mut d.act, Act::Nothing) {
        Act::Ink { points, .. } => {
            // a click with a pen leaves a dot
            if !d.moved && d.pen < 2 {
                let m = ink(x, d, &points, &back, d.start);
                stroke(x, d, m, true);
            }
            d.picked = None;
        }
        Act::Cover { hit, .. } if !d.moved => {
            d.picked = hit;
            if let Some(Mark::Hide { kind, .. }) = hit.and_then(|i| x.live.marks.get(i)) {
                d.hide = *kind;
            }
        }
        Act::MoveWords { again: true, .. } if !d.moved => {
            d.typing = true;
            return;
        }
        Act::Beside if !d.moved => {
            if d.picked.take().is_none() {
                type_at(x, d, back.map(d.start));
                return;
            }
        }
        _ => {}
    }
    x.history.push(x.live.clone());
}

fn wire(s: &Rc<Sender>) {
    macro_rules! on {
        ($set:ident, |$s:ident $(, $a:ident)*| $body:expr) => {{
            let w = Rc::downgrade(s);
            s.win.$set(move |$($a),*| {
                if let Some($s) = w.upgrade() { $body; }
            });
        }};
    }
    on!(on_laid_out, |s, w, h| {
        let one = s.win.window().scale_factor();
        s.size.set(((w * one).round().max(1.0), (h * one).round().max(1.0)));
        if let Some(p) = &s.lot.borrow().player {
            p.send(Cmd::Size((w * one) as u32, (h * one) as u32));
        }
        s.after();
    });
    on!(on_touched, |s, what, x, y| s.pointer(what, x, y));
    on!(on_wheel, |s, by, x, y| s.wheel(by, x, y));
    on!(on_open_tool, |s, t| s.open_tool(&t));
    on!(on_end_tool, |s, keep| s.end_tool(keep));
    on!(on_undo, |s| s.with(|x, d| {
        end_typing(x, d);
        d.picked = None;
        x.history.undo();
        x.live = x.history.now().clone();
    }));
    on!(on_redo, |s| s.with(|x, d| {
        end_typing(x, d);
        d.picked = None;
        x.history.redo();
        x.live = x.history.now().clone();
    }));
    on!(on_turn_left, |s| s.with(|x, d| {
        x.live.turn_left();
        if let Some(r) = RATIOS[d.ratio] {
            x.live.crop_to(r);
        }
        x.history.push(x.live.clone());
    }));
    on!(on_flip, |s| s.with(|x, _| {
        x.live.flip_over();
        x.history.push(x.live.clone());
    }));
    on!(on_pick_ratio, |s, i| s.with(|x, d| {
        d.ratio = i as usize;
        if let Some(r) = RATIOS[d.ratio] {
            x.live.crop_to(r);
        }
        x.history.push(x.live.clone());
    }));
    on!(on_turn, |s, a| s.with(|x, _| x.live.angle = if a.abs() < 0.7 { 0.0 } else { a }));
    on!(on_turned, |s| s.with(|x, _| x.history.push(x.live.clone())));
    on!(on_pick_colour, |s, i| s.with(|x, d| {
        d.colour = i as usize;
        if change_words(x, d, |w| w.color = COLOURS[i as usize]) && !d.typing {
            x.history.push(x.live.clone());
        }
    }));
    on!(on_pick_pen, |s, i| s.with(|_, d| d.pen = i));
    on!(on_pick_size, |s, v| s.with(|x, d| {
        if d.tool == Tool::Text {
            d.words = v;
            let size = word_size(v) * x.live.reach();
            change_words(x, d, |w| w.size = size);
        } else {
            d.ink = v;
        }
    }));
    on!(on_size_picked, |s| s.with(|x, d| if !d.typing {
        x.history.push(x.live.clone())
    }));
    on!(on_pick_boxed, |s, i| s.with(|x, d| {
        d.boxed = i == 1;
        if change_words(x, d, |w| w.boxed = i == 1) && !d.typing {
            x.history.push(x.live.clone());
        }
    }));
    on!(on_pick_hiding, |s, i| s.with(|x, d| {
        d.hide = [HideKind::Pixels, HideKind::Blur, HideKind::Black][i as usize];
        if let Some(Mark::Hide { kind, .. }) = d.picked.and_then(|i| x.live.marks.get_mut(i)) {
            *kind = d.hide;
            x.history.push(x.live.clone());
        }
    }));
    on!(on_typed_changed, |s, t| s.with(|x, d| {
        change_words(x, d, |w| w.text = t.to_string());
    }));
    on!(on_typing_done, |s| s.with(end_typing));
    on!(on_remove_picked, |s| s.with(|x, d| {
        take_off(x, d);
        x.history.push(x.live.clone());
    }));
    on!(on_pick, |s, i| s.show(i as usize));
    on!(on_drop, |s, i| s.drop_item(i as usize));
    on!(on_add, |s| {
        let id = s.id;
        tokio::spawn(async move {
            let l = choose(true).await;
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(s) = find(id).filter(|_| !l.is_empty()) {
                    s.add(l);
                }
            });
        });
    });
    on!(on_send, |s| s.send());
    on!(on_leave, |s| s.leave());
    on!(on_discard, |s| s.close());
    on!(on_toggle_play, |s| s.toggle());
    on!(on_seek, |s, to| s.seek(to));
    on!(on_cut_moved, |s, which, to| s.cut_moved(which, to));
    on!(on_cut_done, |s| {
        let mut from = 0.0;
        s.film(|f, _| from = f.from / f.look.length);
        s.seek(from as f32);
    });
    on!(on_mute, |s| s.film(|f, p| {
        f.mute = !f.mute;
        p.send(Cmd::Mute(f.mute));
    }));
    let w = Rc::downgrade(s);
    s.win.window().on_close_requested(move || {
        if let Some(s) = w.upgrade() {
            // closing the window is leaving it: the tool first ends, then what was changed is asked about
            s.end_tool(true);
            s.leave();
        }
        slint::CloseRequestResponse::KeepWindowShown
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn going(bytes: &[u8], name: &str, how: How) -> Result<(Vec<u8>, String, String), String> {
        let mime = mime_guess::from_path(name).first_or_octet_stream().to_string();
        Going { source: Source::Bytes(Arc::new(bytes.to_vec())), name: name.into(), mime, how }.make(&|_| {}).map(|(s, n, m)| (s.read().unwrap().to_vec(), n, m))
    }

    /// What really goes for each choice, and that an edit that can't be made never lets the original go.
    #[test]
    fn what_goes() {
        let photo = image::RgbImage::from_fn(3000, 2000, |x, y| image::Rgb([(x * y % 255) as u8, (x / 12) as u8, (y / 8) as u8]));
        let mut b = std::io::Cursor::new(vec![]);
        photo.write_to(&mut b, image::ImageFormat::Png).unwrap();
        let b = b.into_inner();
        let size = |b: &[u8]| {
            let p = image::load_from_memory(b).unwrap();
            (p.width(), p.height())
        };
        let (small, name, mime) = going(&b, "a.b.png", How::Photo(false)).unwrap();
        assert_eq!((size(&small), name.as_str(), mime.as_str()), ((2048, 1365), "a.b.jpg", "image/jpeg"));
        let (hd, ..) = going(&b, "a.png", How::Photo(true)).unwrap();
        assert_eq!(size(&hd), (3000, 2000));
        assert!(small.len() < hd.len());
        let mut e = PhotoEdit::new(1.0, 2.0 / 3.0);
        e.crop_to(1.0);
        let (square, ..) = going(&b, "a.png", How::Edited(Box::new(e.clone()), false)).unwrap();
        assert_eq!(size(&square), (2000, 2000));
        assert_eq!(going(b"GIF89a...", "a.gif", How::Photo(false)).unwrap().0, b"GIF89a...");
        assert!(going(b"broken", "a.jpg", How::Edited(Box::new(e), true)).is_err());
        assert_eq!(going(b"broken", "a.mp4", How::Video(false)).unwrap().0, b"broken");
        assert!(going(b"broken", "a.mp4", How::Cut(0.0, 1.0, true, false)).is_err());
    }

    /// A real video (HEARTH_VIDEOS, see video.rs): whole and cut it goes smaller, and the file made for it is gone once it is sent.
    #[test]
    fn a_video_goes_smaller() {
        let Ok(dir) = std::env::var("HEARTH_VIDEOS") else { return };
        let from = std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.is_file()).max_by_key(|p| std::fs::metadata(p).unwrap().len()).unwrap();
        let size = std::fs::metadata(&from).unwrap().len();
        for how in [How::Video(false), How::Cut(0.5, 2.0, true, false)] {
            let far = Cell::new(0.0);
            let g = Going { source: Source::File(from.clone()), name: "a.b.mov".into(), mime: "video/quicktime".into(), how };
            let (s, name, mime) = g.make(&|d| far.set(d)).unwrap();
            assert_eq!((name.as_str(), mime.as_str()), ("a.b.mp4", "video/mp4"));
            assert!(far.get() > 0.5, "it says how far it is");
            let Source::Made(m) = &s else { panic!("nothing was made") };
            let at = m.0.clone();
            assert!(std::fs::metadata(&at).unwrap().len() * 2 < size);
            drop(s);
            assert!(!at.exists());
        }
    }
}
