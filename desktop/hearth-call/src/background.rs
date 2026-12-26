//! Blurs or removes what is behind the person in the camera picture, on the processor alone.

use std::time::Instant;

use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};

use crate::person::{PersonFinder, H, W};

/// What happens to the room behind the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    #[default]
    Off,
    Blur,
    /// One plain colour, red green blue.
    Colour([u8; 3]),
}

/// Above this per picture (milliseconds) the person is looked for in every second picture only.
const SLOW_MS: f32 = 18.0;
/// The same, as a share of the time from one picture to the next, for fast cameras.
const SLOW_SHARE: f32 = 0.7;
/// While nobody moves the person is looked for in every third picture: that is most of the work, and gives the same.
const REST: u32 = 2;
/// The brightness of a spot (`BLOCK` x `BLOCK` of the small picture) changing by this much on average is a movement.
/// A camera's own noise stays well below it.
const MOVED: f32 = 3.0;
const BLOCK: usize = 20;

pub struct BackgroundFilter {
    finder: PersonFinder,
    /// The person mask, eased from picture to picture so its edge does not flicker.
    mask: Vec<f32>,
    size: (usize, usize),
    /// The picture made small: brightness, the two colour parts, and how much of the person is there.
    small: Vec<[f32; 4]>,
    spare: Vec<[f32; 4]>,
    average_ms: f32,
    slow_ms: f32,
    skipped: bool,
    /// The brightness of each spot when the person was last looked for, and how many pictures ago that was.
    seen: Vec<f32>,
    rested: u32,
}

impl Default for BackgroundFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundFilter {
    pub fn new() -> Self {
        BackgroundFilter { finder: PersonFinder::new(), mask: Vec::new(), size: (0, 0), small: Vec::new(), spare: Vec::new(), average_ms: 0.0, slow_ms: SLOW_MS, skipped: false, seen: Vec::new(), rested: 0 }
    }

    /// For a camera with this many pictures a second.
    pub fn keeping_up(&mut self, rate: u32) -> &mut Self {
        self.slow_ms = (1000.0 * SLOW_SHARE / rate.max(1) as f32).min(SLOW_MS);
        self
    }

