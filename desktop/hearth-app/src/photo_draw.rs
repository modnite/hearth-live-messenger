//! Draws a photo as edited (photo_edit.rs), on the screen and into the picture that is sent, with tiny-skia. Android's twin is
//! ui/send/PhotoRender.kt.
use crate::photo_edit::*;
use image::RgbaImage;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::cell::OnceCell;
use tiny_skia::{Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pattern, Pixmap, PixmapPaint, Rect, SpreadMode, Stroke, StrokeDash, Transform};

/// The two qualities a photo can go in, the same numbers as Android's MediaPlan: the longest side in pixels and the JPEG quality.
pub fn plan(hd: bool) -> (u32, u8) {
    if hd { (4096, 92) } else { (2048, 85) }
}

/// The largest picture without loss (a PNG, such as a screenshot) that HD sends as it is, in bytes. As a JPEG its small text would blur.
const SHARP_MAX: usize = 5 << 20;

/// Whether the picture goes as it is instead of as the JPEG made from it: it is no bigger, or HD can afford to keep every pixel of it.
fn keeps_original(kind: image::ImageFormat, size: usize, jpeg: usize, whole: bool, hd: bool) -> bool {
    use image::ImageFormat::{Jpeg, Png, WebP};
    matches!(kind, Jpeg | Png | WebP) && (size <= jpeg || (kind == Png && hd && size <= SHARP_MAX && whole))
}

/// A picture with smaller copies for the screen, and with what covers its hidden parts: real averages of what is under them, so nothing
/// can be read back out of them.
pub struct Picture {
    full: Pixmap,
    half: OnceCell<Pixmap>,
    pixels: OnceCell<Pixmap>,
    blur: OnceCell<Pixmap>,
    pub w: f32,
    pub h: f32,
}

impl Picture {
    pub fn new(b: &SharedPixelBuffer<Rgba8Pixel>) -> Option<Picture> {
        let (w, h) = (b.width(), b.height());
        let mut full = Pixmap::new(w, h)?;
        for (to, from) in full.pixels_mut().iter_mut().zip(b.as_slice()) {
            // see-through parts lie on white, as in the JPEG that is sent
            let over = |v: u8| (v as u32 * from.a as u32 + 255 * (255 - from.a as u32)).div_ceil(255).min(255) as u8;
            *to = tiny_skia::PremultipliedColorU8::from_rgba(over(from.r), over(from.g), over(from.b), 255)?;
        }
        let long = w.max(h) as f32;
        Some(Picture { full, half: OnceCell::new(), pixels: OnceCell::new(), blur: OnceCell::new(), w: w as f32 / long, h: h as f32 / long })
    }

    pub fn long(&self) -> f32 {
        self.full.width().max(self.full.height()) as f32
    }

