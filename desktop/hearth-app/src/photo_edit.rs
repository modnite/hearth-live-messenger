//! What is done to a photo before it goes, kept apart from the picture itself so everything can be undone. Android has the same rules in
//! ui/send/PhotoEdit.kt: change both together.
//!
//! Points are in the picture's own space: its longer side is 1 long, whatever its size in pixels. The "frame" is the picture after turning
//! and flipping, straightened and enlarged just enough to have no empty corners; the crop is a part of the frame, from 0 to 1.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

pub fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

impl Pt {
    pub fn far(self, o: Pt) -> f32 {
        (self.x - o.x).hypot(self.y - o.y)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Area {
    pub const FULL: Area = Area { l: 0.0, t: 0.0, r: 1.0, b: 1.0 };
    pub fn w(&self) -> f32 {
        self.r - self.l
    }
    pub fn h(&self) -> f32 {
        self.b - self.t
    }
    pub fn mid(&self) -> Pt {
        pt((self.l + self.r) / 2.0, (self.t + self.b) / 2.0)
    }
    pub fn has(&self, p: Pt) -> bool {
        p.x >= self.l && p.x <= self.r && p.y >= self.t && p.y <= self.b
    }
    pub fn grown(&self, by: f32) -> Area {
        Area { l: self.l - by, t: self.t - by, r: self.r + by, b: self.b + by }
    }
    pub fn around(points: &[Pt]) -> Area {
        points.iter().fold(Area { l: f32::MAX, t: f32::MAX, r: f32::MIN, b: f32::MIN }, |a, p| Area { l: a.l.min(p.x), t: a.t.min(p.y), r: a.r.max(p.x), b: a.b.max(p.y) })
    }
}

/// x' = a·x + c·y + e, y' = b·x + d·y + f
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Affine {
    pub fn shift(x: f32, y: f32) -> Affine {
        Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x, f: y }
    }
    pub fn scale(x: f32, y: f32) -> Affine {
        Affine { a: x, b: 0.0, c: 0.0, d: y, e: 0.0, f: 0.0 }
    }
    pub fn turn(degrees: f32) -> Affine {
        let (s, c) = degrees.to_radians().sin_cos();
        Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
    }
    pub fn map(&self, p: Pt) -> Pt {
        pt(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f)
    }
    pub fn inverse(&self) -> Affine {
        let det = self.a * self.d - self.b * self.c;
        Affine {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        }
    }
    /// How much longer a line gets.
    pub fn size(&self) -> f32 {
        self.a.hypot(self.b)
    }
}

/// The left one after the right one.
impl std::ops::Mul for Affine {
    type Output = Affine;
    fn mul(self, o: Affine) -> Affine {
        Affine {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            e: self.a * o.e + self.c * o.f + self.e,
            f: self.b * o.e + self.d * o.f + self.f,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HideKind {
    Pixels,
    Blur,
    Black,
}

/// 0xRRGGBB
pub type Rgb = u32;

#[derive(Clone, PartialEq, Debug)]
pub enum Mark {
    /// Lines drawn on the picture: a pen stroke, an arrow (shaft and head), a box or a ring.
    Ink { lines: Vec<Vec<Pt>>, closed: bool, width: f32, color: Rgb, marker: bool },
    /// A covered part: four corners.
    Hide { corners: Vec<Pt>, kind: HideKind },
    Words(Words),
}

/// Words, always upright, centred on `at`. `size` is the letter size.
#[derive(Clone, PartialEq, Debug)]
pub struct Words {
    pub at: Pt,
    pub text: String,
    pub size: f32,
    pub color: Rgb,
    pub boxed: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct PhotoEdit {
    /// The picture's size, the longer side 1.
    pub w: f32,
    pub h: f32,
    /// Quarter turns clockwise, then a flip left to right, then the straightening, clockwise.
    pub quarter: u8,
    pub flip: bool,
    pub angle: f32,
    pub crop: Area,
    pub marks: Vec<Mark>,
}

impl PhotoEdit {
    pub fn new(w: f32, h: f32) -> PhotoEdit {
        PhotoEdit { w, h, quarter: 0, flip: false, angle: 0.0, crop: Area::FULL, marks: vec![] }
    }
    pub fn frame_w(&self) -> f32 {
        if self.quarter.is_multiple_of(2) { self.w } else { self.h }
    }
    pub fn frame_h(&self) -> f32 {
        if self.quarter.is_multiple_of(2) { self.h } else { self.w }
    }
    pub fn untouched(&self) -> bool {
        self.quarter == 0 && !self.flip && self.angle == 0.0 && self.crop == Area::FULL && self.marks.is_empty()
    }
    /// The longer side of what is kept. A cropped photo is looked at from closer by, so what is put on it is smaller to match.
    pub fn reach(&self) -> f32 {
        (self.frame_w() * self.crop.w()).max(self.frame_h() * self.crop.h())
    }

    /// From the picture's space to the frame's, both with the same unit.
    pub fn to_frame(&self) -> Affine {
        let (fw, fh) = (self.frame_w(), self.frame_h());
        let r = self.angle.abs().to_radians();
        let cover = r.cos() + (fw / fh).max(fh / fw) * r.sin();
        Affine::shift(fw / 2.0, fh / 2.0)
            * Affine::scale(cover, cover)
            * Affine::turn(self.angle)
            * Affine::scale(if self.flip { -1.0 } else { 1.0 }, 1.0)
            * Affine::turn(90.0 * self.quarter as f32)
            * Affine::shift(-self.w / 2.0, -self.h / 2.0)
    }

    pub fn turn_left(&mut self) {
        // seen in a mirror, a turn goes the other way
        self.quarter = (self.quarter + if self.flip { 1 } else { 3 }) % 4;
        let c = self.crop;
        self.crop = Area { l: c.t, t: 1.0 - c.r, r: c.b, b: 1.0 - c.l };
    }

    pub fn flip_over(&mut self) {
        self.flip = !self.flip;
        self.angle = -self.angle;
        let c = self.crop;
        self.crop = Area { l: 1.0 - c.r, t: c.t, r: 1.0 - c.l, b: c.b };
    }

    /// A ratio (longer side to shorter) lying the way the frame lies, as width to height.
    fn lying(&self, ratio: f32) -> f32 {
        if self.frame_w() >= self.frame_h() { ratio } else { 1.0 / ratio }
    }

    /// The same as width to height of the crop in parts of the frame.
    pub fn locked(&self, ratio: Option<f32>) -> Option<f32> {
        ratio.map(|r| self.lying(r) * self.frame_h() / self.frame_w())
    }

    /// The largest crop of this ratio around the middle.
    pub fn crop_to(&mut self, ratio: f32) {
        let want = self.lying(ratio);
        let have = self.frame_w() / self.frame_h();
        let cw = if have > want { want / have } else { 1.0 };
        let ch = if have > want { 1.0 } else { have / want };
        self.crop = Area { l: (1.0 - cw) / 2.0, t: (1.0 - ch) / 2.0, r: (1.0 + cw) / 2.0, b: (1.0 + ch) / 2.0 };
    }
}

/// The crop after dragging the held side by (dx, dy) of the frame. The grip is -1 for the left or top side, 1 for the right or bottom one,
/// 0 for neither; both 0 moves it. The ratio (width to height, in frame parts) is kept when given.
pub fn drag_crop(c: Area, grip: (i32, i32), dx: f32, dy: f32, ratio: Option<f32>) -> Area {
    const LEAST: f32 = 0.08;
    let (gx, gy) = grip;
    if grip == (0, 0) {
        let x = dx.min(1.0 - c.r).max(-c.l);
        let y = dy.min(1.0 - c.b).max(-c.t);
        return Area { l: c.l + x, t: c.t + y, r: c.r + x, b: c.b + y };
    }
    let mut n = c;
    if gx < 0 {
        n.l = (n.l + dx).min(n.r - LEAST).max(0.0);
    }
    if gx > 0 {
        n.r = (n.r + dx).max(n.l + LEAST).min(1.0);
    }
    if gy < 0 {
        n.t = (n.t + dy).min(n.b - LEAST).max(0.0);
    }
    if gy > 0 {
        n.b = (n.b + dy).max(n.t + LEAST).min(1.0);
    }
    let Some(ratio) = ratio else { return n };
    // The side that was dragged leads; the other follows, as far as the frame goes.
    let m = c.mid();
    let w = if gx != 0 { n.w() } else { n.h() * ratio };
    let room_w = if gx < 0 { c.r } else if gx > 0 { 1.0 - c.l } else { 2.0 * m.x.min(1.0 - m.x) };
    let room_h = if gy < 0 { c.b } else if gy > 0 { 1.0 - c.t } else { 2.0 * m.y.min(1.0 - m.y) };
    let w = w.min(room_w).min(room_h * ratio);
    let h = w / ratio;
    let l = if gx < 0 { c.r - w } else if gx > 0 { c.l } else { m.x - w / 2.0 };
    let t = if gy < 0 { c.b - h } else if gy > 0 { c.t } else { m.y - h / 2.0 };
    Area { l, t, r: l + w, b: t + h }
}

/// An arrow with its point at `to`, with a head that suits its thickness.
pub fn arrow(from: Pt, to: Pt, width: f32) -> Vec<Vec<Pt>> {
    let dir = (to.y - from.y).atan2(to.x - from.x);
    let head = (width * 3.6).max(0.02).min((from.far(to) * 0.6).max(width));
    let barb = |turn: f32| pt(to.x - head * (dir + turn).cos(), to.y - head * (dir + turn).sin());
    vec![vec![from, to], vec![barb(0.6), to, barb(-0.6)]]
}

/// The four corners of the box between two opposite ones.
pub fn corners(a: Pt, b: Pt) -> Vec<Pt> {
    vec![pt(a.x, a.y), pt(b.x, a.y), pt(b.x, b.y), pt(a.x, b.y)]
}

pub fn ring(a: Pt, b: Pt) -> Vec<Pt> {
    (0..64)
        .map(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 64.0).sin_cos();
            pt((a.x + b.x) / 2.0 + (b.x - a.x) / 2.0 * c, (a.y + b.y) / 2.0 + (b.y - a.y) / 2.0 * s)
        })
        .collect()
}

/// Steps back and forward through a photo's edits.
#[derive(Clone)]
pub struct History {
    states: Vec<PhotoEdit>,
    at: usize,
}

impl History {
    pub fn new(e: PhotoEdit) -> History {
        History { states: vec![e], at: 0 }
    }
    pub fn now(&self) -> &PhotoEdit {
        &self.states[self.at]
    }
    pub fn can_undo(&self) -> bool {
        self.at > 0
    }
    pub fn can_redo(&self) -> bool {
        self.at + 1 < self.states.len()
    }
    pub fn push(&mut self, e: PhotoEdit) {
        if &e != self.now() {
            self.states.truncate(self.at + 1);
            self.states.push(e);
            self.at += 1;
        }
    }
    pub fn undo(&mut self) {
        self.at = self.at.saturating_sub(1);
    }
    pub fn redo(&mut self) {
        self.at = (self.at + 1).min(self.states.len() - 1);
    }
}

/// How many cells the longer side of a picture has under Pixels and Blur: coarse enough that letters and faces cannot be made out.
pub const HIDE_CELLS: f32 = 48.0;

/// The colours to draw with, the same on every client.
pub const COLOURS: [Rgb; 8] = [0xFFFFFF, 0x1B1F23, 0xE5383B, 0xFF9F1C, 0xFFD60A, 0x2E9E4A, 0x2F93C4, 0x8A5CC2];

/// Slider places (0 to 100) to sizes in the picture's space, before a crop makes them smaller.
pub fn ink_width(place: i32) -> f32 {
    0.003 + 0.022 * place as f32 / 100.0
}
pub fn word_size(place: i32) -> f32 {
    0.025 + 0.125 * place as f32 / 100.0
}
pub fn word_place(size: f32) -> i32 {
    (((size - 0.025) / 0.125 * 100.0).round() as i32).clamp(0, 100)
}

/// Black or white, whichever reads on this colour.
pub fn words_on(c: Rgb) -> Rgb {
    let (r, g, b) = ((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32);
    if r * 0.3 + g * 0.59 + b * 0.11 > 160.0 { 0x1B1F23 } else { 0xFFFFFF }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Pt, x: f32, y: f32) {
        assert!((a.x - x).abs() < 1e-4 && (a.y - y).abs() < 1e-4, "{a:?} is not {x} {y}");
    }
    fn e() -> PhotoEdit {
        PhotoEdit::new(1.0, 0.75)
    }

    #[test]
    fn turns_and_flips() {
        near(e().to_frame().map(pt(0.0, 0.0)), 0.0, 0.0);
        let mut x = e();
        x.turn_left();
        near(x.to_frame().map(pt(1.0, 0.0)), 0.0, 0.0);
        let mut x = e();
        x.flip_over();
        near(x.to_frame().map(pt(1.0, 0.0)), 0.0, 0.0);
        x.turn_left();
        near(x.to_frame().map(pt(0.0, 0.0)), 0.0, 0.0);
    }

    #[test]
    fn straightening_leaves_no_empty_corners() {
        for angle in [-45.0, -12.0, 3.0, 30.0, 45.0] {
            for quarter in 0..4 {
                let x = PhotoEdit { angle, quarter, ..e() };
                let back = x.to_frame().inverse();
                for c in corners(pt(0.0, 0.0), pt(x.frame_w(), x.frame_h())) {
                    let p = back.map(c);
                    assert!(p.x > -1e-4 && p.x < x.w + 1e-4 && p.y > -1e-4 && p.y < x.h + 1e-4, "{angle} {quarter} {p:?}");
                }
            }
        }
    }

    #[test]
    fn crop_keeps_its_shape() {
        let mut x = e();
        x.crop_to(1.0);
        assert!((x.crop.w() * x.frame_w() - x.crop.h() * x.frame_h()).abs() < 1e-5);
        let r = x.locked(Some(1.0));
        for g in [(1, 1), (-1, -1), (1, 0), (0, -1)] {
            for d in [-0.3, 0.6] {
                let c = drag_crop(x.crop, g, d, d, r);
                assert!((c.w() - c.h() * r.unwrap()).abs() < 1e-4);
                assert!(c.l > -1e-4 && c.t > -1e-4 && c.r < 1.0001 && c.b < 1.0001, "{g:?} {d} {c:?}");
            }
        }
        let half = Area { l: 0.0, t: 0.0, r: 0.5, b: 0.5 };
        assert_eq!(drag_crop(half, (0, 0), 9.0, 9.0, None), Area { l: 0.5, t: 0.5, r: 1.0, b: 1.0 });
    }

    #[test]
    fn undo_and_redo() {
        let mut h = History::new(e());
        let mut t = e();
        t.turn_left();
        h.push(t.clone());
        t.angle = 4.0;
        h.push(t);
        h.undo();
        assert_eq!(h.now().angle, 0.0);
        h.undo();
        assert!(h.now().untouched() && !h.can_undo());
        h.redo();
        h.push(e());
        assert!(!h.can_redo());
    }
}
