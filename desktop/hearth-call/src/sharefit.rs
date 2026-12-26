//! How big my shared screen goes out. On a line that can't take all of it, a screen that moves (a video, a game) would
//! come out as a few pictures a second, and WebRTC's own way out of that leaves a page of text at 360 lines long after
//! it stopped moving. So: a still screen always goes out whole, and one that moves gets smaller until the pictures get
//! through. "Sharp text" always stays whole.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Lines of a full picture, and what is left of it on a slow line while it moves. A smaller window shrinks alike.
const LINES: [u32; 4] = [1080, 720, 540, 360];
/// Fewer than this part of the pictures getting through is choppy.
const ENOUGH: f64 = 0.7;
const CHOPPY_LOOKS: u32 = 2;
/// Going well for this many looks (one a second), the next larger size is tried. The first seconds of a share are always slow, whatever the line.
const FIRST_TRY: u32 = 4;
/// The same once a larger size didn't fit.
const PATIENCE: u32 = 15;
const PATIENCE_MOST: u32 = 300;

/// What the capturing thread and the call tell each other.
pub struct Flow {
    moving: AtomicBool,
    taken: AtomicU32,
    lines: AtomicU32,
}

impl Default for Flow {
    fn default() -> Self {
        Flow { moving: AtomicBool::new(false), taken: AtomicU32::new(0), lines: AtomicU32::new(LINES[0]) }
    }
}