    /// Changes the picture in place. False: it could not, and the picture still shows the room,
    /// so it must not go anywhere.
    #[must_use]
    pub fn apply(&mut self, picture: &mut I420Buffer, what: Background) -> bool {
        if what == Background::Off {
            return true;
        }
        if picture.width() < 16 || picture.height() < 16 {
            return false;
        }
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
            // SAFETY: just checked that this processor has both.
            return unsafe { self.apply_avx2(picture, what) };
        }
        self.apply_steps(picture, what)
    }

    /// The same steps, compiled for the wider instructions nearly every PC has.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn apply_avx2(&mut self, picture: &mut I420Buffer, what: Background) -> bool {
        self.apply_steps(picture, what)
    }

    #[inline(always)]
    fn apply_steps(&mut self, picture: &mut I420Buffer, what: Background) -> bool {
        let began = Instant::now();
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        if self.size != (w, h) {
            self.size = (w, h);
            self.mask.clear();
        }
        // small enough to be quick, large enough for the finder (which looks at 144 rows)
        let f = (h / 180).max(1);
        let (sw, sh) = (w / f, h / f);
        self.shrink(picture, sw, sh);
        let slow = self.average_ms > self.slow_ms && !self.skipped;
        let now = spots(&self.small, sw);
        let still = self.rested < REST && now.len() == self.seen.len() && now.iter().zip(&self.seen).all(|(a, b)| (a - b).abs() < MOVED);
        let reuse = (slow || still) && !self.mask.is_empty();
        self.skipped = reuse;
        self.rested = if reuse { self.rested + 1 } else { 0 };
        if !reuse {
            self.seen = now;
            self.find(sw, sh);
            if self.mask.iter().any(|m| !m.is_finite()) {
                self.mask.clear();
                return false;
            }
        }
        self.mask_to_small(sw, sh);
        match what {
            Background::Colour(rgb) => {
                let [y, u, v] = to_yuv(rgb.map(f32::from));
                for p in &mut self.small {
                    *p = [y, u, v, p[3]];
                }
            }
            _ => self.blur(sw, sh),
        }
        self.blend(picture, sw, sh);
        let ms = began.elapsed().as_secs_f32() * 1000.0;
        // a skipped picture is quicker; only full ones say how fast this computer is
        if !reuse {
            self.average_ms = if self.average_ms == 0.0 { ms } else { self.average_ms * 0.9 + ms * 0.1 };
        }
        true
    }

    #[inline(always)]
    fn shrink(&mut self, picture: &mut I420Buffer, sw: usize, sh: usize) {
        // twice the size: the colours, stored at half of it, then have the small picture's size
        let twice = picture.scale(sw as i32 * 2, sh as i32 * 2);
        let ((sy, su, sv), (y, u, v)) = (twice.strides(), twice.data());
        let row = |plane: &'_ [u8], stride: u32, r: usize, n: usize| -> std::ops::Range<usize> { let at = r * stride as usize; debug_assert!(at + n <= plane.len()); at..at + n };
        self.small.clear();
        self.small.resize(sw * sh, [0.0; 4]);
        for (r, out) in self.small.chunks_exact_mut(sw).enumerate() {
            let (up, low) = (&y[row(y, sy, 2 * r, sw * 2)], &y[row(y, sy, 2 * r + 1, sw * 2)]);
            let (u, v) = (&u[row(u, su, r, sw)], &v[row(v, sv, r, sw)]);
            for (((o, (a, b)), u), v) in out.iter_mut().zip(up.chunks_exact(2).zip(low.chunks_exact(2))).zip(u).zip(v) {
                *o = [(a[0] as u16 + a[1] as u16 + b[0] as u16 + b[1] as u16) as f32 * 0.25, *u as f32, *v as f32, 0.0];
            }
        }
    }

    /// How the picture sits in the finder's 16:9 view: left, top, width, height. Not stretched.
    fn placed(sw: usize, sh: usize) -> (usize, usize, usize, usize) {
        let s = (W as f32 / sw as f32).min(H as f32 / sh as f32);
        let (pw, ph) = (((sw as f32 * s) as usize).clamp(1, W), ((sh as f32 * s) as usize).clamp(1, H));
        ((W - pw) / 2, (H - ph) / 2, pw, ph)
    }

    fn find(&mut self, sw: usize, sh: usize) {
        let (left, top, pw, ph) = Self::placed(sw, sh);
        let input = self.finder.input();
        input.fill(0.0);
        let spots: Vec<_> = (0..pw).map(|x| between(x, pw, sw)).collect();
        for y in 0..ph {
            let (y0, y1, fy) = between(y, ph, sh);
            let (up, low) = (&self.small[y0 * sw..][..sw], &self.small[y1 * sw..][..sw]);
            let line = &mut input[((y + top) * W + left) * 3..][..pw * 3];
            for (o, &(x0, x1, fx)) in line.chunks_exact_mut(3).zip(&spots) {
                let p = mix(&up[x0], &up[x1], &low[x0], &low[x1], fx, fy);
                o.copy_from_slice(&to_rgb(p[0], p[1], p[2]));
            }
        }
        let found = self.finder.run();
        if self.mask.is_empty() {
            self.mask = found.to_vec();
        } else {
            for (m, new) in self.mask.iter_mut().zip(found) {
                // follow real movement at once, ease the small wobble of the edge
                let k = 0.45 + (new - *m).abs() * 0.55;
                *m += (new - *m) * k;
            }
        }
    }

    #[inline(always)]
    fn mask_to_small(&mut self, sw: usize, sh: usize) {
        let (left, top, pw, ph) = Self::placed(sw, sh);
        let spots: Vec<_> = (0..sw).map(|x| between(x, sw, pw)).collect();
        for (y, line) in self.small.chunks_exact_mut(sw).enumerate().take(sh) {
            let (y0, y1, fy) = between(y, sh, ph);
            let (a, b) = (&self.mask[(y0 + top) * W + left..][..pw], &self.mask[(y1 + top) * W + left..][..pw]);
            for (o, &(x0, x1, fx)) in line.iter_mut().zip(&spots) {
                let up = a[x0] + (a[x1] - a[x0]) * fx;
                let low = b[x0] + (b[x1] - b[x0]) * fx;
                // a firmer edge than the finder gives
                let t = ((up + (low - up) * fy - 0.35) / 0.5).clamp(0.0, 1.0);
                o[3] = t * t * (3.0 - 2.0 * t);
            }
        }
    }

    /// Blurs the room only: the person does not smear into it as a glow.
    #[inline(always)]
    fn blur(&mut self, sw: usize, sh: usize) {
        let masks: Vec<f32> = self.small.iter().map(|p| p[3]).collect();
        for p in &mut self.small {
            // a trace is kept so a spot deep inside the person still has a colour
            let room = (1.0 - p[3]).max(0.002);
            *p = [p[0] * room, p[1] * room, p[2] * room, room];
        }
        let r = (sh / 24).max(2);
        self.spare.resize(sw * sh, [0.0; 4]);
        // two rounds of averaging along rows and columns look like a soft lens blur; each pass
        // turns the picture on its side, so both directions are the same quick loop
        for _ in 0..2 {
            average_and_turn(&self.small, &mut self.spare, sw, sh, r);
            average_and_turn(&self.spare, &mut self.small, sh, sw, r);
        }
        for (p, m) in self.small.iter_mut().zip(masks) {
            let n = 1.0 / p[3];
            *p = [p[0] * n, p[1] * n, p[2] * n, m];
        }
    }

    #[inline(always)]
    fn blend(&self, picture: &mut I420Buffer, sw: usize, sh: usize) {
        let (w, h) = (picture.width(), picture.height());
        // The room, and next to it the mask: once in the place of the brightness and once, at half the size, in the
        // place of a colour. Made as large as the picture they fit its planes spot by spot.
        let (mut room, mut mask) = (I420Buffer::new(sw as u32, sh as u32), I420Buffer::new(sw as u32, sh as u32));
        {
            let ((sy, su, sv), (msy, msu, _)) = (room.strides(), mask.strides());
            let ((y, u, v), (my, mu, _)) = (room.data_mut(), mask.data_mut());
            for (r, line) in self.small.chunks_exact(sw).enumerate() {
                let (y, my) = (&mut y[r * sy as usize..][..sw], &mut my[r * msy as usize..][..sw]);
                for ((p, y), m) in line.iter().zip(y).zip(my) {
                    (*y, *m) = ((p[0] + 0.5) as u8, (p[3] * 255.0 + 0.5) as u8);
                }
            }
            for r in 0..sh.div_ceil(2) {
                let (up, low) = (&self.small[2 * r * sw..][..sw], &self.small[(2 * r + 1).min(sh - 1) * sw..][..sw]);
                for x in 0..sw.div_ceil(2) {
                    let next = (2 * x + 1).min(sw - 1);
                    let [_, cu, cv, m]: [f32; 4] = std::array::from_fn(|i| (up[2 * x][i] + up[next][i] + low[2 * x][i] + low[next][i]) * 0.25);
                    u[r * su as usize + x] = (cu + 0.5) as u8;
                    v[r * sv as usize + x] = (cv + 0.5) as u8;
                    mu[r * msu as usize + x] = (m * 255.0 + 0.5) as u8;
                }
            }
        }
        let (room, mask) = (room.scale(w as i32, h as i32), mask.scale(w as i32, h as i32));
        let ((sy, su, sv), (rsy, rsu, rsv), (msy, msu, _)) = (picture.strides(), room.strides(), mask.strides());
        let ((y, u, v), (ry, ru, rv), (my, mu, _)) = (picture.data_mut(), room.data(), mask.data());
        let (cw, ch) = (w.div_ceil(2) as usize, h.div_ceil(2) as usize);
        mix_plane((y, sy), (ry, rsy), (my, msy), w as usize, h as usize);
        mix_plane((u, su), (ru, rsu), (mu, msu), cw, ch);
        mix_plane((v, sv), (rv, rsv), (mu, msu), cw, ch);
    }
}

