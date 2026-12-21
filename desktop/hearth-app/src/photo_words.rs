//! Words on a photo: laid out with parley (which Slint uses too, with the same fonts) and drawn as outlines; emoji are the pictures in the
//! app's Noto set.
use crate::photo_draw::{put, soften};
use crate::photo_edit::{words_on, Area, Pt, Rgb, Words};
use parley::{Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

/// The widest a line gets, as part of the picture's width.
pub const WIDEST: f32 = 0.92;

fn lay_out(text: &str, size: f32, widest: f32) -> Layout<()> {
    let mut fonts = FontContext { collection: slint::fontique_012::shared_collection().clone(), source_cache: Default::default() };
    let mut cx = LayoutContext::new();
    let mut b = cx.ranged_builder(&mut fonts, text, 1.0, true);
    b.push_default(StyleProperty::FontSize(size));
    b.push_default(StyleProperty::FontWeight(FontWeight::SEMI_BOLD));
    b.push_default(FontFamily::Source("Selawik, system-ui, emoji, sans-serif".into()));
    let mut l: Layout<()> = b.build(text);
    l.break_all_lines(Some(widest.max(1.0)));
    l.align(Alignment::Center, AlignmentOptions::default());
    l
}

/// Width and height of the words, and how far their first letter is from the layout's left side.
fn extent(l: &Layout<()>) -> (f32, f32, f32) {
    let mut left = f32::MAX;
    let mut right = 0f32;
    for line in l.lines() {
        let m = line.metrics();
        left = left.min(m.offset);
        right = right.max(m.offset + m.advance - m.hanging_advance);
    }
    ((right - left.min(right)).max(0.0), l.height(), left.min(right))
}

/// The space the words take around `at`, with the room of their box; `unit` is the picture's longer side in pixels, `width` its width.
pub fn space(w: &Words, at: Pt, unit: f32, width: f32) -> Area {
    let size = w.size * unit;
    let (tw, th, _) = extent(&lay_out(&w.text, size, width * WIDEST));
    let (x, y) = (tw / 2.0 + size * 0.4, th / 2.0 + size * 0.18);
    Area { l: at.x - x, t: at.y - y, r: at.x + x, b: at.y + y }
}

struct Pen {
    b: PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.b.move_to(self.x + x, self.y - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.b.line_to(self.x + x, self.y - y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.b.quad_to(self.x + cx, self.y - cy, self.x + x, self.y - y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.b.cubic_to(self.x + ax, self.y - ay, self.x + bx, self.y - by, self.x + x, self.y - y);
    }
    fn close(&mut self) {
        self.b.close();
    }
}

fn rgba(c: Rgb, a: u8) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

/// A colour glyph out of the font's own pictures (Noto keeps 136 px PNGs).
fn picture(on: &mut Pixmap, font: &FontRef, g: GlyphId, size: f32, x: f32, y: f32) -> bool {
    use skrifa::bitmap::{BitmapData, Origin};
    let Some(b) = font.bitmap_strikes().glyph_for_size(Size::new(size), g) else { return false };
    let BitmapData::Png(png) = b.data else { return false };
    let Ok(img) = image::load_from_memory_with_format(png, image::ImageFormat::Png).map(|i| i.to_rgba8()) else { return false };
    let Some(mut p) = Pixmap::new(img.width(), img.height()) else { return false };
    for (to, from) in p.pixels_mut().iter_mut().zip(img.pixels()) {
        *to = tiny_skia::ColorU8::from_rgba(from[0], from[1], from[2], from[3]).premultiply();
    }
    let k = size / b.ppem_y;
    let top = if b.placement_origin == Origin::TopLeft { y - b.bearing_y * k } else { y - (b.bearing_y + img.height() as f32) * k };
    // shrunk by more than half: averaged first, or it would shimmer
    let mut k = k;
    while k < 0.5 && p.width() > 2 && p.height() > 2 {
        let Some(mut half) = Pixmap::new(p.width() / 2, p.height() / 2) else { break };
        half.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, Transform::from_scale(0.5, 0.5), None);
        p = half;
        k *= 2.0;
    }
    let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
    on.draw_pixmap(0, 0, p.as_ref(), &paint, Transform::from_row(k, 0.0, 0.0, k, x + b.bearing_x * size / b.ppem_x, top), None);
    true
}

fn letters(on: &mut Pixmap, l: &Layout<()>, x: f32, y: f32, color: Rgb) {
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    paint.set_color(rgba(color, 255));
    for line in l.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else { continue };
            let font = run.run().font();
            let size = run.run().font_size();
            let Ok(f) = FontRef::from_index(font.data.as_ref(), font.index) else { continue };
            let place = f.axes().location(std::iter::empty::<(&str, f32)>());
            let outlines = f.outline_glyphs();
            for g in run.positioned_glyphs() {
                let id = GlyphId::new(g.id as u32);
                if picture(on, &f, id, size, x + g.x, y + g.y) {
                    continue;
                }
                let Some(o) = outlines.get(id) else { continue };
                let mut pen = Pen { b: PathBuilder::new(), x: x + g.x, y: y + g.y };
                if o.draw(DrawSettings::unhinted(Size::new(size), LocationRef::from(&place)), &mut pen).is_ok() {
                    if let Some(p) = pen.b.finish() {
                        on.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
                    }
                }
            }
        }
    }
}

