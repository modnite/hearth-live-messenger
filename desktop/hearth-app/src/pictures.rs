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

/// Animations are kept small: at most this many pixels across all frames (about 48 MB of RGBA).
const ANIM_PIXEL_BUDGET: u64 = 12_000_000;
const ANIM_MAX_SIDE: u32 = 320;

fn to_buffer(img: &image::RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    let (w, h) = img.dimensions();
    SharedPixelBuffer::clone_from_slice(img.as_raw(), w, h)
}

fn animation(bytes: &[u8], max_side: u32) -> Option<(Vec<SharedPixelBuffer<Rgba8Pixel>>, i32)> {
    use image::AnimationDecoder;
    let cur = std::io::Cursor::new(bytes);
    let frames: Vec<image::Frame> = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => image::codecs::gif::GifDecoder::new(cur).ok()?.into_frames().take(400).filter_map(|f| f.ok()).collect(),
        image::ImageFormat::WebP => {
            let d = image::codecs::webp::WebPDecoder::new(cur).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames().take(400).filter_map(|f| f.ok()).collect()
        }
        _ => return None,
    };
    if frames.len() < 2 {
        return None;
    }
    let total_ms: u64 = frames.iter().map(|f| { let (n, d) = f.delay().numer_denom_ms(); (n as u64 / d.max(1) as u64).max(20) }).sum();
    let frame_ms = (total_ms / frames.len() as u64).clamp(20, 1000) as i32;
    let side = max_side.min(ANIM_MAX_SIDE);
    let (w0, h0) = frames[0].buffer().dimensions();
    let scale = (side as f32 / w0.max(h0).max(1) as f32).min(1.0);
    let (w, h) = (((w0 as f32 * scale) as u32).max(1), ((h0 as f32 * scale) as u32).max(1));
    // too many frames for the budget: keep every n-th one and show each one longer
    let step = (((frames.len() as u64 * w as u64 * h as u64) / ANIM_PIXEL_BUDGET) + 1) as usize;
    let out: Vec<_> = frames
        .into_iter()
        .step_by(step)
        .map(|f| {
            let b = f.into_buffer();
            if scale < 1.0 { to_buffer(&image::imageops::resize(&b, w, h, image::imageops::FilterType::Triangle)) } else { to_buffer(&b) }
        })
        .collect();
    Some((out, frame_ms * step as i32))
}

pub fn decode(bytes: &[u8], max_side: u32) -> Option<Decoded> {
    if let Some((frames, frame_ms)) = animation(bytes, max_side) {
        return Some(Decoded { buffer: frames[0].clone(), frames, frame_ms });
    }
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > max_side || img.height() > max_side {
        img.thumbnail(max_side, max_side)
    } else {
        img
    };
    Some(Decoded { buffer: to_buffer(&img.to_rgba8()), frames: vec![], frame_ms: 0 })
}

#[derive(Default)]
pub struct Pictures {
    map: RefCell<HashMap<String, Option<(Image, f32)>>>,
    anims: RefCell<HashMap<String, (slint::ModelRc<Image>, i32)>>,
    /// pictures that could not be fetched or read (a GIF host turned us away, sent a page instead, or something too big)
    failed: RefCell<std::collections::HashSet<String>>,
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
                Some(bytes) => tokio::task::spawn_blocking(move || decode(&bytes, max_side)).await.ok().flatten(),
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
                    let aspect = d.buffer.width() as f32 / d.buffer.height().max(1) as f32;
                    if !d.frames.is_empty() {
                        let frames: Vec<Image> = d.frames.into_iter().map(Image::from_rgba8).collect();
                        app.pictures.anims.borrow_mut().insert(key.clone(), (slint::ModelRc::new(slint::VecModel::from(frames)), d.frame_ms));
                    }
                    app.pictures.map.borrow_mut().insert(key, Some((Image::from_rgba8(d.buffer), aspect)));
                    app.pictures_changed();
                });
            }
        });
        None
    }

    /// The frames of an animated picture and the time per frame; an empty list for a still one.
    pub fn frames(&self, key: &str) -> (slint::ModelRc<Image>, i32) {
        self.anims.borrow().get(key).cloned().unwrap_or_default()
    }

    /// Whether the picture for `key` could not be had.
    pub fn failed(&self, key: &str) -> bool {
        self.failed.borrow().contains(key)
    }

    pub fn put(&self, key: &str, image: Image, aspect: f32) {
        self.map.borrow_mut().insert(key.to_string(), Some((image, aspect)));
    }

    pub fn clear(&self) {
        self.map.borrow_mut().clear();
        self.anims.borrow_mut().clear();
        self.failed.borrow_mut().clear();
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
