//! The shared media window of a chat (ui/shared.slint): photos and videos, files, and voice messages, newest first by month.
//! The rows are laid out here and the window only holds the ones in view, so pictures load as they are scrolled to.
use crate::app::App;
use crate::media::{self, Kind, Media, Thumb};
use crate::{ShCell as SharedCell, ShRow as SharedRow, SharedWindow};
use chrono::{Local, TimeZone};
use slint::{ComponentHandle, Global, Model, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

const GAP: f32 = 4.0;
/// Rows this far outside the window are kept ready.
const MARGIN: f32 = 300.0;

enum What {
    Month(String),
    Cells(Vec<usize>),
    File(usize),
    Voice(usize),
}

struct Line {
    y: f32,
    h: f32,
    what: What,
}

struct Shared {
    win: SharedWindow,
    media: Rc<Media>,
    lines: RefCell<Vec<Line>>,
    /// which lines the window holds now
    range: RefCell<Range<usize>>,
    rows: Rc<VecModel<SharedRow>>,
    /// width, height and scroll offset of the list
    view: Cell<(f32, f32, f32)>,
    columns: Cell<usize>,
    voice: RefCell<crate::voice::PlayState>,
    tick: slint::Timer,
}

thread_local! {
    static OPEN: RefCell<HashMap<String, Rc<Shared>>> = RefCell::new(HashMap::new());
}

fn of(room: &str) -> Option<Rc<Shared>> {
    OPEN.with(|o| o.borrow().get(room).cloned())
}

fn when(ms: i64) -> chrono::DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now)
}

/// The window's own look follows the app's (theme, accent, density).
pub fn each_window(f: impl Fn(crate::H<'_>, crate::T<'_>)) {
    OPEN.with(|o| {
        for s in o.borrow().values() {
            f(crate::H::get(&s.win), crate::T::get(&s.win));
        }
    });
}

pub fn close_all() {
    for (_, s) in OPEN.with(|o| std::mem::take(&mut *o.borrow_mut())) {
        let _ = s.win.hide();
    }
}

/// Opens (or brings forward) what was shared in a chat.
pub fn open(app: &Rc<App>, room: &str, title: &str) {
    if let Some(s) = of(room) {
        crate::front::raise(&s.win);
        s.media.refresh(app);
        return;
    }
    let Ok(win) = SharedWindow::new() else { return };
    win.set_heading(format!("Shared with {title}").into());
    let s = Rc::new(Shared {
        win,
        media: media::of(room),
        lines: RefCell::default(),
        range: RefCell::new(0..0),
        rows: Rc::new(VecModel::default()),
        view: Cell::new((636.0, 480.0, 0.0)),
        columns: Cell::new(0),
        voice: RefCell::default(),
        tick: slint::Timer::default(),
    });
    s.win.set_rows(ModelRc::from(s.rows.clone()));
    wire(app, &s);
    OPEN.with(|o| o.borrow_mut().insert(room.to_string(), s.clone()));
    app.apply_theme();
    crate::front::raise(&s.win);
    s.lay_out(app);
    s.media.refresh(app);
}

