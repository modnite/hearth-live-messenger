//! The chat wallpaper, as on Android (hearth-android ui/chat/Wallpaper.kt): the sky wash or a light wash of the accent, the doodles over
//! it, or a photo of your own, and dimming. The doodles are drawn once into one tile (the same hash, spacing and shapes as Android and
//! the web app, so all clients show the same picture) and the chat windows repeat that tile, so a chat costs nothing extra per frame.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[path = "doodle_shapes.rs"]
mod shapes;

pub const DEFAULT: &str = "default";
pub const ACCENT: &str = "accent";
pub const PHOTO: &str = "photo";

pub fn photo_path() -> PathBuf {
    hearth_core::store::data_dir().join("chat-wallpaper.jpg")
}

/// Copies a picked picture into the app, no bigger than 1800 px on its long side.
pub fn save_photo(from: &std::path::Path) -> anyhow::Result<()> {
    let img = image::open(from)?;
    let img = if img.width().max(img.height()) > 1800 { img.resize(1800, 1800, image::imageops::FilterType::Triangle) } else { img };
    std::fs::create_dir_all(hearth_core::store::data_dir())?;
    img.to_rgb8().save_with_format(photo_path(), image::ImageFormat::Jpeg)?;
    Ok(())
}

/// The flat colour under the doodles when the accent is chosen: the accent washed light, dark or darkest to suit the theme.
pub fn accent_wash(accent: slint::Color, mode: i32) -> slint::Color {
    let (h, _, _) = rgb_to_hsl(accent.red(), accent.green(), accent.blue());
    let (s, l) = match mode {
        2 => (0.35, 0.10),
        1 => (0.40, 0.17),
        _ => (0.55, 0.86),
    };
    let (r, g, b) = hsl_to_rgb(h, s, l);
    slint::Color::from_rgb_u8(r, g, b)
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r { 60.0 * (((g - b) / d) % 6.0) } else if max == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    ((h + 360.0) % 360.0, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r + m) * 255.0).round() as u8, ((g + m) * 255.0).round() as u8, ((b + m) * 255.0).round() as u8)
}

// ------------------------------------------------------------------ layout (a straight port of DoodleLayout)

#[derive(Clone, Copy)]
struct Placed {
    x: f32,
    y: f32,
    r: f32,
    turn: f32,
    kind: usize,
    fade: f32,
}

const BIG_COLS: i32 = 22;
const BIG_ROWS: i32 = 20;
const BIG_CELL: f32 = 70.0;
const BIG_ROW: f32 = 63.0;
const FILL_CELL: f32 = 17.5;
pub const TILE_W: f32 = BIG_COLS as f32 * BIG_CELL;
pub const TILE_H: f32 = BIG_ROWS as f32 * BIG_ROW;

/// A number from 0 up to 1, the same for the same row, column and purpose on every client (Kotlin Int arithmetic, wrapping).
fn unit(row: i32, col: i32, salt: i32) -> f32 {
    let k = 1274126177i32;
    let mut h = row.wrapping_mul(374761393).wrapping_add(col.wrapping_mul(668265263)).wrapping_add(salt.wrapping_mul(k));
    h = (h ^ ((h as u32 >> 13) as i32)).wrapping_mul(k);
    h ^= (h as u32 >> 16) as i32;
    ((h & 0x7fffffff) % 10000) as f32 / 10000.0
}

fn modp(n: i32, m: i32) -> i32 {
    ((n % m) + m) % m
}

fn layout_big(kinds: usize) -> Vec<Placed> {
    let mut placed: Vec<Option<Placed>> = vec![None; (BIG_ROWS * BIG_COLS) as usize];
    for row in 0..BIG_ROWS {
        for col in 0..BIG_COLS {
            let mut x = (col as f32 + 0.5 + 0.5 * (row & 1) as f32) * BIG_CELL + (unit(row, col, 2) - 0.5) * 0.5 * BIG_CELL;
            let mut y = (row as f32 + 0.5) * BIG_ROW + (unit(row, col, 3) - 0.5) * 0.5 * BIG_ROW;
            let r = 12.0 + 4.0 * unit(row, col, 4);
            let mut used = HashSet::new();
            for dr in -3..=3 {
                for dc in -3..=3 {
                    let rr = row + dr;
                    let cc = col + dc;
                    let Some(n) = placed[(modp(rr, BIG_ROWS) * BIG_COLS + modp(cc, BIG_COLS)) as usize] else { continue };
                    used.insert(n.kind);
                    if dr.abs() > 2 || dc.abs() > 2 {
                        continue;
                    }
                    let nx = n.x + cc.div_euclid(BIG_COLS) as f32 * TILE_W;
                    let ny = n.y + rr.div_euclid(BIG_ROWS) as f32 * TILE_H;
                    let dist = ((x - nx) as f64).hypot((y - ny) as f64) as f32;
                    let least = r + n.r + 5.0;
                    if dist < least {
                        let a = unit(row, col, 9) * std::f32::consts::PI * 2.0;
                        let (ux, uy) = if dist < 0.01 { ((a as f64).cos() as f32, (a as f64).sin() as f32) } else { ((x - nx) / dist, (y - ny) / dist) };
                        x += ux * (least - dist);
                        y += uy * (least - dist);
                    }
                }
            }
            let free: Vec<usize> = (0..kinds).filter(|k| !used.contains(k)).collect();
            let pool: Vec<usize> = if free.is_empty() { (0..kinds).collect() } else { free };
            let pick = ((unit(row, col, 6) * pool.len() as f32) as usize).min(pool.len() - 1);
            placed[(row * BIG_COLS + col) as usize] =
                Some(Placed { x, y, r, turn: (unit(row, col, 5) - 0.5) * 70.0, kind: pool[pick], fade: 0.8 + 0.2 * unit(row, col, 7) });
        }
    }
    placed.into_iter().map(|p| p.unwrap()).collect()
}

