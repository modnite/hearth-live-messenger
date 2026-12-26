//! How fast a microphone or speaker really runs.
//!
//! Some Linux sound drivers say 48 kHz while the device runs at 16 or 44.1. Nothing converts that, so voices come out
//! too high and too fast (the "chipmunk" calls). The call server can't see it either, because WebRTC fills the missing
//! sound with silence. So the samples are counted against the clock, and a device that runs at another usual rate than
//! it says is converted from (or to) that one.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

const USUAL: [u32; 12] = [8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000];
/// How far off a measurement may be; 44.1 and 48 kHz are 8 % apart.
const NEAR: f64 = 0.03;
const WINDOW: Duration = Duration::from_millis(500);
/// So many measurements in a row must agree: a busy computer loses sound too, but never evenly.
const AGREE: u32 = 3;
/// Pieces closer together than this were handed over in one go.
const BURST: Duration = Duration::from_millis(2);
/// A longer silence is an interruption, not a pace.
const PAUSE: Duration = Duration::from_millis(250);

/// What was measured before, by device, so that the next call (or unmuting) starts right.
static KNOWN: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

pub struct TrueRate {
    device: String,
    says: u32,
    rate: u32,
    since: Option<Instant>,
    last: Option<Instant>,
    count: usize,
    seen: (u32, u32),
    told: bool,
}

impl TrueRate {
    /// `says`: the rate the device claims.
    pub fn new(says: u32) -> TrueRate {
        TrueRate { device: String::new(), says, rate: says, since: None, last: None, count: 0, seen: (0, 0), told: false }
    }

    /// Names the device ("microphone alsa_input..."), and starts with what is known about it.
    pub fn on(&mut self, device: String) {
        if let Some(rate) = KNOWN.lock().as_ref().and_then(|k| k.get(&device)) {
            self.rate = *rate;
        }
        self.device = device;
    }

    /// The device took or gave `samples` (per channel) at `now`. Returns the rate it really runs at.
    pub fn count(&mut self, samples: usize, now: Instant) -> u32 {
        let (Some(since), Some(last)) = (self.since, self.last) else {
            // the first piece belongs to the time before it
            (self.since, self.last, self.count) = (Some(now), Some(now), 0);
            return self.rate;
        };
        let gap = now.duration_since(last);
        if gap > PAUSE {
            (self.since, self.count, self.seen) = (Some(now), 0, (0, 0));
        } else {
            if gap > BURST && last.duration_since(since) >= WINDOW {
                self.measured(self.count as f64 / last.duration_since(since).as_secs_f64());
                (self.since, self.count) = (Some(last), 0);
            }
            if self.since == Some(now) || (self.count == 0 && gap <= BURST) {
                // still part of the piece the window starts with
            } else {
                self.count += samples;
            }
        }
        self.last = Some(now);
        self.rate
    }

    fn measured(&mut self, rate: f64) {
        let off = |r: u32| (rate / r as f64 - 1.0).abs();
        // a sound server converts a device that says 44.1 kHz itself, so what it gets wrong is stretched along
        let stretched = |r: u32| (r as u64 * 48_000 / 44_100) as u32;
        let nearest = USUAL.into_iter().chain(USUAL.map(stretched)).chain([self.says]).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(self.says);
        if off(nearest) > NEAR {
            self.seen = (0, 0);
            return;
        }
        self.seen = if self.seen.0 == nearest { (nearest, self.seen.1 + 1) } else { (nearest, 1) };
        if self.seen.1 >= AGREE && !self.told {
            self.told = true;
            log::info!("call: {} runs at {rate:.0} Hz (says {})", self.device, self.says);
        }
        if self.seen.1 >= AGREE && nearest != self.rate {
            log::warn!("call: {} is taken as {nearest} Hz instead of {}", self.device, self.rate);
            self.rate = nearest;
            if !self.device.is_empty() {
                KNOWN.lock().get_or_insert_default().insert(self.device.clone(), nearest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a device for `secs`: pieces of `piece` samples at `real` Hz, each `late(i)` ms late.
    fn run(it: &mut TrueRate, start: Instant, real: u32, piece: usize, secs: f64, late: impl Fn(usize) -> f64) -> u32 {
        let mut rate = 0;
        for i in 0..(secs * real as f64 / piece as f64) as usize {
            let at = i as f64 * piece as f64 / real as f64 + late(i) / 1000.0;
            rate = it.count(piece, start + Duration::from_secs_f64(at));
        }
        rate
    }

    #[test]
    fn the_real_rate_is_found() {
        for says in [44_100, 48_000] {
            for real in [8_000, 16_000, 24_000, 32_000, 44_100, 48_000, 96_000] {
                for piece in [480, 1024] {
                    let rate = run(&mut TrueRate::new(says), Instant::now(), real, piece, 3.0, |i| (i * 7 % 5) as f64);
                    assert_eq!(rate, real, "says {says}, pieces of {piece}");
                }
            }
        }
    }

    #[test]
    fn pieces_handed_over_together_count_once() {
        let (mut it, start, mut rate) = (TrueRate::new(48_000), Instant::now(), 0);
        for i in 0..150 {
            for (k, n) in [480, 480, 64].into_iter().enumerate() {
                rate = it.count(n, start + Duration::from_secs_f64(i as f64 * 1024.0 / 48_000.0 + k as f64 * 0.0001));
            }
        }
        assert_eq!(rate, 48_000);
    }

    #[test]
    fn a_busy_computer_changes_nothing() {
        // a clock 1 % off, and pieces lost or held up now and then
        assert_eq!(run(&mut TrueRate::new(48_000), Instant::now(), 48_480, 480, 5.0, |_| 0.0), 48_000);
        let (mut it, start) = (TrueRate::new(48_000), Instant::now());
        for i in 0..3000u64 {
            let busy = (i / 40) * 2_654_435_761 % 7;
            if i % 8 < busy {
                continue;
            }
            assert_eq!(it.count(480, start + Duration::from_millis(i * 10)), 48_000, "piece {i}");
        }
    }

    #[test]
    fn a_device_that_is_right_again_is_left_alone_again() {
        let (mut it, start) = (TrueRate::new(48_000), Instant::now());
        assert_eq!(run(&mut it, start, 16_000, 480, 3.0, |_| 0.0), 16_000);
        assert_eq!(run(&mut it, start + Duration::from_secs(4), 48_000, 480, 3.0, |_| 0.0), 48_000);
    }
}
