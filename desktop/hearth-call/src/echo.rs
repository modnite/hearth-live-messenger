//! Keeps what the speakers play and what the microphone hears on one clock, for the echo canceller.
//!
//! The canceller learns how long a sound takes from the speakers back into the microphone. It used to get both in the
//! order the sound threads happened to deliver them, so on a busy computer that time jumped with every late thread and
//! every gap in the sound, and people heard themselves until it had learned again. Here every piece carries the moment
//! it is really played or recorded, counted in samples ([`now`]), and a late thread changes nothing.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::Instant;

use crate::audio::RATE;

const MS: i64 = RATE as i64 / 1000;
/// The canceller gets the played sound this much early, so that a clock that is a little off never puts the echo
/// before the sound that made it.
const LEAD: i64 = 10 * MS;
/// A stream this far from its clock was interrupted; less is the unevenness of the measuring.
const JUMP: i64 = 12 * MS;
/// Off by this much on average: the device's clock runs a little fast or slow.
const DRIFT: i64 = 6 * MS;
/// Windows takes sound in pieces this long, so the silence when a speaker runs dry is a multiple of it.
pub const PERIOD: i64 = 10 * MS;
/// What is remembered of the played sound.
const KEPT: i64 = 1000 * MS;

/// The canceller needs about this long to learn a new way from the speakers to the microphone.
const LEARNS: i64 = 800 * MS;
/// Echo stays in a room about this long.
const LINGERS: usize = 250 * MS as usize;
/// Quieter sound from the speakers (-46 dB) leaves no echo that matters.
const LOUD: i16 = 160;

/// This moment, in samples.
pub fn now() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    (START.get_or_init(Instant::now).elapsed().as_secs_f64() * RATE as f64) as i64
}

/// Where a stream's samples are on the clock. They follow each other without a gap until the measured moments say otherwise.
pub struct Place {
    /// How many looks in a row must agree that a stream was interrupted.
    looks: usize,
    /// Silence in between is a multiple of this.
    period: i64,
    next: Option<i64>,
    behind: VecDeque<i64>,
    average: f64,
    since_nudge: usize,
    pub interruptions: u32,
}

impl Place {
    pub fn new(looks: usize, period: i64) -> Place {
        Place { looks, period, next: None, behind: VecDeque::new(), average: 0.0, since_nudge: 0, interruptions: 0 }
    }

    /// Like [`Place::of`] for a stream that plays and has `queued` samples left at the moment `at`. Is that moment past
    /// the end of what it was given, then it ran dry and was silent in between, whatever it says about its queue.
    pub fn of_played(&mut self, (at, queued): (i64, i64), len: usize) -> i64 {
        if let Some(next) = self.next.as_mut() {
            let silent = (at - *next + self.period / 2).div_euclid(self.period) * self.period;
            if silent > MS {
                *next += silent;
                self.interruptions += 1;
                self.behind.clear();
            }
        }
        self.of(at + queued, len)
    }

    /// The place of the next `len` samples, of which the first was measured to be at `measured`. A measurement can be
    /// late, when the thread was held up between looking and counting, but hardly early.
    pub fn of(&mut self, measured: i64, len: usize) -> i64 {
        let Some(mut at) = self.next else {
            self.next = Some(measured + len as i64);
            return measured;
        };
        let off = measured - at;
        self.behind.push_back(off);
        if self.behind.len() > self.looks {
            self.behind.pop_front();
        }
        let least = if self.behind.len() == self.looks { self.behind.iter().copied().min().unwrap_or(0) } else { 0 };
        self.average += (off as f64 - self.average) * 0.05;
        self.since_nudge += 1;
        if off < -JUMP || least > JUMP {
            at += if off < -JUMP { off } else { least };
            self.interruptions += 1;
            self.behind.clear();
            self.average = 0.0;
        } else if self.average.abs() > DRIFT as f64 && self.since_nudge >= 10 {
            at += self.average.signum() as i64;
            self.since_nudge = 0;
        }
        self.next = Some(at + len as i64);
        at
    }
}

/// How much a playing stream still has queued, from the room it had for new sound. The first time, all of it was free.
#[derive(Default)]
pub struct Queue {
    size: Option<usize>,
}

impl Queue {
    /// This moment and what is still queued now that there is room for `frames` more, both in samples at [`RATE`].
    pub fn left(&mut self, frames: usize, rate: u32) -> (i64, i64) {
        let queued = self.size.get_or_insert(frames).saturating_sub(frames);
        (now(), queued as i64 * RATE as i64 / rate as i64)
    }
}

/// The last second of what the speakers played.
#[derive(Default)]
pub struct Played {
    samples: VecDeque<i16>,
    start: i64,
    /// Where the sound was last interrupted.
    broken: Option<i64>,
}

impl Played {
    fn end(&self) -> i64 {
        self.start + self.samples.len() as i64
    }

    pub fn put(&mut self, at: i64, sound: impl ExactSizeIterator<Item = i16>) {
        if !self.samples.is_empty() && (at - self.end()).abs() > MS {
            self.broken = Some(at);
        }
        if self.samples.is_empty() || at < self.start || at - self.end() > KEPT {
            self.samples.clear();
            self.start = at;
        }
        // earlier than expected: replaces what was put there; later: silence was played in between
        self.samples.resize((at - self.start) as usize, 0);
        self.samples.extend(sound);
        let extra = self.samples.len().saturating_sub(KEPT as usize);
        self.samples.drain(..extra);
        self.start += extra as i64;
    }