impl Flow {
    pub fn took(&self, moving: bool) {
        self.taken.fetch_add(1, Ordering::Relaxed);
        self.moving.store(moving, Ordering::Relaxed);
    }
    /// The part of its size a picture is sent at now. A still one is always whole.
    pub fn part(&self) -> f64 {
        let lines = if self.moving.load(Ordering::Relaxed) { self.lines.load(Ordering::Relaxed) } else { LINES[0] };
        lines as f64 / LINES[0] as f64
    }
    pub fn whole(&self) {
        self.lines.store(LINES[0], Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct ShareFit {
    level: usize,
    choppy: u32,
    good: u32,
    patience: u32,
    /// Looks since a larger size was tried.
    tried: Option<u32>,
    /// What WebRTC thought the line takes, at the last look.
    line: f64,
    /// It still goes up, so a larger size that didn't fit may fit soon.
    growing: bool,
}

impl ShareFit {
    /// Once a second. `sent`: pictures that went out in that second.
    /// `line`: what WebRTC thinks the line takes. It begins low on every line, and while it still goes up nothing is known.
    pub fn look(&mut self, flow: &Flow, sent: f64, line: f64) {
        let rise = line / std::mem::replace(&mut self.line, line).max(1.0);
        // WebRTC goes up by at most 8 % a second, or in jumps after a test, for as long as nothing gets stuck
        self.growing = rise > 1.05;
        let taken = flow.taken.swap(0, Ordering::Relaxed) as f64;
        if sent < taken * ENOUGH && (rise > 1.1 || self.growing && sent > taken * ENOUGH / 2.0) {
            self.choppy = 0;
        } else if flow.moving.load(Ordering::Relaxed) {
            let before = self.level;
            let lines = self.step(taken, sent);
            if self.level != before {
                log::info!("screen share: {sent:.0} of {taken:.0} pictures got out, now {lines} lines while it moves");
            }
            flow.lines.store(lines, Ordering::Relaxed);
        } else {
            self.choppy = 0;
        }
    }

    fn step(&mut self, taken: f64, sent: f64) -> u32 {
        self.tried = self.tried.map(|t| t + 1);
        if sent < taken * ENOUGH {
            self.good = 0;
            self.choppy += 1;
            if self.choppy >= CHOPPY_LOOKS && self.level + 1 < LINES.len() {
                self.level += 1;
                self.choppy = 0;
                // the larger size didn't fit after all: wait longer before the next try
                self.patience = if self.tried.take().is_some_and(|t| t < PATIENCE) && !self.growing { (self.patience * 2).clamp(PATIENCE, PATIENCE_MOST) } else { FIRST_TRY };
            }
        } else {
            self.choppy = 0;
            self.good += 1;
            if self.level > 0 && self.good >= self.patience {
                self.level -= 1;
                self.good = 0;
                self.tried = Some(0);
            }
        }
        LINES[self.level]
    }
}

/// Tells moving pictures from a still page by a grid of points in the brightness of each picture.
#[derive(Default)]
pub struct Motion {
    before: Vec<u8>,
    begun: Option<Instant>,
    last: Option<Instant>,
    moving: bool,
}

impl Motion {
    /// A pointer or typing changes less than one in this many points...
    const PART: usize = 50;
    /// ...but what moves already goes on moving with this much: a quiet scene in a video.
    const PART_ON: usize = 250;
    const MOVES_FOR: Duration = Duration::from_millis(800);
    const STILL_FOR: Duration = Duration::from_millis(600);

    pub fn look(&mut self, now: Instant, y: &[u8], stride: usize, w: usize, h: usize) -> bool {
        let points: Vec<u8> = (0..h).step_by(8).flat_map(|row| y[row * stride..][..w].iter().step_by(8).copied()).collect();
        let part = if self.moving { Self::PART_ON } else { Self::PART };
        let changed = match self.before.len() == points.len() {
            true => self.before.iter().zip(&points).filter(|(a, b)| a.abs_diff(**b) > 12).count() * part > points.len(),
            false => false,
        };
        self.before = points;
        self.note(now, changed)
    }

    fn note(&mut self, now: Instant, changed: bool) -> bool {
        if changed {
            self.last = Some(now);
            let begun = *self.begun.get_or_insert(now);
            self.moving = self.moving || now.duration_since(begun) >= Self::MOVES_FOR;
        } else if self.last.is_none_or(|t| now.duration_since(t) >= Self::STILL_FOR) {
            self.begun = None;
            self.moving = false;
        }
        self.moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choppy_pictures_get_smaller_and_larger_again_later() {
        let mut f = ShareFit::default();
        assert_eq!((f.step(30.0, 6.0), f.step(30.0, 6.0)), (1080, 720));
        assert_eq!((f.step(30.0, 12.0), f.step(30.0, 12.0)), (720, 540));
        assert!((0..3).all(|_| f.step(30.0, 29.0) == 540));
        assert_eq!(f.step(30.0, 29.0), 720);
        // it doesn't fit: back, and longer until the next try, then twice as long
        assert_eq!((f.step(30.0, 12.0), f.step(30.0, 12.0)), (720, 540));
        assert!((0..14).all(|_| f.step(30.0, 29.0) == 540));
        assert_eq!(f.step(30.0, 29.0), 720);
        assert_eq!((f.step(30.0, 12.0), f.step(30.0, 12.0)), (720, 540));
        assert!((0..29).all(|_| f.step(30.0, 29.0) == 540));
        assert_eq!(f.step(30.0, 29.0), 720);
    }

    #[test]
    fn slow_capture_is_not_a_slow_line() {
        let mut f = ShareFit::default();
        assert!((0..10).all(|_| f.step(12.0, 11.0) == 1080));
    }

    #[test]
    fn a_short_scroll_is_still_and_a_video_is_not() {
        let (mut m, t) = (Motion::default(), Instant::now());
        let at = |ms: u64| t + Duration::from_millis(ms);
        assert!((0..15).all(|i| !m.note(at(i * 33), true)));
        assert!(!m.note(at(1200), false));
        assert!(!m.note(at(2000), true));
        // half the pictures are the same: 15 a second in a 30 a second share
        assert!((1..40).map(|i| m.note(at(2000 + i * 33), i % 2 == 0)).last().unwrap());
        assert!(!m.note(at(4500), false));
    }
}