pub fn draw(on: &mut Pixmap, w: &Words, at: Pt, unit: f32, width: f32) {
    if w.text.trim().is_empty() {
        return;
    }
    let size = w.size * unit;
    let l = lay_out(&w.text, size, width * WIDEST);
    let (tw, th, left) = extent(&l);
    let (x, y) = (at.x - tw / 2.0 - left, at.y - th / 2.0);
    if w.boxed {
        let a = Area { l: at.x - tw / 2.0 - size * 0.4, t: at.y - th / 2.0 - size * 0.18, r: at.x + tw / 2.0 + size * 0.4, b: at.y + th / 2.0 + size * 0.18 };
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(rgba(w.color, 255));
        if let Some(p) = rounded(a, size * 0.3) {
            on.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
        letters(on, &l, x, y, words_on(w.color));
        return;
    }
    // Near-black letters need a light edge; every other colour a dark one.
    let light = (w.color >> 16 & 255) + (w.color >> 8 & 255) + (w.color & 255) < 180;
    let room = (size * 0.3).ceil();
    if let Some(mut under) = Pixmap::new((tw + 2.0 * room).ceil().max(1.0) as u32, (th + 2.0 * room).ceil().max(1.0) as u32) {
        letters(&mut under, &l, room - left, room + size * 0.04, 0);
        for p in under.pixels_mut() {
            let a = (p.alpha() as f32 * 0.7) as u8;
            let v = if light { a } else { 0 };
            if let Some(c) = tiny_skia::PremultipliedColorU8::from_rgba(v, v, v, a) {
                *p = c;
            }
        }
        soften(&mut under, (size * 0.05).round().max(1.0) as usize);
        put(on, &under, at.x - tw / 2.0 - room, at.y - th / 2.0 - room);
    }
    letters(on, &l, x, y, w.color);
}

fn rounded(a: Area, r: f32) -> Option<tiny_skia::Path> {
    let k = r * 0.4477;
    let mut b = PathBuilder::new();
    b.move_to(a.l + r, a.t);
    b.line_to(a.r - r, a.t);
    b.cubic_to(a.r - k, a.t, a.r, a.t + k, a.r, a.t + r);
    b.line_to(a.r, a.b - r);
    b.cubic_to(a.r, a.b - k, a.r - k, a.b, a.r - r, a.b);
    b.line_to(a.l + r, a.b);
    b.cubic_to(a.l + k, a.b, a.l, a.b - k, a.l, a.b - r);
    b.line_to(a.l, a.t + r);
    b.cubic_to(a.l, a.t + k, a.l + k, a.t, a.l + r, a.t);
    b.close();
    b.finish()
}
