//! Picture cache: avatars, attachment thumbnails, stickers. Bytes are fetched and decoded on the
//! runtime; the slint::Image is made on the UI thread.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;

pub struct Decoded {
    pub buffer: SharedPixelBuffer<Rgba8Pixel>,
}

pub fn decode(bytes: &[u8], max_side: u32) -> Option<Decoded> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > max_side || img.height() > max_side {
        img.thumbnail(max_side, max_side)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Decoded { buffer: SharedPixelBuffer::clone_from_slice(rgba.as_raw(), w, h) })
}

#[derive(Default)]
pub struct Pictures {
    map: RefCell<HashMap<String, Option<(Image, f32)>>>,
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
            let Some(bytes) = fut.await else { return };
            let decoded = tokio::task::spawn_blocking(move || decode(&bytes, max_side)).await.ok().flatten();
            if let Some(d) = decoded {
                crate::app::ui(move |app| {
                    let aspect = d.buffer.width() as f32 / d.buffer.height().max(1) as f32;
                    app.pictures.map.borrow_mut().insert(key, Some((Image::from_rgba8(d.buffer), aspect)));
                    app.pictures_changed();
                });
            }
        });
        None
    }

    pub fn put(&self, key: &str, image: Image, aspect: f32) {
        self.map.borrow_mut().insert(key.to_string(), Some((image, aspect)));
    }

    pub fn clear(&self) {
        self.map.borrow_mut().clear();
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
