//! Picture cache: avatars, attachment thumbnails, stickers. Bytes are fetched and decoded on the
//! runtime; the slint::Image is made on the UI thread.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;

pub struct Decoded {
    pub buffer: SharedPixelBuffer<Rgba8Pixel>,
    /// Every frame of an animated GIF or WebP (empty for a still picture), and how long each one shows.
    pub frames: Vec<SharedPixelBuffer<Rgba8Pixel>>,
    pub frame_ms: i32,
}

/// Animations are kept small. Frames are decoded one at a time and shrunk at once (never all of them at full size),
/// at most `ANIM_MAX_FRAMES` are kept (every n-th one, each shown longer), and one animation stays within
/// `ANIM_PIXEL_BUDGET` pixels (about 4 MB of RGBA). `Pictures` also caps all animations together.
const ANIM_PIXEL_BUDGET: u64 = 1_000_000;
const ANIM_MAX_FRAMES: usize = 32;
const ANIM_MAX_SIDE: u32 = 320;
/// A canvas bigger than this is not played (one full frame of it is 16 MB); its first frame shows still.
const ANIM_MAX_CANVAS: u64 = 4_000_000;

fn to_buffer(img: &image::RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = img.dimensions();
    SharedPixelBuffer::clone_from_slice(img.as_raw(), w, h)
}

fn animation(bytes: &[u8], max_side: u32) -> Option<(Vec<SharedPixelBuffer<Rgba8Pixel>>, i32)> {
    use image::{AnimationDecoder, ImageDecoder};
    let cur = std::io::Cursor::new(bytes);
    let (frames, (w0, h0)): (Box<dyn Iterator<Item = image::ImageResult<image::Frame>> + '_>, (u32, u32)) = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => {
            let d = image::codecs::gif::GifDecoder::new(cur).ok()?;
            let dims = d.dimensions();
            (Box::new(d.into_frames()), dims)
        }
        image::ImageFormat::WebP => {
            let d = image::codecs::webp::WebPDecoder::new(cur).ok()?;
            if !d.has_animation() {
                return None;
            }
            let dims = d.dimensions();
            (Box::new(d.into_frames()), dims)
        }
        _ => return None,
    };
    if w0 as u64 * h0 as u64 > ANIM_MAX_CANVAS {
        return None;
    }
    // the size every kept frame is shrunk to: the tile's side, and small enough for the budget
    let per_frame = (ANIM_PIXEL_BUDGET / ANIM_MAX_FRAMES as u64) as f32;
    let fit = (per_frame / (w0.max(1) as f32 * h0.max(1) as f32)).sqrt();
    let scale = (max_side.min(ANIM_MAX_SIDE) as f32 / w0.max(h0).max(1) as f32).min(fit).min(1.0);
    let (w, h) = (((w0 as f32 * scale) as u32).max(1), ((h0 as f32 * scale) as u32).max(1));
    let mut kept: Vec<(usize, SharedPixelBuffer<Rgba8Pixel>)> = Vec::new();
    let mut stride = 1usize;
    let mut total_ms: u64 = 0;
    let mut count = 0usize;
    for (i, f) in frames.take(400).enumerate() {
        let Ok(f) = f else { break };
        let (n, d) = f.delay().numer_denom_ms();
        total_ms += (n as u64 / d.max(1) as u64).max(20);
        count += 1;
        if i % stride != 0 {
            continue;
        }
        let b = f.into_buffer();
        let small = if scale < 1.0 { to_buffer(&image::imageops::resize(&b, w, h, image::imageops::FilterType::Triangle)) } else { to_buffer(&b) };
        drop(b);
        kept.push((i, small));
        if kept.len() > ANIM_MAX_FRAMES {
            stride *= 2;
            kept.retain(|(j, _)| j % stride == 0);
        }
    }
    if count < 2 || kept.len() < 2 {
        return None;
    }
    let frame_ms = (total_ms / kept.len() as u64).clamp(20, 2000) as i32;
    Some((kept.into_iter().map(|(_, b)| b).collect(), frame_ms))
}