fn wire(app: &Rc<App>, s: &Rc<Shared>) {
    let room = s.media.room.clone();
    let close = {
        let room = room.clone();
        move || {
            let gone = OPEN.with(|o| o.borrow_mut().remove(&room));
            if let Some(s) = gone {
                s.tick.stop();
                let _ = s.win.hide();
            }
        }
    };
    s.win.on_close_shared(close.clone());
    s.win.window().on_close_requested(move || {
        close();
        slint::CloseRequestResponse::HideWindow
    });
    macro_rules! on {
        ($set:ident, |$s:ident, $app:ident $(, $a:ident)*| $body:expr) => {{
            let (w, a) = (Rc::downgrade(s), Rc::downgrade(app));
            s.win.$set(move |$($a),*| {
                if let (Some($s), Some($app)) = (w.upgrade(), a.upgrade()) { $body; }
            });
        }};
    }
    on!(on_pick_tab, |s, app, i| {
        s.win.set_tab(i);
        s.win.invoke_to_top();
        let (w, h, _) = s.view.get();
        s.view.set((w, h, 0.0));
        s.lay_out(&app);
    });
    on!(on_moved, |s, app, w, h, y| s.moved(&app, w, h, y));
    on!(on_retry, |s, app| {
        s.media.load(&app);
        s.state();
    });
    on!(on_open_item, |s, app, i| s.open_item(&app, i as usize));
    on!(on_save_item, |s, app, i| {
        if let Some(m) = s.item(i as usize) {
            crate::convo::open_file(&app, &s.media.room, m.attachment, true);
        }
    });
    on!(on_seek_item, |s, app, i, f| {
        let _ = &app;
        if let Some(id) = s.item(i as usize).and_then(|m| m.attachment.id) {
            let p = crate::voice::player();
            if p.state().id == id {
                p.seek(f);
            }
        }
    });
    let w = Rc::downgrade(s);
    s.tick.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
        if let Some(s) = w.upgrade() {
            s.voice_tick();
        }
    });
}

/// The list grew, shrank or could not be loaded.
pub fn list_changed(app: &Rc<App>, room: &str) {
    if let Some(s) = of(room) {
        s.lay_out(app);
    }
}

pub fn thumb_ready(app: &App, room: &str, id: &str) {
    let Some(s) = of(room) else { return };
    let items = s.media.items.borrow();
    for r in s.rows.iter().filter(|r| r.kind == "cells") {
        for (j, c) in r.cells.iter().enumerate() {
            if items.get(c.item as usize).is_some_and(|m| m.attachment.id.as_deref() == Some(id)) {
                r.cells.set_row_data(j, cell(app, room, c.item as usize, &items[c.item as usize]));
            }
        }
    }
}

/// A photo or video as the grid and the viewer's strip show it.
pub fn cell(app: &App, room: &str, item: usize, m: &hearth_core::models::MediaItem) -> SharedCell {
    let mut c = SharedCell { item: item as i32, video: media::kind(&m.attachment) == Kind::Video, sealed: m.attachment.is_encrypted(), ..Default::default() };
    match media::thumb(app, room, m) {
        Thumb::Loading => {}
        Thumb::Failed => c.failed = true,
        Thumb::Ready(p, secs) => {
            c.picture = p;
            c.has = true;
            if c.video && secs > 0.0 {
                c.length = crate::voice::clock(secs as f32).into();
            }
        }
    }
    c
}

/// The colour and word on a file's badge.
fn badge(name: &str) -> (String, slint::Color) {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).filter(|e| (1..=4).contains(&e.chars().count())).unwrap_or_else(|| "FILE".into());
    let rgb = match ext.as_str() {
        "PDF" => 0xD9534F,
        "ZIP" | "RAR" | "7Z" | "GZ" | "TAR" => 0xB9820B,
        "DOC" | "DOCX" | "ODT" | "RTF" => 0x3B6FE0,
        "XLS" | "XLSX" | "CSV" | "ODS" | "GPX" => 0x2E8E46,
        _ => 0x5E707D,
    };
    (ext, slint::Color::from_argb_encoded(0xFF000000 | rgb))
}

impl Shared {
    fn item(&self, i: usize) -> Option<hearth_core::models::MediaItem> {
        self.media.items.borrow().get(i).cloned()
    }

    fn open_item(&self, app: &Rc<App>, i: usize) {
        let Some(m) = self.item(i) else { return };
        match media::kind(&m.attachment) {
            Kind::Voice | Kind::Audio => crate::convo::play_voice(app, &self.media.room, m.attachment),
            Kind::File | Kind::Sticker => crate::convo::open_file(app, &self.media.room, m.attachment, true),
            _ => crate::viewer::open(app, &self.media.room, m),
        }
    }

