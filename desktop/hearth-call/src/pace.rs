//! Keeps the pictures of others in time with their sound on a busy computer. Making a picture bigger than it came looks
//! smoother but costs a lot, and when the processor has nothing left the decoder falls behind: the picture then runs
//! seconds after the sound. So that is only done while there is time for it.

use std::time::{Duration, Instant};

/// Making a picture may take this long on average, a quarter of the time between two pictures.
const MOST: f64 = 0.008;
/// Later than this, enlarging stops.
const LATE: i64 = 120_000;
/// Later than this, most pictures are not made at all, so that the decoder can catch up.
const VERY_LATE: i64 = 300_000;
const REST: Duration = Duration::from_secs(30);
const REST_MOST: Duration = Duration::from_secs(600);

pub struct Pace {
    took: f64,
    /// Now minus the time a picture was due, when all is well, in microseconds.
    usual: Option<i64>,
    late: i64,
    late_pictures: u32,
    skipped: u32,
    count: u32,
    plain_until: Option<Instant>,
    rest: Duration,
}

impl Pace {
    pub fn new() -> Pace {
        Pace { took: 0.0, usual: None, late: 0, late_pictures: 0, skipped: 0, count: 0, plain_until: None, rest: REST }
    }

    /// A picture came that was due at `due` (microseconds, on a clock that runs like `now`). False: skip it.
    pub fn came(&mut self, now: i64, due: i64, at: Instant) -> bool {
        if due > 0 {
            let behind = now - due;
            self.count = self.count.wrapping_add(1);
            // the usual moves up slowly, so that a lasting change on the line doesn't count as late for ever
            let usual = self.usual.map_or(behind, |u| u + i64::from(self.count % 10 == 0) * 1000).min(behind);
            self.usual = Some(usual);
            self.late = behind - usual;
        }
        self.late_pictures = if self.late > LATE { self.late_pictures + 1 } else { 0 };
        if self.late_pictures >= 5 {
            self.slow(at);
        }
        if self.late > VERY_LATE && self.skipped < 3 {
            self.skipped += 1;
            return false;
        }
        self.skipped = 0;
        true
    }

    pub fn late(&self) -> bool {
        self.late > LATE
    }

    /// The size to make a picture in, when `wanted` is the one it is shown in and `full` the one it came in.
    pub fn size(&self, full: (u32, u32), wanted: (u32, u32), at: Instant) -> (u32, u32) {
        let bigger = wanted.0 as u64 * wanted.1 as u64 > full.0 as u64 * full.1 as u64;
        if bigger && self.plain_until.is_some_and(|t| at < t) { full } else { wanted }
    }

    /// How long making the last picture took.
    pub fn made(&mut self, took: Duration, at: Instant) {
        self.took += (took.as_secs_f64() - self.took) * 0.1;
        if self.took > MOST {
            self.slow(at);
        }
    }

    fn slow(&mut self, at: Instant) {
        match self.plain_until {
            Some(t) if at < t => {
                // still late without enlarging: trying it again only makes sense once that is over
                if self.late_pictures > 0 {
                    self.plain_until = Some(t.max(at + self.rest));
                }
            }
            last => {
                self.rest = match last {
                    Some(t) if at.duration_since(t) < REST_MOST => (self.rest * 2).min(REST_MOST),
                    _ => REST,
                };
                self.plain_until = Some(at + self.rest);
                self.took = 0.0;
                log::info!("call: no time to enlarge pictures ({} ms late), leaving that out for {} s", self.late / 1000, self.rest.as_secs());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: (u32, u32) = (1280, 720);
    const BIG: (u32, u32) = (1920, 1080);

    /// `secs` of pictures, each `late` microseconds later than the one before; how many were made.
    fn run(p: &mut Pace, t: &mut Instant, now: &mut i64, due: &mut i64, secs: u32, later: i64) -> u32 {
        (0..secs * 30)
            .filter(|_| {
                *t += Duration::from_micros(33_333);
                *now += 33_333 + later;
                *due += 33_333;
                p.came(*now, *due, *t)
            })
            .count() as u32
    }

    #[test]
    fn enlarges_while_there_is_time() {
        let (mut p, mut t, mut now, mut due) = (Pace::new(), Instant::now(), 5_000_000, 1_000_000);
        assert_eq!(run(&mut p, &mut t, &mut now, &mut due, 60, 0), 1800);
        p.made(Duration::from_millis(3), t);
        assert_eq!(p.size(FULL, BIG, t), BIG);
    }

    #[test]
    fn a_busy_computer_stops_enlarging_and_skips_until_it_is_in_time_again() {
        let (mut p, mut t, mut now, mut due) = (Pace::new(), Instant::now(), 5_000_000, 1_000_000);
        run(&mut p, &mut t, &mut now, &mut due, 5, 0);
        assert!(run(&mut p, &mut t, &mut now, &mut due, 4, 10_000) < 90);
        assert_eq!(p.size(FULL, BIG, t), FULL);
        // making it smaller costs less than leaving it, so that goes on
        assert_eq!(p.size(FULL, (640, 360), t), (640, 360));
        // it catches up, and later tries again
        now = due + 4_000_000;
        assert_eq!(run(&mut p, &mut t, &mut now, &mut due, 1, 0), 30);
        assert_eq!(p.size(FULL, BIG, t), FULL);
        assert_eq!(p.size(FULL, BIG, t + REST), BIG);
    }

    #[test]
    fn slow_pictures_stop_it_too_and_each_time_for_longer() {
        let (mut p, t) = (Pace::new(), Instant::now());
        for _ in 0..30 {
            p.made(Duration::from_millis(20), t);
        }
        assert_eq!(p.size(FULL, BIG, t + REST / 2), FULL);
        let t = t + REST;
        assert_eq!(p.size(FULL, BIG, t), BIG);
        for _ in 0..30 {
            p.made(Duration::from_millis(20), t);
        }
        assert_eq!(p.size(FULL, BIG, t + REST), FULL);
    }
}