pub fn decode(bytes: &[u8], max_side: u32) -> Option<Decoded> {
    if let Some((frames, frame_ms)) = animation(bytes, max_side) {
        return Some(Decoded { buffer: frames[0].clone(), frames, frame_ms });
    }
    use image::ImageDecoder;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    // how the camera was held
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let img = image::DynamicImage::from_decoder(dec).ok()?;
    let mut img = if img.width() > max_side || img.height() > max_side {
        img.thumbnail(max_side, max_side)
    } else {
        img
    };
    img.apply_orientation(turn);
    Some(Decoded { buffer: to_buffer(&img.to_rgba8()), frames: vec![], frame_ms: 0 })
}

/// All animations together stay under this many bytes; the oldest stop playing (their first frame stays).
const ANIMS_MAX_BYTES: usize = 128 << 20;

/// Videos looked into at once for their first picture.
static VIDEOS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
/// Pictures decode two at a time, so a page of GIFs cannot take every core and all the memory at once.
static DECODES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
/// Drawer pictures are fetched six at a time, first asked for first.
static DRAWER_FETCHES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
/// Drawer pictures kept decoded; older ones are decoded again from the bytes cache when they come back into view.
const DRAWER_KEEP: usize = 400;

/// The pictures a drawer has in view (or near it). What was asked for and scrolled past is not fetched any more.
#[derive(Clone, Default)]
pub struct Wanted(std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>);

impl Wanted {
    pub fn set(&self, keys: std::collections::HashSet<String>) {
        *self.0.lock().unwrap() = keys;
    }

    fn has(&self, key: &str) -> bool {
        self.0.lock().unwrap().contains(key)
    }
}

#[derive(Default)]
pub struct Pictures {
    map: RefCell<HashMap<String, Option<(Image, f32)>>>,
    anims: RefCell<HashMap<String, (slint::ModelRc<Image>, i32)>>,
    /// animation keys, oldest first, with their size in bytes
    anim_order: RefCell<std::collections::VecDeque<(String, usize)>>,
    /// pictures that could not be fetched or read (a GIF host turned us away, sent a page instead, or something too big)
    failed: RefCell<std::collections::HashSet<String>>,
    /// drawer pictures, oldest first
    drawer_order: RefCell<std::collections::VecDeque<String>>,
}

impl Pictures {
    /// The picture for `key`, starting `load` the first time it is asked for. `None` while loading or when it failed.
    pub fn get<F>(&self, key: &str, max_side: u32, load: impl FnOnce() -> F) -> Option<(Image, f32)>
    where
        F: Future<Output = Option<Vec<u8>>> + Send + 'static,
    {
        if key.is_empty() {
            return None;
        }
        if let Some(v) = self.map.borrow().get(key) {
            return v.clone();
        }
        self.map.borrow_mut().insert(key.to_string(), None);
        let fut = load();
        let key = key.to_string();
        tokio::spawn(async move {
            let decoded = match fut.await {
                Some(bytes) => {
                    let _turn = DECODES.acquire().await.ok();
                    tokio::task::spawn_blocking(move || decode(&bytes, max_side)).await.ok().flatten()
                }
                None => None,
            };
            let Some(d) = decoded else {
                crate::app::ui(move |app| {
                    app.pictures.failed.borrow_mut().insert(key);
                    app.pictures_changed();
                });
                return;
            };
            {
                crate::app::ui(move |app| {
                    app.pictures.store(&key, d);
                    app.pictures_changed();
                });
            }
        });
        None
    }