    /// What the canceller has to know for the sound recorded at `at`.
    pub fn heard_at(&self, at: i64, out: &mut [i16]) {
        let from = at + LEAD - self.start;
        for (i, o) in out.iter_mut().enumerate() {
            *o = usize::try_from(from + i as i64).ok().and_then(|k| self.samples.get(k)).copied().unwrap_or(0);
        }
    }

    pub fn broken(&self) -> Option<i64> {
        self.broken
    }

    /// Whether echo can be in the air at `at`.
    pub fn loud_around(&self, at: i64) -> bool {
        let end = usize::try_from(at + LEAD + 10 * MS - self.start).unwrap_or(0).min(self.samples.len());
        self.samples.range(end.saturating_sub(LINGERS)..end).any(|s| s.saturating_abs() > LOUD)
    }
}

/// After an interruption the time from the speakers to the microphone is a little different, and until the canceller has
/// learned it, it lets echo through. For that long the microphone is turned down while the speakers are playing.
#[derive(Default)]
pub struct Guard {
    seen: Option<i64>,
    until: i64,
    level: f32,
}

impl Guard {
    /// `broken`: where the played sound was last interrupted. `jumped`: the recording was, just now.
    pub fn quieten(&mut self, at: i64, sound: &mut [i16], broken: Option<i64>, jumped: bool, loud: impl FnOnce() -> bool) {
        if jumped {
            self.until = at + LEARNS;
        }
        if broken != self.seen {
            self.seen = broken;
            self.until = self.until.max(broken.unwrap_or(at).max(at) + LEARNS);
        }
        // `level` is how far it is turned down, so that it starts at nothing
        let goal = if at < self.until && loud() { 0.97 } else { 0.0 };
        let step = (goal - self.level) / sound.len() as f32;
        if goal == 0.0 && self.level < 0.001 {
            self.level = 0.0;
            return;
        }
        for s in sound {
            self.level += step;
            *s = (*s as f32 * (1.0 - self.level)) as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: i64 = 10 * MS;

    #[test]
    fn a_late_thread_moves_nothing() {
        let mut p = Place::new(3, PERIOD);
        let late = [0, 3, 0, 60, 0, 25, 14, 0, 0, 40];
        for (i, l) in late.iter().enumerate() {
            assert_eq!(p.of(i as i64 * FRAME + l * MS, FRAME as usize), i as i64 * FRAME);
        }
        assert_eq!(p.interruptions, 0);
    }

    #[test]
    fn a_gap_is_followed() {
        let mut p = Place::new(3, PERIOD);
        let mut at = 0;
        for i in 0..10 {
            let gap = if i >= 4 { 30 * MS } else { 0 };
            at = p.of(i * FRAME + gap, FRAME as usize);
        }
        assert_eq!(at, 9 * FRAME + 30 * MS);
        assert_eq!(p.interruptions, 1);
    }

    #[test]
    fn a_speaker_that_ran_dry_is_followed_at_once() {
        let mut p = Place::new(3, PERIOD);
        assert_eq!(p.of_played((0, 0), 960), 0);
        assert_eq!(p.of_played((50, 480), 480), 960);
        assert_eq!(p.of_played((1440 + 1100, 0), 960), 2400);
        assert_eq!(p.interruptions, 1);
    }

    #[test]
    fn the_microphone_is_turned_down_only_after_an_interruption_and_while_there_is_sound() {
        let mut g = Guard::default();
        let voice = [1000i16; 480];
        let mut heard = |at: i64, broken: Option<i64>, loud: bool| {
            let mut s = voice;
            g.quieten(at, &mut s, broken, false, || loud);
            s[479]
        };
        assert_eq!(heard(0, None, true), 1000);
        assert!(heard(480, Some(480), true) < 40);
        assert_eq!(heard(960, Some(480), false), 1000);
        assert!(heard(1440, Some(480), true) < 40);
        assert_eq!(heard(480 + LEARNS, Some(480), true), 1000);
    }

    #[test]
    fn a_slightly_fast_clock_is_followed_without_a_jump() {
        let mut p = Place::new(3, PERIOD);
        for i in 0..60_000i64 {
            // 10 minutes at 100 parts per million
            let measured = i * FRAME + i * FRAME / 10_000;
            assert!((p.of(measured, FRAME as usize) - measured).abs() < 8 * MS);
        }
        assert_eq!(p.interruptions, 0);
    }

    #[test]
    fn played_sound_is_found_by_its_moment() {
        let mut p = Played::default();
        p.put(1000, [1i16; 480].into_iter());
        p.put(1480 + 240, [2i16; 480].into_iter());
        let mut out = [9i16; 960];
        p.heard_at(1240 - LEAD, &mut out);
        assert_eq!((out[0], out[239], out[240], out[479], out[480], out[959]), (1, 1, 0, 0, 2, 2));
        // played earlier than thought: what was put there is replaced
        p.put(1480, [3i16; 480].into_iter());
        p.heard_at(1240 - LEAD, &mut out);
        assert_eq!((out[239], out[240], out[719], out[720]), (1, 3, 3, 0));
        p.heard_at(-100_000, &mut out);
        assert!(out.iter().all(|s| *s == 0));
    }
}
