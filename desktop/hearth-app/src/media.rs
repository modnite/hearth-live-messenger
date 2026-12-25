//! What was shared in a chat: the list the server keeps for each room, and small square pictures of the photos and videos in
//! it. The browser (shared.rs) and the viewer (viewer.rs) show the same list, so moving through one matches the other.
use crate::app::{ui, App};
use hearth_core::models::MediaItem;
use hearth_core::session::Session;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

const PAGE: usize = 200;
/// The side of a thumbnail in pixels.
const SIDE: u32 = 216;
/// Thumbnails kept (about 190 KB each).
const KEEP: usize = 300;
/// A sealed video has to be downloaded whole before it can be opened, so only small ones get a picture.
const SEALED_VIDEO_MAX: i64 = 40 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Photo,
    Gif,
    Video,
    /// Recorded in a Hearth app.
    Voice,
    /// A sound file someone sent.
    Audio,
    Pdf,
    Text,
    File,
    Sticker,
}

impl Kind {
    /// Photos, GIFs and videos: the first tab, and what the viewer moves through.
    pub fn visual(self) -> bool {
        matches!(self, Kind::Photo | Kind::Gif | Kind::Video)
    }
    /// Files the viewer can show as pages or text.
    pub fn document(self) -> bool {
        matches!(self, Kind::Pdf | Kind::Text)
    }
}

pub fn kind(a: &hearth_core::models::Attachment) -> Kind {
    let mime = a.real_mime().unwrap_or_default().to_ascii_lowercase();
    let name = a.filename.as_deref().unwrap_or("").to_ascii_lowercase();
    if name.starts_with("sticker-") && mime.starts_with("image/") {
        Kind::Sticker
    } else if mime == "image/gif" {
        Kind::Gif
    } else if matches!(mime.as_str(), "image/heic" | "image/heif" | "image/avif") {
        Kind::File // nothing in the app draws these
    } else if mime.starts_with("image/") {
        Kind::Photo
    } else if mime.starts_with("video/") {
        Kind::Video
    } else if mime.starts_with("audio/") {
        if a.is_voice() { Kind::Voice } else { Kind::Audio }
    } else if mime == "application/pdf" || name.ends_with(".pdf") {
        Kind::Pdf
    } else if mime.starts_with("text/") || mime == "application/json" || [".txt", ".md", ".log", ".csv", ".json"].iter().any(|e| name.ends_with(e)) {
        Kind::Text
    } else {
        Kind::File
    }
}

/// A shared file's name with nothing in it that could lead out of the folder it is saved in.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last.chars().map(|c| if c.is_control() || ":*?\"<>|".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim_matches(['.', ' ']).to_string();
    if clean.is_empty() { "file".into() } else { clean }
}

/// Everything shared in one chat, newest first, loaded a page at a time.
pub struct Media {
    pub room: String,
    pub items: RefCell<Vec<MediaItem>>,
    pub more: Cell<bool>,
    pub busy: Cell<bool>,
    pub failed: Cell<bool>,
}

thread_local! {
    static LISTS: RefCell<HashMap<String, Weak<Media>>> = RefCell::new(HashMap::new());
    static THUMBS: RefCell<Thumbs> = RefCell::new(Thumbs::default());
}

/// The list for a room; the browser and the viewer get the same one while either is open.
pub fn of(room: &str) -> Rc<Media> {
    LISTS.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|_, w| w.strong_count() > 0);
        if let Some(m) = l.get(room).and_then(|w| w.upgrade()) {
            return m;
        }
        let m = Rc::new(Media { room: room.into(), items: RefCell::default(), more: Cell::new(true), busy: Cell::new(false), failed: Cell::new(false) });
        l.insert(room.into(), Rc::downgrade(&m));
        m
    })
}

fn open_list(room: &str) -> Option<Rc<Media>> {
    LISTS.with(|l| l.borrow().get(room).and_then(|w| w.upgrade()))
}

fn changed(app: &Rc<App>, room: &str) {
    crate::shared::list_changed(app, room);
    crate::viewer::list_changed(app, room);
}

impl Media {
    /// Loads the next older page.
    pub fn load(&self, app: &App) {
        if self.busy.get() || !self.more.get() {
            return;
        }
        let Some(s) = app.session() else { return };
        self.busy.set(true);
        self.failed.set(false);
        let room = self.room.clone();
        let before = self.items.borrow().last().map(|m| m.created_at);
        tokio::spawn(async move {
            let page = s.api().media(&room, before, PAGE).await;
            ui(move |app| {
                let Some(m) = open_list(&room) else { return };
                m.busy.set(false);
                match page {
                    Ok(page) => {
                        m.more.set(page.len() >= PAGE);
                        m.merge(page);
                    }
                    Err(e) => {
                        log::warn!("shared media: {e}");
                        m.failed.set(true);
                    }
                }
                changed(app, &room);
            });
        });
    }