    /// The first picture of a video, which `load` finds in it.
    pub fn video<F>(&self, key: &str, load: impl FnOnce() -> F) -> Option<(Image, f32)>
    where
        F: Future<Output = Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>> + Send + 'static,
    {
        if let Some(v) = self.map.borrow().get(key) {
            return v.clone();
        }
        self.map.borrow_mut().insert(key.to_string(), None);
        let (fut, key) = (load(), key.to_string());
        tokio::spawn(async move {
            let still = {
                let _slot = VIDEOS.acquire().await.ok();
                fut.await
            };
            crate::app::ui(move |app| {
                match still {
                    Some(b) => {
                        let aspect = b.width() as f32 / b.height().max(1) as f32;
                        app.pictures.map.borrow_mut().insert(key, Some((Image::from_rgba8(b), aspect)));
                    }
                    None => {
                        app.pictures.failed.borrow_mut().insert(key);
                    }
                }
                app.pictures_changed();
            });
        });
        None
    }

    /// Like [`Pictures::get`] for a picture in the emoji/sticker/GIF drawer. Its arrival refreshes only the open drawers, not every chat, and
    /// it is dropped unfetched when `wanted` no longer has it by its turn.
    pub fn get_drawer<F>(&self, key: &str, max_side: u32, wanted: &Wanted, load: impl FnOnce() -> F) -> Option<(Image, f32)>
    where
        F: Future<Output = Option<Vec<u8>>> + Send + 'static,
    {
        if key.is_empty() {
            return None;
        }
        if let Some(v) = self.map.borrow().get(key) {
            return v.clone();
        }
        self.map.borrow_mut().insert(key.to_string(), None);
        let fut = load();
        let key = key.to_string();
        let wanted = wanted.clone();
        tokio::spawn(async move {
            let _slot = DRAWER_FETCHES.acquire().await.ok();
            let bytes = if wanted.has(&key) { fut.await } else { None };
            let _turn = if bytes.is_some() { DECODES.acquire().await.ok() } else { None };
            let decoded = match bytes {
                Some(b) if wanted.has(&key) => tokio::task::spawn_blocking(move || decode(&b, max_side)).await.ok().flatten(),
                _ => None,
            };
            let gone = decoded.is_none() && !wanted.has(&key);
            crate::app::ui(move |app| {
                let pics = &app.pictures;
                match decoded {
                    Some(d) => {
                        pics.store(&key, d);
                        let mut order = pics.drawer_order.borrow_mut();
                        order.push_back(key);
                        let over = order.len().saturating_sub(DRAWER_KEEP);
                        let old: Vec<String> = order.drain(..over).collect();
                        drop(order);
                        pics.forget(&old);
                    }
                    // nobody waited for it: the next one to ask starts it afresh
                    None if gone => {
                        pics.map.borrow_mut().remove(&key);
                    }
                    None => {
                        pics.failed.borrow_mut().insert(key);
                    }
                }
                app.drawer_pictures_changed();
            });
        });
        None
    }

    fn forget(&self, keys: &[String]) {
        for k in keys {
            self.map.borrow_mut().remove(k);
            self.anims.borrow_mut().remove(k);
            self.anim_order.borrow_mut().retain(|(a, _)| a != k);
        }
    }

    /// No drawer is open any more: its decoded pictures go (their bytes stay cached a while, so reopening is quick).
    pub fn drawer_closed(&self) {
        let all: Vec<String> = self.drawer_order.borrow_mut().drain(..).collect();
        self.forget(&all);
    }

    /// Forget that a drawer picture failed, so a new search may try it again.
    pub fn retry_failed(&self, key: &str) {
        if self.failed.borrow_mut().remove(key) {
            self.map.borrow_mut().remove(key);
        }
    }

    fn store(&self, key: &str, d: Decoded) {
        let aspect = d.buffer.width() as f32 / d.buffer.height().max(1) as f32;
        if !d.frames.is_empty() {
            let bytes: usize = d.frames.iter().map(|f| f.width() as usize * f.height() as usize * 4).sum();
            let frames: Vec<Image> = d.frames.into_iter().map(Image::from_rgba8).collect();
            self.anims.borrow_mut().insert(key.to_string(), (slint::ModelRc::new(slint::VecModel::from(frames)), d.frame_ms));
            self.keep_anims_small(key, bytes);
        }
        self.map.borrow_mut().insert(key.to_string(), Some((Image::from_rgba8(d.buffer), aspect)));
    }