/// The picture where the mask is 255, the room where it is 0.
#[inline(always)]
fn mix_plane(picture: (&mut [u8], u32), room: (&[u8], u32), mask: (&[u8], u32), w: usize, h: usize) {
    let lines = picture.0.chunks_mut(picture.1 as usize).zip(room.0.chunks(room.1 as usize)).zip(mask.0.chunks(mask.1 as usize));
    for ((p, r), m) in lines.take(h) {
        for ((p, r), m) in p[..w].iter_mut().zip(&r[..w]).zip(&m[..w]) {
            let both = *p as u16 * *m as u16 + *r as u16 * (255 - *m as u16) + 128;
            *p = ((both + (both >> 8)) >> 8) as u8;
        }
    }
}

/// Red, green and blue from 0 to 1, out of video's own colours (BT.601, black at 16 and white at 235).
#[inline(always)]
fn to_rgb(y: f32, u: f32, v: f32) -> [f32; 3] {
    let (y, u, v) = ((y - 16.0) * 1.164, u - 128.0, v - 128.0);
    [y + 1.596 * v, y - 0.392 * u - 0.813 * v, y + 2.017 * u].map(|c| (c / 255.0).clamp(0.0, 1.0))
}

fn to_yuv([r, g, b]: [f32; 3]) -> [f32; 3] {
    [16.0 + 0.257 * r + 0.504 * g + 0.098 * b, 128.0 - 0.148 * r - 0.291 * g + 0.439 * b, 128.0 + 0.439 * r - 0.368 * g - 0.071 * b]
}