    /// Adds items that are not here yet, newest first.
    fn merge(&self, page: Vec<MediaItem>) {
        let mut items = self.items.borrow_mut();
        let have: std::collections::HashSet<_> = items.iter().filter_map(|i| i.attachment.id.clone()).collect();
        items.extend(page.into_iter().filter(|p| p.attachment.id.as_ref().is_some_and(|id| !have.contains(id))));
        items.sort_by_key(|i| std::cmp::Reverse(i.created_at));
    }

    /// Looks for anything newer than what is here (the list was loaded a while ago).
    pub fn refresh(&self, app: &App) {
        if self.items.borrow().is_empty() {
            return self.load(app);
        }
        let Some(s) = app.session() else { return };
        let room = self.room.clone();
        tokio::spawn(async move {
            let Ok(page) = s.api().media(&room, None, PAGE).await else { return };
            ui(move |app| {
                let Some(m) = open_list(&room) else { return };
                // a page that no longer reaches what was loaded would leave a hole: start again from it
                let reaches = page.len() < PAGE || page.iter().any(|p| m.items.borrow().iter().any(|i| i.attachment.id == p.attachment.id));
                if !reaches {
                    m.items.borrow_mut().clear();
                    m.more.set(true);
                }
                m.merge(page);
                changed(app, &room);
            });
        });
    }
}

/// Something was sent in a chat.
pub fn message_added(app: &App, m: &hearth_core::models::Message) {
    if m.attachments.as_ref().is_some_and(|a| !a.is_empty()) {
        room_changed(app, m.room_id.as_deref().unwrap_or_default());
    }
}

/// Something may have been shared in this chat: its open media list is read again.
pub fn room_changed(app: &App, room: &str) {
    if let Some(l) = open_list(room) {
        l.refresh(app);
    }
}

/// A message was deleted, and what it carried with it.
pub fn message_removed(app: &Rc<App>, room: &str, message: &str) {
    let Some(l) = open_list(room) else { return };
    let before = l.items.borrow().len();
    l.items.borrow_mut().retain(|i| i.message_id.as_deref() != Some(message));
    if l.items.borrow().len() != before {
        changed(app, room);
    }
}

/// An encryption key arrived: what could not be opened is tried again.
pub fn keys_changed(app: &Rc<App>) {
    THUMBS.with(|t| t.borrow_mut().map.retain(|_, t| !matches!(t, Thumb::Failed)));
    let rooms: Vec<String> = LISTS.with(|l| l.borrow().keys().cloned().collect());
    for r in rooms {
        changed(app, &r);
    }
}

pub fn signed_out() {
    THUMBS.with(|t| *t.borrow_mut() = Thumbs::default());
    LISTS.with(|l| l.borrow_mut().clear());
}

// ------------------------------------------------------------------ thumbnails

#[derive(Clone)]
pub enum Thumb {
    Loading,
    Ready(Image, f64),
    Failed,
}

#[derive(Default)]
struct Thumbs {
    map: HashMap<String, Thumb>,
    order: VecDeque<String>,
}

pub fn put_thumb(id: &str, t: Thumb) {
    THUMBS.with(|c| {
        let mut c = c.borrow_mut();
        if c.map.insert(id.to_string(), t).is_none() {
            c.order.push_back(id.to_string());
        }
        while c.order.len() > KEEP {
            if let Some(old) = c.order.pop_front() {
                c.map.remove(&old);
            }
        }
    });
}