fn layout() -> (Vec<Placed>, Vec<Placed>) {
    let bigs = layout_big(shapes::BIG.len());
    let mut bucket: std::collections::HashMap<(i32, i32), Vec<Placed>> = Default::default();
    for b in &bigs {
        for dx in [0.0, -TILE_W, TILE_W] {
            for dy in [0.0, -TILE_H, TILE_H] {
                let q = Placed { x: b.x + dx, y: b.y + dy, ..*b };
                if q.x < -BIG_CELL * 2.0 || q.x > TILE_W + BIG_CELL * 2.0 || q.y < -BIG_ROW * 2.0 || q.y > TILE_H + BIG_ROW * 2.0 {
                    continue;
                }
                bucket.entry(((q.x / BIG_CELL).floor() as i32, (q.y / BIG_ROW).floor() as i32)).or_default().push(q);
            }
        }
    }
    let fill_kinds = shapes::FILL.len();
    let mut fills = vec![];
    for row in 0..(TILE_H / FILL_CELL) as i32 {
        for col in 0..(TILE_W / FILL_CELL) as i32 {
            let x = (col as f32 + 0.5) * FILL_CELL + (unit(row, col, 12) - 0.5) * 0.8 * FILL_CELL;
            let y = (row as f32 + 0.5) * FILL_CELL + (unit(row, col, 13) - 0.5) * 0.8 * FILL_CELL;
            let r = 2.5 + 3.0 * unit(row, col, 14);
            let cx = (x / BIG_CELL).floor() as i32;
            let cy = (y / BIG_ROW).floor() as i32;
            let mut clear = true;
            'look: for i in -1..=1 {
                for j in -1..=1 {
                    for b in bucket.get(&(cx + i, cy + j)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if (((x - b.x) as f64).hypot((y - b.y) as f64)) < (b.r * 1.3 + r + 2.0) as f64 {
                            clear = false;
                            break 'look;
                        }
                    }
                }
            }
            if !clear {
                continue;
            }
            let kind = if unit(row, col, 16) < 0.35 { 0 } else { 1 + ((unit(row, col, 17) * (fill_kinds - 1) as f32) as usize).min(fill_kinds - 2) };
            fills.push(Placed { x, y, r, turn: unit(row, col, 15) * 360.0, kind, fade: 0.7 + 0.3 * unit(row, col, 18) });
        }
    }
    (bigs, fills)
}

/// SVG path data with only M, L, H, V, C, Q and Z, in a box from -1 to 1.
fn unit_path(d: &str) -> Option<tiny_skia::Path> {
    let mut tokens = vec![];
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push(ch.to_string());
        } else if ch == '-' {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            cur.push(ch);
        } else if ch == ' ' || ch == ',' {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    let mut pb = PathBuilder::new();
    let (mut i, mut cmd, mut x, mut y) = (0usize, 'M', 0f32, 0f32);
    let num = |i: &mut usize| -> f32 {
        let v = tokens.get(*i).and_then(|t| t.parse().ok()).unwrap_or(0.0);
        *i += 1;
        v
    };
    while i < tokens.len() {
        let c0 = tokens[i].chars().next().unwrap_or(' ');
        if c0.is_ascii_alphabetic() {
            cmd = c0;
            i += 1;
            if cmd == 'Z' {
                pb.close();
                continue;
            }
        }
        match cmd {
            'M' => {
                x = num(&mut i);
                y = num(&mut i);
                pb.move_to(x, y);
                cmd = 'L';
            }
            'L' => {
                x = num(&mut i);
                y = num(&mut i);
                pb.line_to(x, y);
            }
            'H' => {
                x = num(&mut i);
                pb.line_to(x, y);
            }
            'V' => {
                y = num(&mut i);
                pb.line_to(x, y);
            }
            'C' => {
                let (x1, y1, x2, y2) = (num(&mut i), num(&mut i), num(&mut i), num(&mut i));
                x = num(&mut i);
                y = num(&mut i);
                pb.cubic_to(x1, y1, x2, y2, x, y);
            }
            'Q' => {
                let (x1, y1) = (num(&mut i), num(&mut i));
                x = num(&mut i);
                y = num(&mut i);
                pb.quad_to(x1, y1, x, y);
            }
            _ => i += 1,
        }
    }
    pb.finish()
}