    fn moved(&self, app: &App, w: f32, h: f32, y: f32) {
        let (old, _, _) = self.view.get();
        self.view.set((w, h, y));
        if (old - w).abs() > 0.5 {
            self.lay_out(app);
        } else {
            self.show_rows(app);
        }
    }

    /// Places every row of the chosen tab.
    fn lay_out(&self, app: &App) {
        let width = (self.view.get().0 - 24.0).max(200.0);
        let cols = (((width + GAP) / 128.0) as usize).max(3);
        let side = ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
        self.columns.set(cols);
        self.win.set_cell(side);
        let tab = self.win.get_tab();
        let me = app.me();
        let items = self.media.items.borrow();
        let mut lines: Vec<Line> = vec![];
        let mut y = 0.0;
        let mut month = String::new();
        for (i, m) in items.iter().enumerate() {
            let k = media::kind(&m.attachment);
            let here = match tab {
                0 => k.visual(),
                1 => k.document() || matches!(k, Kind::File | Kind::Audio),
                _ => k == Kind::Voice,
            };
            if !here || me.refuses(&m.attachment, m.user_id.as_deref(), m.created_at) {
                continue;
            }
            let label = when(m.created_at).format("%B %Y").to_string();
            if label != month {
                month = label.clone();
                lines.push(Line { y, h: 38.0, what: What::Month(label) });
                y += 38.0;
            }
            let (h, what) = match tab {
                0 => {
                    if let Some(Line { what: What::Cells(c), .. }) = lines.last_mut() {
                        if c.len() < cols {
                            c.push(i);
                            continue;
                        }
                    }
                    (side + GAP, What::Cells(vec![i]))
                }
                1 if k == Kind::Audio => (66.0, What::Voice(i)),
                1 => (56.0, What::File(i)),
                _ => (58.0, What::Voice(i)),
            };
            lines.push(Line { y, h, what });
            y += h;
        }
        drop(items);
        self.win.set_content(y + 12.0);
        *self.lines.borrow_mut() = lines;
        // everything may have moved: start the window's rows again
        self.rows.set_vec(vec![]);
        *self.range.borrow_mut() = 0..0;
        self.show_rows(app);
    }

    /// Gives the window the rows in view, and asks for older items near the end.
    fn show_rows(&self, app: &App) {
        let (_, h, top) = self.view.get();
        let want = {
            let lines = self.lines.borrow();
            let a = lines.partition_point(|l| l.y + l.h < top - MARGIN);
            let b = lines.partition_point(|l| l.y < top + h + MARGIN);
            a..b.max(a)
        };
        let have = self.range.borrow().clone();
        if want != have {
            if want.start >= have.end || want.end <= have.start {
                self.rows.set_vec(want.clone().map(|i| self.row(app, i)).collect::<Vec<_>>());
            } else {
                for _ in have.start..want.start {
                    self.rows.remove(0);
                }
                for _ in want.end..have.end {
                    self.rows.remove(self.rows.row_count() - 1);
                }
                for i in (want.start..have.start).rev() {
                    self.rows.insert(0, self.row(app, i));
                }
                for i in have.end..want.end {
                    self.rows.push(self.row(app, i));
                }
            }
            *self.range.borrow_mut() = want;
        }
        let end = self.lines.borrow().last().map(|l| l.y + l.h).unwrap_or(0.0);
        if top + h + 2.0 * MARGIN > end && !self.media.failed.get() {
            self.media.load(app);
        }
        self.state();
    }

    fn state(&self) {
        let none = self.lines.borrow().is_empty();
        self.win.set_loading(self.media.busy.get());
        self.win.set_error(if self.media.failed.get() { "Could not load what was shared.".into() } else { Default::default() });
        self.win.set_empty(match (none, self.win.get_tab()) {
            (false, _) => "",
            (_, 0) => "No photos or videos yet",
            (_, 1) => "No files yet",
            _ => "No voice messages yet",
        }.into());
    }

