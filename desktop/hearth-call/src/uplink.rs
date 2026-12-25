//! How my camera goes out. Normally in three sizes at once, so that everyone in the call gets the one their own line
//! can take. On a slow upload (mobile data) the three compete: the small ones are paid for first, the big one never
//! fits, and the other person sees 360 or 180 lines while part of the line stays unused. With only one other person in
//! the call one picture that adapts to the line looks much better, so that is sent then.
//!
//! The same rule and numbers are in the web app (uplink.ts) and the Android app (Uplink.kt): change all three together.

use std::time::{Duration, Instant};

use livekit::webrtc::stats::QualityLimitationReason;

/// A new picture needs this long before the estimate of the line means anything.
const SETTLE: Duration = Duration::from_secs(10);
const WEAK_FOR: Duration = Duration::from_secs(6);
const GOOD_FOR: Duration = Duration::from_secs(10);
const GOOD_FOR_MOST: Duration = Duration::from_secs(300);
/// Going back to three sizes and failing again within this time makes the next try wait twice as long.
const SOON: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    All,
    One,
}

pub struct Uplink {
    sending: Sending,
    changed: Instant,
    weak: Option<Instant>,
    good: Option<Instant>,
    patience: Duration,
    tried_before: bool,
}

impl Uplink {
    pub fn new(now: Instant) -> Uplink {
        Uplink { sending: Sending::All, changed: now, weak: None, good: None, patience: GOOD_FOR, tried_before: false }
    }

    pub fn sending(&self) -> Sending {
        self.sending
    }

    /// What to send from now on. `need` is what all sizes together may use and `available` what the network could
    /// take, in bits a second; `held_back` says that the network is what holds the picture back, `two` that only one
    /// other person is in the call.
    pub fn look(&mut self, now: Instant, need: f64, available: Option<f64>, held_back: bool, two: bool) -> Sending {
        if !two {
            if self.sending == Sending::One {
                self.change(Sending::All, now);
            }
            return self.sending;
        }
        let since = now.duration_since(self.changed);
        let Some(available) = available.filter(|_| since >= SETTLE) else { return self.sending };
        if self.sending == Sending::All {
            self.weak = (held_back && available < need * 0.75).then(|| self.weak.unwrap_or(now));
            if self.weak.is_some_and(|t| now.duration_since(t) >= WEAK_FOR) {
                self.patience = if self.tried_before && since < SOON { (self.patience * 2).min(GOOD_FOR_MOST) } else { GOOD_FOR };
                self.change(Sending::One, now);
            }
        } else {
            self.good = (available >= need * 1.1).then(|| self.good.unwrap_or(now));
            if self.good.is_some_and(|t| now.duration_since(t) >= self.patience) {
                self.tried_before = true;
                self.change(Sending::All, now);
            }
        }
        self.sending
    }

    /// The line is a different one, or the camera was just turned on: what was learned before no longer counts.
    pub fn new_line(&mut self, now: Instant) {
        *self = Uplink { sending: self.sending, ..Uplink::new(now) };
    }

    fn change(&mut self, to: Sending, now: Instant) {
        self.sending = to;
        self.changed = now;
        self.weak = None;
        self.good = None;
    }
}

/// Whether the network is what holds the biggest picture back. For each size that is sent: is it the biggest, how many
/// pictures a second, and the reason WebRTC gives, which it often leaves out when there are several sizes. Then it
/// shows in the biggest one being sent only now and then while the small ones run on.
pub fn held_back(sizes: &[(bool, f64, QualityLimitationReason)]) -> bool {
    let Some((_, rate, reason)) = sizes.iter().find(|s| s.0) else { return false };
    let most = sizes.iter().map(|s| s.1).fold(0.0, f64::max);
    match reason {
        QualityLimitationReason::Bandwidth => true,
        QualityLimitationReason::Cpu => false,
        _ => rate * 2.0 < most,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEED: f64 = 2_300_000.0;

    struct Call(Uplink, Instant);
    impl Call {
        fn new() -> Call {
            let t = Instant::now();
            Call(Uplink::new(t), t)
        }
        fn run(&mut self, from: u64, to: u64, kbps: f64, held_back: bool, two: bool) -> Vec<(u64, Sending)> {
            let mut changes = Vec::new();
            for at in (from..to).step_by(2) {
                let before = self.0.sending();
                let now = self.0.look(self.1 + Duration::from_secs(at), NEED, Some(kbps * 1000.0), held_back, two);
                if now != before {
                    changes.push((at, now));
                }
            }
            changes
        }
    }

    #[test]
    fn a_good_line_or_an_easy_picture_is_left_alone() {
        assert!(Call::new().run(0, 120, 4000.0, false, true).is_empty());
        assert!(Call::new().run(0, 120, 900.0, false, true).is_empty());
    }

    #[test]
    fn one_picture_on_a_slow_line_but_not_in_a_group() {
        let mut c = Call::new();
        assert!(c.run(0, 60, 900.0, true, false).is_empty());
        assert_eq!(c.run(60, 80, 900.0, true, true), [(66, Sending::One)]);
        assert_eq!(c.run(80, 90, 900.0, true, false), [(80, Sending::All)]);
    }

    #[test]
    fn waits_longer_after_each_failure() {
        let mut c = Call::new();
        assert_eq!(c.run(0, 20, 900.0, true, true), [(16, Sending::One)]);
        assert_eq!(c.run(20, 60, 3000.0, false, true), [(36, Sending::All)]);
        assert_eq!(c.run(60, 80, 900.0, true, true), [(66, Sending::One)]);
        assert_eq!(c.run(80, 140, 3000.0, false, true), [(100, Sending::All)]);
    }

    #[test]
    fn a_starved_big_picture_is_held_back() {
        use QualityLimitationReason::*;
        assert!(held_back(&[(false, 30.0, None), (false, 30.0, None), (true, 11.0, None)]));
        assert!(held_back(&[(false, 30.0, None), (true, 30.0, Bandwidth)]));
        assert!(!held_back(&[(false, 30.0, None), (true, 29.0, None)]));
        assert!(!held_back(&[(false, 30.0, None), (true, 5.0, Cpu)]));
    }

    #[test]
    fn forgets_the_old_line() {
        let mut c = Call::new();
        c.run(0, 20, 900.0, true, true);
        c.0.new_line(c.1 + Duration::from_secs(20));
        assert_eq!(c.run(20, 60, 3000.0, false, true), [(40, Sending::All)]);
    }
}