/// The square picture of a photo or video; asked for the first time, it starts loading.
pub fn thumb(app: &App, room: &str, m: &MediaItem) -> Thumb {
    let Some(id) = m.attachment.id.clone() else { return Thumb::Failed };
    if let Some(t) = THUMBS.with(|c| c.borrow().map.get(&id).cloned()) {
        return t;
    }
    let Some(s) = app.session() else { return Thumb::Loading };
    put_thumb(&id, Thumb::Loading);
    let (room, a) = (room.to_string(), m.attachment.clone());
    tokio::spawn(async move {
        static SLOTS: OnceLock<Arc<Semaphore>> = OnceLock::new();
        let _slot = SLOTS.get_or_init(|| Arc::new(Semaphore::new(4))).clone().acquire_owned().await;
        let got = match kind(&a) {
            Kind::Video => video_thumb(&s, &room, &a).await,
            _ if a.size > crate::convo::PICTURE_MAX => None,
            _ => match s.download_attachment(&room, &a).await {
                Ok(Some(b)) => tokio::task::spawn_blocking(move || crate::viewer::decode_photo(&b, SIDE * 2).map(|p| (square(&p), 0.0))).await.ok().flatten(),
                _ => None,
            },
        };
        ui(move |app| {
            put_thumb(
                &id,
                match got {
                    Some((b, secs)) => Thumb::Ready(Image::from_rgba8(b), secs),
                    None => Thumb::Failed,
                },
            );
            crate::shared::thumb_ready(app, &room, &id);
            crate::viewer::thumb_ready(app, &room, &id);
        });
    });
    Thumb::Loading
}

async fn video_thumb(s: &Session, room: &str, a: &hearth_core::models::Attachment) -> Option<(SharedPixelBuffer<Rgba8Pixel>, f64)> {
    video_still(s, room, a, SIDE * 2).await.map(|(b, secs)| (square(&b), secs))
}

/// The first picture of a video in a chat, no bigger than `side`, and how long the video runs.
pub async fn video_still(s: &Session, room: &str, a: &hearth_core::models::Attachment, side: u32) -> Option<(SharedPixelBuffer<Rgba8Pixel>, f64)> {
    let still = if a.is_encrypted() {
        if a.size > SEALED_VIDEO_MAX {
            return None;
        }
        let b = s.download_attachment(room, a).await.ok().flatten()?;
        tokio::task::spawn_blocking(move || {
            let len = b.len() as u64;
            crate::video::still(std::io::Cursor::new(b), len, side)
        })
        .await
    } else {
        let far = Far { s: s.clone(), id: a.id.clone()?, len: a.size.max(0) as u64, at: 0, parts: HashMap::new(), rt: tokio::runtime::Handle::current() };
        let len = far.len;
        tokio::task::spawn_blocking(move || crate::video::still(std::io::BufReader::new(far), len, side)).await
    };
    match still.ok()? {
        Ok(got) => Some(got),
        Err(e) => {
            log::info!("no picture for a video: {e}");
            None
        }
    }
}

/// The middle of a picture, cut square.
fn square(b: &SharedPixelBuffer<Rgba8Pixel>) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = (b.width(), b.height());
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let out = side.min(SIDE);
    let mut t = SharedPixelBuffer::<Rgba8Pixel>::new(out, out);
    let src = b.as_slice();
    for (i, p) in t.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % out * side / out, i as u32 / out * side / out);
        *p = src[((y0 + y) * w + x0 + x) as usize];
    }
    t
}

/// A file on the server, read in pieces: a video's first picture takes a few hundred KB of it, not the whole file.
struct Far {
    s: Session,
    id: String,
    len: u64,
    at: u64,
    parts: HashMap<u64, Vec<u8>>,
    rt: tokio::runtime::Handle,
}

const PART: u64 = 256 << 10;

impl Read for Far {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.len || out.is_empty() {
            return Ok(0);
        }
        let n = self.at / PART;
        if !self.parts.contains_key(&n) {
            let end = ((n + 1) * PART).min(self.len) - 1;
            let path = format!("api/attachments/{}", self.id);
            let range = format!("bytes={}-{end}", n * PART);
            let b = self.rt.block_on(self.s.api().get_bytes(&path, Some(&range))).map_err(|e| std::io::Error::other(e.to_string()))?;
            if b.len() as u64 != end + 1 - n * PART {
                return Err(std::io::Error::other("the server did not send the part asked for"));
            }
            self.parts.insert(n, b);
        }
        let part = &self.parts[&n];
        let from = (self.at - n * PART) as usize;
        let take = out.len().min(part.len() - from);
        out[..take].copy_from_slice(&part[from..from + take]);
        self.at += take as u64;
        Ok(take)
    }
}

impl Seek for Far {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(n) => self.len as i128 + n as i128,
            SeekFrom::Current(n) => self.at as i128 + n as i128,
        };
        self.at = u64::try_from(at).map_err(|_| std::io::Error::other("before the start"))?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_their_folder() {
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("C:\\Windows\\a.exe"), "a.exe");
        assert_eq!(safe_name("/etc/passwd"), "passwd");
        assert_eq!(safe_name(".."), "file");
        assert_eq!(safe_name("Menu draft.pdf"), "Menu draft.pdf");
    }
}