    /// Averages of w by h even cells.
    fn cells(&self, w: u32, h: u32) -> Pixmap {
        let (sw, sh) = (self.full.width() as usize, self.full.height() as usize);
        let mut sums = vec![[0u64; 4]; (w * h) as usize];
        for (i, p) in self.full.pixels().iter().enumerate() {
            let (x, y) = (i % sw, i / sw);
            let s = &mut sums[y * h as usize / sh * w as usize + x * w as usize / sw];
            s[0] += p.red() as u64;
            s[1] += p.green() as u64;
            s[2] += p.blue() as u64;
            s[3] += 1;
        }
        let mut out = Pixmap::new(w, h).expect("not empty");
        for (o, s) in out.pixels_mut().iter_mut().zip(sums) {
            let n = s[3].max(1);
            if let Some(c) = tiny_skia::PremultipliedColorU8::from_rgba((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8, 255) {
                *o = c;
            }
        }
        out
    }

    fn half(&self) -> &Pixmap {
        self.half.get_or_init(|| self.cells((self.full.width() / 2).max(1), (self.full.height() / 2).max(1)))
    }

    fn pixels(&self) -> &Pixmap {
        self.pixels.get_or_init(|| {
            let side = |v: f32, px: u32| ((HIDE_CELLS * v).round() as u32).clamp(1, px);
            self.cells(side(self.w, self.full.width()), side(self.h, self.full.height()))
        })
    }

    /// The cells grown four times and smoothed twice, so no squares are left.
    fn blur(&self) -> &Pixmap {
        self.blur.get_or_init(|| {
            let c = self.pixels();
            let small = RgbaImage::from_raw(c.width(), c.height(), c.data().to_vec()).expect("same size");
            let big = image::imageops::resize(&small, c.width() * 4, c.height() * 4, image::imageops::FilterType::Triangle);
            let mut out = Pixmap::new(big.width(), big.height()).expect("not empty");
            out.data_mut().copy_from_slice(&big);
            let (w, h) = (out.width() as usize, out.height() as usize);
            for _ in 0..2 {
                box_blur(out.data_mut(), w, h, 3);
            }
            out
        })
    }
}

/// Softens RGBA pixels: each becomes the average of `r` to every side, across and down.
fn box_blur(px: &mut [u8], w: usize, h: usize, r: usize) {
    for (count, len, step, stride) in [(h, w, 4, w * 4), (w, h, w * 4, 4)] {
        let mut line = vec![0u8; len];
        for l in 0..count {
            for ch in 0..4 {
                let at = |i: usize| l * stride + i * step + ch;
                for (i, v) in line.iter_mut().enumerate() {
                    *v = px[at(i)];
                }
                let n = (2 * r + 1) as u32;
                let mut sum: u32 = (0..=2 * r).map(|k| line[k.saturating_sub(r).min(len - 1)] as u32).sum();
                for i in 0..len {
                    px[at(i)] = (sum / n) as u8;
                    sum += line[(i + r + 1).min(len - 1)] as u32;
                    sum -= line[i.saturating_sub(r)] as u32;
                }
            }
        }
    }
}

fn skia(t: Affine) -> Transform {
    Transform::from_row(t.a, t.b, t.c, t.d, t.e, t.f)
}

fn rgb(c: Rgb, a: u8) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

fn solid<'a>(c: Rgb, a: u8) -> Paint<'a> {
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color(rgb(c, a));
    p
}

fn path(lines: &[Vec<Pt>], closed: bool, to: Affine) -> Option<Path> {
    let mut b = PathBuilder::new();
    for l in lines {
        let p: Vec<Pt> = l.iter().map(|p| to.map(*p)).collect();
        let Some(first) = p.first() else { continue };
        b.move_to(first.x, first.y);
        if p.len() == 1 {
            b.line_to(first.x + 0.01, first.y);
        }
        // A hand-drawn line runs through the middles of its points, which takes the corners off.
        if p.len() > 3 && !closed {
            for i in 1..p.len() - 1 {
                b.quad_to(p[i].x, p[i].y, (p[i].x + p[i + 1].x) / 2.0, (p[i].y + p[i + 1].y) / 2.0);
            }
            b.line_to(p[p.len() - 1].x, p[p.len() - 1].y);
        } else {
            for q in &p[1..] {
                b.line_to(q.x, q.y);
            }
        }
        if closed {
            b.close();
        }
    }
    b.finish()
}

/// Paints a stretched picture into a shape.
fn cover(on: &mut Pixmap, shape: &Path, from: &Pixmap, to: Affine, w: f32, h: f32, quality: FilterQuality) {
    let t = to * Affine::scale(w / from.width() as f32, h / from.height() as f32);
    let paint = Paint { shader: Pattern::new(from.as_ref(), SpreadMode::Pad, quality, 1.0, skia(t)), anti_alias: true, ..Default::default() };
    on.fill_path(shape, &paint, FillRule::Winding, Transform::identity(), None);
}

/// The kept part of the frame, on the canvas.
pub fn crop_area(e: &PhotoEdit, view: Affine) -> Area {
    let (w, h) = (e.frame_w(), e.frame_h());
    let a = view.map(pt(e.crop.l * w, e.crop.t * h));
    let b = view.map(pt(e.crop.r * w, e.crop.b * h));
    Area { l: a.x, t: a.y, r: b.x, b: b.y }
}

fn rect(a: Area) -> Option<Rect> {
    Rect::from_ltrb(a.l, a.t, a.r, a.b)
}

/// Draws the edited photo. `view` goes from the frame's space to the canvas. `skip` leaves out the words being typed, which the text field
/// shows. What lies outside the crop is left for the caller to cover.
pub fn draw(on: &mut Pixmap, pic: &Picture, e: &PhotoEdit, view: Affine, skip: Option<usize>) {
    let to = view * e.to_frame();
    if let Some(shape) = path(&[corners(pt(0.0, 0.0), pt(pic.w, pic.h))], true, to) {
        let scale = to.size() / pic.long();
        let from = if scale < 0.6 { pic.half() } else { &pic.full };
        cover(on, &shape, from, to, pic.w, pic.h, FilterQuality::Bilinear);
    }
    for m in &e.marks {
        let Mark::Hide { corners, kind } = m else { continue };
        let Some(shape) = path(std::slice::from_ref(corners), true, to) else { continue };
        match kind {
            HideKind::Black => on.fill_path(&shape, &solid(0, 255), FillRule::Winding, Transform::identity(), None),
            HideKind::Pixels => cover(on, &shape, pic.pixels(), to, pic.w, pic.h, FilterQuality::Nearest),
            HideKind::Blur => cover(on, &shape, pic.blur(), to, pic.w, pic.h, FilterQuality::Bilinear),
        }
    }
    for (i, m) in e.marks.iter().enumerate() {
        match m {
            _ if Some(i) == skip => {}
            Mark::Ink { lines, closed, width, color, marker } => {
                let Some(p) = path(lines, *closed, to) else { continue };
                let stroke = Stroke {
                    width: width * to.size() * if *marker { 3.0 } else { 1.0 },
                    line_cap: if *marker { LineCap::Square } else { LineCap::Round },
                    line_join: LineJoin::Round,
                    ..Default::default()
                };
                on.stroke_path(&p, &solid(*color, if *marker { 110 } else { 255 }), &stroke, Transform::identity(), None);
            }
            Mark::Words(w) => crate::photo_words::draw(on, w, to.map(w.at), view.size(), e.frame_w() * e.crop.w() * view.size()),
            Mark::Hide { .. } => {}
        }
    }
}

/// Where the crop lies when it fills w by h as far as it goes.
pub fn fit(e: &PhotoEdit, crop: Area, w: f32, h: f32) -> Affine {
    let (fw, fh) = (e.frame_w(), e.frame_h());
    let (cw, ch) = (fw * crop.w(), fh * crop.h());
    let s = (w / cw).min(h / ch);
    Affine::shift((w - cw * s) / 2.0 - crop.l * fw * s, (h - ch * s) / 2.0 - crop.t * fh * s) * Affine::scale(s, s)
}

/// Covers everything but `hole`.
fn outside(on: &mut Pixmap, hole: Area, c: Rgb, a: u8) {
    let (w, h) = (on.width() as f32, on.height() as f32);
    let paint = Paint { anti_alias: true, ..solid(c, a) };
    let (l, r) = (hole.l.clamp(0.0, w), hole.r.clamp(0.0, w));
    let (t, b) = (hole.t.clamp(0.0, h), hole.b.clamp(0.0, h));
    for part in [Area { l: 0.0, t: 0.0, r: w, b: t }, Area { l: 0.0, t: b, r: w, b: h }, Area { l: 0.0, t, r: l, b }, Area { l: r, t, r: w, b }] {
        if part.w() > 0.0 && part.h() > 0.0 {
            if let Some(q) = rect(part) {
                on.fill_rect(q, &paint, Transform::identity(), None);
            }
        }
    }
}

/// The edited photo on a black canvas, only its kept part.
pub fn draw_kept(on: &mut Pixmap, pic: &Picture, e: &PhotoEdit, view: Affine, skip: Option<usize>) {
    draw(on, pic, e, view, skip);
    outside(on, crop_area(e, view), 0, 255);
}

/// The whole frame with the crop's outline, thirds and corners over it. `unit` is one logical pixel.
pub fn draw_crop(on: &mut Pixmap, pic: &Picture, e: &PhotoEdit, view: Affine, unit: f32) {
    draw(on, pic, e, view, None);
    outside(on, crop_area(&PhotoEdit { crop: Area::FULL, ..e.clone() }, view), 0, 255);
    let c = crop_area(e, view);
    outside(on, c, 0, 153);
    let line = |on: &mut Pixmap, a: Pt, b: Pt, w: f32, alpha: u8| {
        if let Some(p) = path(&[vec![a, b]], false, Affine::shift(0.0, 0.0)) {
            on.stroke_path(&p, &solid(0xFFFFFF, alpha), &Stroke { width: w * unit, line_cap: LineCap::Square, ..Default::default() }, Transform::identity(), None);
        }
    };
    for i in 1..3 {
        let x = c.l + c.w() * i as f32 / 3.0;
        let y = c.t + c.h() * i as f32 / 3.0;
        line(on, pt(x, c.t), pt(x, c.b), 1.0, 115);
        line(on, pt(c.l, y), pt(c.r, y), 1.0, 115);
    }
    if let Some(p) = path(&[corners(pt(c.l, c.t), pt(c.r, c.b))], true, Affine::shift(0.0, 0.0)) {
        on.stroke_path(&p, &solid(0xFFFFFF, 255), &Stroke { width: 1.5 * unit, ..Default::default() }, Transform::identity(), None);
    }
    let long = (22.0 * unit).min(c.w().min(c.h()) / 2.0);
    for (x, sx) in [(c.l, 1.0), (c.r, -1.0)] {
        for (y, sy) in [(c.t, 1.0), (c.b, -1.0)] {
            line(on, pt(x, y), pt(x + sx * long, y), 4.0, 255);
            line(on, pt(x, y), pt(x, y + sy * long), 4.0, 255);
        }
    }
}

/// The outline and the resize knob of what is picked.
pub fn draw_pick(on: &mut Pixmap, a: Area, unit: f32) {
    if let Some(p) = path(&[corners(pt(a.l, a.t), pt(a.r, a.b))], true, Affine::shift(0.0, 0.0)) {
        let stroke = Stroke { width: 1.5 * unit, dash: StrokeDash::new(vec![5.0 * unit, 4.0 * unit], 0.0), ..Default::default() };
        on.stroke_path(&p, &solid(0xFFFFFF, 255), &stroke, Transform::identity(), None);
    }
    for (r, c) in [(8.0, 0xFFFFFF), (6.0, 0x2F93C4)] {
        if let Some(p) = PathBuilder::from_circle(a.r, a.b, r * unit) {
            on.fill_path(&p, &solid(c, 255), FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// A picture for Slint out of a finished canvas.
pub fn shown(p: &Pixmap) -> slint::Image {
    slint::Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(p.data(), p.width(), p.height()))
}

/// A small square of the edited photo, for the strip.
pub fn thumb(pic: &Picture, e: &PhotoEdit, side: u32) -> slint::Image {
    let mut on = Pixmap::new(side, side).expect("not empty");
    let s = side as f32;
    let v = fit(e, e.crop, s, s);
    let k = (s / (e.frame_w() * e.crop.w())).max(s / (e.frame_h() * e.crop.h())) / v.a;
    draw(&mut on, pic, e, Affine::shift(s / 2.0, s / 2.0) * Affine::scale(k, k) * Affine::shift(-s / 2.0, -s / 2.0) * v, None);
    shown(&on)
}

fn jpeg(w: u32, h: u32, rgba: &[u8], quality: u8) -> Option<Vec<u8>> {
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(&rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(out)
}

/// The edited photo as a JPEG of the chosen quality. Nothing of the original file comes along: not what was cropped or covered, nor where
/// it was taken.
pub fn render(bytes: &[u8], e: &PhotoEdit, hd: bool) -> Option<Vec<u8>> {
    let (edge, quality) = plan(hd);
    // a small crop is read from more of the original
    let part = e.reach();
    let source = Picture::new(&crate::viewer::decode_photo(bytes, ((edge as f32 / part).round() as u32).min(8192))?)?;
    let scale = source.long().min(edge as f32 / part);
    let w = ((e.frame_w() * e.crop.w() * scale).round() as u32).max(1);
    let h = ((e.frame_h() * e.crop.h() * scale).round() as u32).max(1);
    let mut on = Pixmap::new(w, h)?;
    on.fill(Color::WHITE);
    let view = Affine::shift(-e.crop.l * e.frame_w() * scale, -e.crop.t * e.frame_h() * scale) * Affine::scale(scale, scale);
    draw(&mut on, &source, e, view, None);
    jpeg(w, h, on.data(), quality)
}

/// A photo brought down to the chosen quality, or `None` when it should go as it is: a GIF, one that moves or has see-through parts, a
/// format that can't be read here, one that would come out no smaller, or a screenshot in HD. The same rules as Android's MediaCompressor.
pub fn shrink(bytes: &[u8], hd: bool) -> Option<Vec<u8>> {
    let kind = image::guess_format(bytes).ok()?;
    let moves = kind == image::ImageFormat::Gif || (kind == image::ImageFormat::WebP && bytes.get(12..16) == Some(b"VP8X"));
    if moves {
        return None;
    }
    let (edge, quality) = plan(hd);
    let b = crate::viewer::decode_photo(bytes, edge)?;
    if kind != image::ImageFormat::Jpeg && b.as_slice().iter().any(|p| p.a < 255) {
        return None;
    }
    let out = jpeg(b.width(), b.height(), b.as_bytes(), quality)?;
    let whole = image::ImageReader::with_format(std::io::Cursor::new(bytes), kind).into_dimensions().is_ok_and(|(w, h)| w.max(h) <= edge);
    (!keeps_original(kind, bytes.len(), out.len(), whole, hd)).then_some(out)
}

pub fn put(on: &mut Pixmap, what: &Pixmap, x: f32, y: f32) {
    on.draw_pixmap(x.round() as i32, y.round() as i32, what.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Softens the shadow under words.
pub fn soften(p: &mut Pixmap, r: usize) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    for _ in 0..2 {
        box_blur(p.data_mut(), w, h, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> SharedPixelBuffer<Rgba8Pixel> {
        let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
        for (i, p) in b.make_mut_slice().iter_mut().enumerate() {
            let c = at(i as u32 % w, i as u32 / w);
            *p = Rgba8Pixel { r: c[0], g: c[1], b: c[2], a: 255 };
        }
        b
    }

    /// What was covered cannot be made out: a fine pattern becomes one even tone.
    #[test]
    fn hides_for_real() {
        let pic = Picture::new(&photo(960, 480, |x, y| if (x / 3 + y / 3) % 2 == 0 { [0; 3] } else { [255; 3] })).unwrap();
        for kind in [HideKind::Pixels, HideKind::Blur, HideKind::Black] {
            let mut on = Pixmap::new(960, 480).unwrap();
            let e = PhotoEdit { marks: vec![Mark::Hide { corners: corners(pt(0.25, 0.1), pt(0.75, 0.4)), kind }], ..PhotoEdit::new(1.0, 0.5) };
            draw(&mut on, &pic, &e, Affine::scale(960.0, 960.0), None);
            let seen: Vec<u8> = (300..640).map(|x| on.pixel(x, 240).unwrap().red()).collect();
            let (lo, hi) = (seen.iter().min().unwrap(), seen.iter().max().unwrap());
            assert!(hi - lo < 24, "{kind:?} {lo} {hi}");
            assert_ne!(on.pixel(10, 10), on.pixel(13, 10));
        }
    }

    #[test]
    fn renders_and_shrinks() {
        let b = photo(2400, 1800, |x, y| [(x * 7 % 251) as u8, (y * 3 % 241) as u8, if x < 1200 { 0 } else { 255 }]);
        let original = jpeg(2400, 1800, b.as_bytes(), 98).unwrap();
        let size = |b: &[u8]| image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().unwrap().into_dimensions().unwrap();
        let small = shrink(&original, false).unwrap();
        assert_eq!(size(&small), (2048, 1536));
        assert!(small.len() < original.len());
        // a screenshot stays sharp in HD
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(2400, 1800, b.as_bytes().to_vec()).unwrap()).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(shrink(&png, true).is_none());
        // the right half, on its side: only its blue is left
        let mut e = PhotoEdit::new(1.0, 0.75);
        e.crop = Area { l: 0.5, t: 0.0, r: 1.0, b: 1.0 };
        e.turn_left();
        let out = render(&original, &e, true).unwrap();
        assert_eq!(size(&out), (1800, 1200));
        let seen = image::load_from_memory(&out).unwrap().to_rgb8();
        assert!(seen.pixels().step_by(997).all(|p| p[2] > 180));
    }
}