    fn keep_anims_small(&self, key: &str, bytes: usize) {
        let mut order = self.anim_order.borrow_mut();
        order.push_back((key.to_string(), bytes));
        let mut total: usize = order.iter().map(|(_, b)| b).sum();
        while total > ANIMS_MAX_BYTES && order.len() > 1 {
            if let Some((old, b)) = order.pop_front() {
                self.anims.borrow_mut().remove(&old);
                total -= b;
            }
        }
    }

    /// The frames of an animated picture and the time per frame; an empty list for a still one.
    pub fn frames(&self, key: &str) -> (slint::ModelRc<Image>, i32) {
        self.anims.borrow().get(key).cloned().unwrap_or_default()
    }

    /// Whether the picture for `key` could not be had.
    pub fn failed(&self, key: &str) -> bool {
        self.failed.borrow().contains(key)
    }

    pub fn clear(&self) {
        self.map.borrow_mut().clear();
        self.anims.borrow_mut().clear();
        self.anim_order.borrow_mut().clear();
        self.failed.borrow_mut().clear();
        self.drawer_order.borrow_mut().clear();
    }
}

/// The name's colour when there is no picture (same set as every Hearth client).
pub fn name_colour(name: &str, avatar_color: Option<&str>) -> slint::Color {
    if let Some(c) = avatar_color.and_then(parse_hex) {
        return c;
    }
    const COLOURS: [u32; 7] = [0x5DA9D6, 0x9B7BD4, 0xE38E4D, 0x4FB286, 0xD46A8E, 0x6C8BD8, 0xC9A23A];
    let mut h: i32 = 0;
    for c in name.trim().encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    let v = COLOURS[((h & 0x7FFF_FFFF) as usize) % COLOURS.len()];
    slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn parse_hex(s: &str) -> Option<slint::Color> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

pub fn letter(name: &str) -> String {
    name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into())
}

#[cfg(test)]
mod anim_tests {
    #[test]
    fn animated_webp_has_frames() {
        let Ok(p) = std::env::var("HLM_TEST_ANIM") else { return };
        let d = super::decode(&std::fs::read(p).unwrap(), 160).unwrap();
        println!("frames {} ms {} size {}x{}", d.frames.len(), d.frame_ms, d.buffer.width(), d.buffer.height());
        assert!(d.frames.len() > 1);
    }
}

#[cfg(test)]
mod gif_dump {
    /// HEARTH_GIF_DIR=<dir> cargo test -p hearth-app gif_dump -- --ignored: decodes every file there as the drawer does and writes
    /// a strip of frames (first, quarter, half, three quarters, last) next to it.
    #[test]
    #[ignore]
    fn dump() {
        let dir = std::env::var("HEARTH_GIF_DIR").unwrap();
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().map(|x| x == "png").unwrap_or(false) {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let Some(d) = super::decode(&bytes, 200) else { println!("{} FAILED", p.display()); continue };
            let frames = if d.frames.is_empty() { vec![d.buffer.clone()] } else { d.frames.clone() };
            let n = frames.len();
            let pick: Vec<usize> = [0, n / 4, n / 2, 3 * n / 4, n - 1].into_iter().collect();
            let (w, h) = (frames[0].width(), frames[0].height());
            let mut sheet = image::RgbaImage::from_pixel(w * 5 + 8, h, image::Rgba([255, 0, 255, 255]));
            for (k, i) in pick.iter().enumerate() {
                let f = &frames[*i];
                let img = image::RgbaImage::from_raw(f.width(), f.height(), f.as_bytes().to_vec()).unwrap();
                image::imageops::overlay(&mut sheet, &img, (k as u32 * (w + 2)) as i64, 0);
            }
            println!("{} frames={} ms={} {}x{}", p.display(), n, d.frame_ms, w, h);
            sheet.save(format!("{}.png", p.display())).unwrap();
        }
    }
}