/// The average brightness of each `BLOCK` x `BLOCK` square.
#[inline(always)]
fn spots(small: &[[f32; 4]], sw: usize) -> Vec<f32> {
    let mut out = Vec::new();
    for rows in small.chunks(sw * BLOCK) {
        let from = out.len();
        out.resize(from + sw.div_ceil(BLOCK), 0.0);
        for line in rows.chunks_exact(sw) {
            for (o, block) in out[from..].iter_mut().zip(line.chunks(BLOCK)) {
                *o += block.iter().map(|p| p[0]).sum::<f32>() / (block.len() * (rows.len() / sw)) as f32;
            }
        }
    }
    out
}

/// Spot i of n, seen in a row of m: the two neighbours and how far between them.
#[inline(always)]
fn between(i: usize, n: usize, m: usize) -> (usize, usize, f32) {
    let at = ((i as f32 + 0.5) * m as f32 / n as f32 - 0.5).clamp(0.0, (m - 1) as f32);
    let low = at as usize;
    (low, (low + 1).min(m - 1), at - low as f32)
}

#[inline(always)]
fn mix(a: &[f32; 4], b: &[f32; 4], c: &[f32; 4], d: &[f32; 4], fx: f32, fy: f32) -> [f32; 4] {
    std::array::from_fn(|i| {
        let up = a[i] + (b[i] - a[i]) * fx;
        let low = c[i] + (d[i] - c[i]) * fx;
        up + (low - up) * fy
    })
}