/// Draws one tile of doodles in [ink] on a see-through ground, [scale] pixels to the logical pixel.
pub fn render_tile(ink: (u8, u8, u8), dark: bool, scale: f32) -> SharedPixelBuffer<Rgba8Pixel> {
    let w = (TILE_W * scale).round() as u32;
    let h = (TILE_H * scale).round() as u32;
    let mut pm = Pixmap::new(w, h).expect("tile size");
    let big: Vec<_> = shapes::BIG.iter().map(|d| unit_path(d)).collect();
    let fill: Vec<_> = shapes::FILL.iter().map(|d| unit_path(d)).collect();
    let base = if dark { 0.26 } else { 0.22 };
    let (bigs, fills) = layout();
    let mut draw = |p: &Placed, path: &Option<tiny_skia::Path>, stroke_px: f32| {
        let Some(path) = path else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(ink.0, ink.1, ink.2, (base * p.fade * 255.0).round() as u8);
        paint.anti_alias = true;
        let r = p.r * scale;
        let stroke = Stroke { width: stroke_px * scale / r, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        // the copies one tile away, so shapes cut by an edge carry on at the other side and the tile joins up with itself
        for dx in [-TILE_W, 0.0, TILE_W] {
            for dy in [-TILE_H, 0.0, TILE_H] {
                let cx = p.x + dx;
                let cy = p.y + dy;
                if cx + p.r * 1.5 < 0.0 || cy + p.r * 1.5 < 0.0 || cx - p.r * 1.5 > TILE_W || cy - p.r * 1.5 > TILE_H {
                    continue;
                }
                let t = Transform::from_translate(cx * scale, cy * scale).pre_rotate(p.turn).pre_scale(r, r);
                pm.stroke_path(path, &paint, &stroke, t, None);
            }
        }
    };
    for p in &bigs {
        draw(p, &big[p.kind], 1.9);
    }
    for p in &fills {
        draw(p, &fill[p.kind], 1.5);
    }
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    for (dst, src) in buf.make_mut_slice().iter_mut().zip(pm.pixels()) {
        let c = src.demultiply();
        *dst = Rgba8Pixel { r: c.red(), g: c.green(), b: c.blue(), a: c.alpha() };
    }
    buf
}

/// A finished doodle tile, shared by all chat windows with the same ink and scale. A few are kept: chats on two monitors with
/// different scales each need their own.
#[derive(Clone, PartialEq)]
pub struct TileKey {
    pub ink: (u8, u8, u8),
    pub dark: bool,
    pub scale_x100: u32,
}

thread_local! {
    static TILES: RefCell<Vec<(TileKey, Image)>> = const { RefCell::new(vec![]) };
    static PENDING: RefCell<Vec<TileKey>> = const { RefCell::new(vec![]) };
    static PHOTO_IMG: RefCell<Option<(std::time::SystemTime, Image)>> = const { RefCell::new(None) };
}

/// The tile for [key] if it is ready. If not, it is drawn on another thread and [ready] runs on the UI thread once it is.
pub fn tile(key: TileKey, ready: impl FnOnce() + Send + 'static) -> Option<Image> {
    if let Some(img) = TILES.with(|t| t.borrow().iter().find(|(k, _)| *k == key).map(|(_, i)| i.clone())) {
        return Some(img);
    }
    if PENDING.with(|p| p.borrow().contains(&key)) {
        return None;
    }
    PENDING.with(|p| p.borrow_mut().push(key.clone()));
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let buf = render_tile(key.ink, key.dark, key.scale_x100 as f32 / 100.0);
        log::info!("doodle tile at {} % drawn in {:?}", key.scale_x100, started.elapsed());
        let _ = slint::invoke_from_event_loop(move || {
            PENDING.with(|p| p.borrow_mut().retain(|k| *k != key));
            TILES.with(|t| {
                let mut t = t.borrow_mut();
                t.retain(|(k, _)| k.ink == key.ink && k.dark == key.dark);
                t.truncate(3);
                t.insert(0, (key, Image::from_rgba8(buf)));
            });
            ready();
        });
    });
    None
}

/// The saved photo, read again only when the file changes.
pub fn photo() -> Option<Image> {
    let path = photo_path();
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    if let Some(img) = PHOTO_IMG.with(|p| p.borrow().as_ref().filter(|(t, _)| *t == modified).map(|(_, i)| i.clone())) {
        return Some(img);
    }
    let img = Image::load_from_path(&path).ok()?;
    PHOTO_IMG.with(|p| *p.borrow_mut() = Some((modified, img.clone())));
    Some(img)
}