    fn row(&self, app: &App, i: usize) -> SharedRow {
        let lines = self.lines.borrow();
        let l = &lines[i];
        let items = self.media.items.borrow();
        let mut r = SharedRow { y: l.y, h: l.h, ..Default::default() };
        match &l.what {
            What::Month(m) => {
                r.kind = "month".into();
                r.label = m.into();
            }
            What::Cells(c) => {
                r.kind = "cells".into();
                r.cells = ModelRc::new(VecModel::from(c.iter().map(|&k| cell(app, &self.media.room, k, &items[k])).collect::<Vec<_>>()));
            }
            What::File(k) => {
                let m = &items[*k];
                r.kind = "file".into();
                r.item = *k as i32;
                let name = m.attachment.filename.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "File".into());
                let (word, fill) = badge(&name);
                r.badge = word.into();
                r.badge_fill = fill;
                r.name = name.into();
                r.detail = format!("{} · {}", crate::convo::size_text(m.attachment.size), who_when(app, m)).into();
            }
            What::Voice(k) => {
                let m = &items[*k];
                let file = media::kind(&m.attachment) == Kind::Audio;
                r.kind = if file { "audio" } else { "voice" }.into();
                r.name = m.attachment.filename.clone().unwrap_or_default().into();
                r.item = *k as i32;
                r.detail = who_when(app, m).into();
                voice_fields(&mut r, m, &crate::voice::player().state());
            }
        }
        r
    }

    /// Every 100 ms: the voice message that is playing (here or in the chat, it is the same one).
    fn voice_tick(&self) {
        if self.win.get_tab() == 0 {
            return;
        }
        let st = crate::voice::player().state();
        if st == *self.voice.borrow() {
            return;
        }
        let before = self.voice.replace(st.clone());
        let items = self.media.items.borrow();
        for i in 0..self.rows.row_count() {
            let Some(mut r) = self.rows.row_data(i).filter(|r| r.kind == "voice" || r.kind == "audio") else { continue };
            let Some(m) = items.get(r.item as usize) else { continue };
            let id = m.attachment.id.as_deref().unwrap_or("");
            if id == st.id || id == before.id {
                voice_fields(&mut r, m, &st);
                self.rows.set_row_data(i, r);
            }
        }
    }
}

fn who_when(app: &App, m: &hearth_core::models::MediaItem) -> String {
    use chrono::Datelike;
    let t = when(m.created_at);
    let day = if t.year() == Local::now().year() { t.format("%-d %b") } else { t.format("%-d %b %Y") };
    format!("{} · {day}", who(app, m))
}

/// Who shared it.
pub fn who(app: &App, m: &hearth_core::models::MediaItem) -> String {
    let id = m.user_id.clone().unwrap_or_default();
    if id == app.me_id() {
        return "You".into();
    }
    app.user(&id).map(|u| u.name().to_string()).unwrap_or_else(|| "Someone".into())
}

fn voice_fields(r: &mut SharedRow, m: &hearth_core::models::MediaItem, st: &crate::voice::PlayState) {
    let this = !st.id.is_empty() && m.attachment.id.as_deref() == Some(st.id.as_str());
    r.playing = this && st.playing;
    r.busy = this && st.loading;
    r.fraction = if this && st.dur > 0.0 { (st.pos / st.dur).clamp(0.0, 1.0) } else { 0.0 };
    let guess = if r.kind == "audio" { 0.0 } else { crate::voice::guess_secs(m.attachment.size, &m.attachment.real_mime().unwrap_or_default()) };
    r.time = if this && st.failed {
        "Could not play".into()
    } else if this && st.dur > 0.0 {
        format!("{} / {}", crate::voice::clock(st.pos), crate::voice::clock(st.dur)).into()
    } else if guess > 0.0 {
        crate::voice::clock(guess).into()
    } else if r.kind == "audio" {
        crate::convo::size_text(m.attachment.size).into()
    } else {
        Default::default()
    };
}