/// Averages every spot with r neighbours each side along its row, writing rows as columns.
#[inline(always)]
fn average_and_turn(from: &[[f32; 4]], to: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    let n = 1.0 / (2 * r + 1) as f32;
    for (y, row) in from.chunks_exact(w).enumerate().take(h) {
        let mut sum = [0f32; 4];
        for k in 0..=2 * r {
            let p = &row[k.saturating_sub(r).min(w - 1)];
            for i in 0..4 {
                sum[i] += p[i];
            }
        }
        for x in 0..w {
            // rounding could otherwise leave a hair below nothing
            to[x * h + y] = std::array::from_fn(|i| (sum[i] * n).max(1e-6));
            let (new, old) = (&row[(x + r + 1).min(w - 1)], &row[x.saturating_sub(r)]);
            for i in 0..4 {
                sum[i] += new[i] - old[i];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stripy wall with a round head and shoulders, w x h.
    fn room(w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![255u8; w * h * 4];
        for (i, p) in out.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % w) as f32 / h as f32 * 144.0 - (w as f32 / h as f32 - 16.0 / 9.0) * 72.0, (i / w) as f32 / h as f32 * 144.0);
            let person = (x - 128.0).powi(2) + (y - 55.0).powi(2) < 784.0;
            let stripe = if (x as i32 / 6) % 2 == 0 { 40 } else { 210 };
            p[..3].copy_from_slice(&if person { [200, 150, 120] } else { [stripe, stripe, 90] });
        }
        out
    }

    /// Through the filter, as RGBA again.
    fn through(f: &mut BackgroundFilter, rgba: &[u8], w: usize, h: usize, what: Background) -> Vec<u8> {
        let mut p = crate::pixels::from_rgba(rgba, w as u32, h as u32);
        assert!(f.apply(&mut p, what));
        crate::screen::picture_in(&mut p, (w as u32, h as u32)).rgba.to_vec()
    }

    fn close(a: [i32; 3], b: [i32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 4)
    }

    fn at(p: &[u8], w: usize, x: usize, y: usize) -> [i32; 3] {
        std::array::from_fn(|i| p[(y * w + x) * 4 + i] as i32)
    }

    /// A filter that already knows where the person is: the round head, in the finder's view.
    fn knowing(w: usize, h: usize) -> BackgroundFilter {
        let mut f = BackgroundFilter::new();
        f.size = (w, h);
        f.mask = (0..W * H).map(|i| if ((i % W) as f32 - 128.0).powi(2) + ((i / W) as f32 - 55.0).powi(2) < 784.0 { 1.0 } else { 0.0 }).collect();
        f.average_ms = 1000.0; // "slow", so the next picture keeps this mask
        f
    }

    #[test]
    fn removes_the_room_and_keeps_the_person() {
        for (w, h) in [(1280, 720), (640, 480), (642, 361), (360, 640)] {
            let before = room(w, h);
            let p = through(&mut knowing(w, h), &before, w, h, Background::Colour([10, 120, 200]));
            assert!(close(at(&p, w, w / 2, h * 55 / 144), at(&before, w, w / 2, h * 55 / 144)), "{w}x{h} person");
            for (x, y) in [(3, 3), (w - 1, 0), (w - 1, h * 3 / 4), (0, h - 1)] {
                assert!(close(at(&p, w, x, y), [10, 120, 200]), "{w}x{h} room at {x},{y}: {:?}", at(&p, w, x, y));
            }
        }
    }

    #[test]
    fn blur_evens_out_the_stripes() {
        let (w, h) = (1280, 720);
        let p = through(&mut knowing(w, h), &room(w, h), w, h, Background::Blur);
        let line: Vec<i32> = (40..240).map(|x| at(&p, w, x, 60)[0]).collect();
        let (low, high) = (line.iter().min().unwrap(), line.iter().max().unwrap());
        assert!(high - low < 60, "stripes still {low}..{high}");
        assert!(p.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn looks_again_when_something_moves() {
        let (w, h) = (640, 360);
        let mut f = BackgroundFilter::new();
        f.slow_ms = f32::MAX;
        let mut looked = |rgba: &[u8]| {
            through(&mut f, rgba, w, h, Background::Blur);
            !f.skipped
        };
        let still = room(w, h);
        assert_eq!([looked(&still), looked(&still), looked(&still), looked(&still)], [true, false, false, true]);
        let mut hand = still.clone();
        for y in 40..120 {
            hand[(y * w + 60) * 4..][..80 * 4].fill(230);
        }
        assert!(looked(&hand));
        assert!(!looked(&hand));
    }

    #[test]
    fn off_changes_nothing() {
        let before = crate::pixels::from_rgba(&room(320, 240), 320, 240);
        let mut p = crate::pixels::from_rgba(&room(320, 240), 320, 240);
        assert!(BackgroundFilter::new().apply(&mut p, Background::Off));
        assert!(p.data() == before.data());
    }

    /// cargo test --release -p hearth-call how_long -- --ignored --nocapture
    #[test]
    #[ignore = "measures"]
    fn how_long() {
        let (w, h) = (1280, 720);
        let mut p = crate::pixels::from_rgba(&room(w, h), w as u32, h as u32);
        let mut f = BackgroundFilter::new();
        f.slow_ms = f32::MAX;
        for _ in 0..50 {
            assert!(f.apply(&mut p, Background::Blur));
        }
        let began = Instant::now();
        for _ in 0..50 {
            f.finder.run();
        }
        // what a picture takes when the person is looked for in it
        println!("blur {:.2} ms, of which finding the person {:.2} ms", f.average_ms, began.elapsed().as_secs_f64() * 20.0);
    }
}
