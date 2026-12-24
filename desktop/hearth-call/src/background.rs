//! Blurs or removes what is behind the person in the camera picture, on the processor alone.

use std::time::Instant;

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

pub struct BackgroundFilter {
    finder: PersonFinder,
    /// The person mask, eased from picture to picture so its edge does not flicker.
    mask: Vec<f32>,
    size: (usize, usize),
    /// The picture made small: red, green, blue, and how much of the person is there.
    small: Vec<[f32; 4]>,
    spare: Vec<[f32; 4]>,
    average_ms: f32,
    slow_ms: f32,
    skipped: bool,
}

impl Default for BackgroundFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundFilter {
    pub fn new() -> Self {
        BackgroundFilter { finder: PersonFinder::new(), mask: Vec::new(), size: (0, 0), small: Vec::new(), spare: Vec::new(), average_ms: 0.0, slow_ms: SLOW_MS, skipped: false }
    }

    /// For a camera with this many pictures a second.
    pub fn keeping_up(&mut self, rate: u32) -> &mut Self {
        self.slow_ms = (1000.0 * SLOW_SHARE / rate.max(1) as f32).min(SLOW_MS);
        self
    }

    /// Changes the picture (RGBA, no padding) in place. False: it could not, and the picture still shows the room,
    /// so it must not go anywhere.
    #[must_use]
    pub fn apply(&mut self, rgba: &mut [u8], w: usize, h: usize, what: Background) -> bool {
        if what == Background::Off {
            return true;
        }
        if w < 16 || h < 16 || rgba.len() < w * h * 4 {
            return false;
        }
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
            // SAFETY: just checked that this processor has both.
            return unsafe { self.apply_avx2(rgba, w, h, what) };
        }
        self.apply_steps(rgba, w, h, what)
    }

    /// The same steps, compiled for the wider instructions nearly every PC has.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn apply_avx2(&mut self, rgba: &mut [u8], w: usize, h: usize, what: Background) -> bool {
        self.apply_steps(rgba, w, h, what)
    }

    #[inline(always)]
    fn apply_steps(&mut self, rgba: &mut [u8], w: usize, h: usize, what: Background) -> bool {
        let began = Instant::now();
        if self.size != (w, h) {
            self.size = (w, h);
            self.mask.clear();
        }
        // small enough to be quick, large enough for the finder (which looks at 144 rows)
        let f = (h / 180).max(1);
        let (sw, sh) = (w / f, h / f);
        self.shrink(rgba, w, f, sw, sh);
        let reuse = self.average_ms > self.slow_ms && !self.skipped && !self.mask.is_empty();
        self.skipped = reuse;
        if !reuse {
            self.find(sw, sh);
            if self.mask.iter().any(|m| !m.is_finite()) {
                self.mask.clear();
                return false;
            }
        }
        self.mask_to_small(sw, sh);
        match what {
            Background::Colour([r, g, b]) => {
                for p in &mut self.small {
                    *p = [r as f32, g as f32, b as f32, p[3]];
                }
            }
            _ => self.blur(sw, sh),
        }
        self.blend(rgba, w, h, f, sw, sh);
        let ms = began.elapsed().as_secs_f32() * 1000.0;
        // a skipped picture is quicker; only full ones say how fast this computer is
        if !reuse {
            self.average_ms = if self.average_ms == 0.0 { ms } else { self.average_ms * 0.9 + ms * 0.1 };
        }
        true
    }

    /// Averages f x f squares.
    #[inline(always)]
    fn shrink(&mut self, rgba: &[u8], w: usize, f: usize, sw: usize, sh: usize) {
        self.small.clear();
        self.small.resize(sw * sh, [0.0; 4]);
        let n = 1.0 / (f * f) as f32;
        let mut sums = vec![[0u32; 4]; sw];
        for (y, out) in self.small.chunks_exact_mut(sw).enumerate() {
            sums.fill([0; 4]);
            for row in 0..f {
                let line = &rgba[(y * f + row) * w * 4..][..sw * f * 4];
                for (s, square) in sums.iter_mut().zip(line.chunks_exact(f * 4)) {
                    for p in square.chunks_exact(4) {
                        for i in 0..4 {
                            s[i] += p[i] as u32;
                        }
                    }
                }
            }
            for (o, s) in out.iter_mut().zip(&sums) {
                *o = [s[0] as f32 * n, s[1] as f32 * n, s[2] as f32 * n, 0.0];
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
                o.copy_from_slice(&[p[0] / 255.0, p[1] / 255.0, p[2] / 255.0]);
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
    fn blend(&self, rgba: &mut [u8], w: usize, h: usize, f: usize, sw: usize, sh: usize) {
        let spots: Vec<(usize, usize, f32)> = (0..w).map(|x| scaled(x, f, sw)).collect();
        let mut line = vec![[0f32; 4]; sw];
        for y in 0..h {
            let (y0, y1, fy) = scaled(y, f, sh);
            let (up, low) = (&self.small[y0 * sw..][..sw], &self.small[y1 * sw..][..sw]);
            for ((l, u), d) in line.iter_mut().zip(up).zip(low) {
                for i in 0..4 {
                    l[i] = u[i] + (d[i] - u[i]) * fy;
                }
            }
            for (p, (x0, x1, fx)) in rgba[y * w * 4..][..w * 4].chunks_exact_mut(4).zip(&spots) {
                let (a, b) = (&line[*x0], &line[*x1]);
                if a[3] >= 1.0 && b[3] >= 1.0 {
                    continue; // all person
                }
                let m = a[3] + (b[3] - a[3]) * fx;
                let p: &mut [u8; 4] = p.try_into().unwrap();
                let mixed: [u8; 4] = std::array::from_fn(|i| {
                    let room = a[i] + (b[i] - a[i]) * fx;
                    // never outside 0 to 255: both sides are
                    unsafe { (room + (p[i] as f32 - room) * m + 0.5).to_int_unchecked::<i32>() as u8 }
                });
                *p = [mixed[0], mixed[1], mixed[2], p[3]];
            }
        }
    }
}

/// Spot i of n, seen in a row of m: the two neighbours and how far between them.
#[inline(always)]
fn between(i: usize, n: usize, m: usize) -> (usize, usize, f32) {
    let at = ((i as f32 + 0.5) * m as f32 / n as f32 - 0.5).clamp(0.0, (m - 1) as f32);
    let low = at as usize;
    (low, (low + 1).min(m - 1), at - low as f32)
}

/// The same for a picture made f times smaller, with m spots left.
fn scaled(i: usize, f: usize, m: usize) -> (usize, usize, f32) {
    between(i.min(m * f - 1), m * f, m)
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
            let mut p = before.clone();
            assert!(knowing(w, h).apply(&mut p, w, h, Background::Colour([10, 120, 200])));
            assert_eq!(at(&p, w, w / 2, h * 55 / 144), at(&before, w, w / 2, h * 55 / 144), "{w}x{h} person");
            for (x, y) in [(3, 3), (w - 1, 0), (w - 1, h * 3 / 4), (0, h - 1)] {
                assert_eq!(at(&p, w, x, y), [10, 120, 200], "{w}x{h} room at {x},{y}");
            }
        }
    }

    #[test]
    fn blur_evens_out_the_stripes() {
        let (w, h) = (1280, 720);
        let mut p = room(w, h);
        assert!(knowing(w, h).apply(&mut p, w, h, Background::Blur));
        let line: Vec<i32> = (40..240).map(|x| at(&p, w, x, 60)[0]).collect();
        let (low, high) = (line.iter().min().unwrap(), line.iter().max().unwrap());
        assert!(high - low < 60, "stripes still {low}..{high}");
        assert!(p.chunks_exact(4).all(|p| p[3] == 255));
    }

    #[test]
    fn off_changes_nothing() {
        let mut p = room(320, 240);
        let before = p.clone();
        assert!(BackgroundFilter::new().apply(&mut p, 320, 240, Background::Off));
        assert!(p == before);
    }
}
