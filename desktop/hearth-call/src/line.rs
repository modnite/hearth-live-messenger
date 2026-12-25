//! Tells a dead line from a quiet one, and notices when the computer moves to another network.

use std::net::{IpAddr, UdpSocket};
use std::time::{Duration, Instant};

use livekit::webrtc::stats::RtcStats;

/// Nothing heard for this long means the line is dead.
const SILENT_LIMIT: Duration = Duration::from_secs(5);
/// A call that was lost for this long is joined again.
const REJOIN_AFTER: Duration = Duration::from_secs(15);
/// Less than this is not worth a report.
const WORTH_A_REPORT: u64 = 2_000;

/// What went over the call's connections so far: bytes in and out without the network's own check-ups, and how many
/// of those were answered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    pub received: u64,
    pub answers: u64,
    pub sent: u64,
}

impl Traffic {
    /// `None` when there is nothing to measure yet.
    pub fn of(publisher: &[RtcStats], subscriber: &[RtcStats]) -> Option<Traffic> {
        let mut total = None;
        for s in publisher.iter().chain(subscriber) {
            if let RtcStats::CandidatePair(p) = s {
                let t: &mut Traffic = total.get_or_insert_with(Traffic::default);
                t.received += p.candidate_pair.bytes_received;
                t.answers += p.candidate_pair.responses_received;
                t.sent += p.candidate_pair.bytes_sent;
            }
        }
        total
    }
}

/// After a move from wifi to mobile data the network's own check-ups go on being answered over the new line while the
/// server still sends everything to the old one, so answers alone say nothing. But whoever sends sound or pictures gets
/// reports back all the time: sending with nothing coming back is a dead line. Only when nothing is sent do the answers
/// count.
///
/// The same rule is in the web app (pulse.ts) and the Android app (Pulse.kt): change all three together.
pub struct Line {
    last: Option<Traffic>,
    sent_then: u64,
    heard: Instant,
    lost_since: Option<Instant>,
}

impl Line {
    pub fn new(now: Instant) -> Line {
        Line { last: None, sent_then: 0, heard: now, lost_since: None }
    }

    /// (lost, time to join again)
    pub fn look(&mut self, traffic: Option<Traffic>, connected: bool, now: Instant) -> (bool, bool) {
        let heard = match (traffic, self.last) {
            (Some(t), Some(l)) => t.received != l.received || (t.answers != l.answers && t.sent.saturating_sub(self.sent_then) < WORTH_A_REPORT),
            _ => true,
        };
        if heard {
            self.heard = now;
            self.sent_then = traffic.map_or(0, |t| t.sent);
        }
        self.last = traffic;
        if connected && self.silent(now) < SILENT_LIMIT {
            self.lost_since = None;
            return (false, false);
        }
        let since = *self.lost_since.get_or_insert(now);
        (true, now.duration_since(since) >= REJOIN_AFTER)
    }

    /// How long nothing has been heard.
    fn silent(&self, now: Instant) -> Duration {
        now.duration_since(self.heard)
    }
}

/// The address this computer has on the network it would use now; `None` without one. Nothing is sent for this.
pub fn own_address() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // an address reserved for examples
    s.local_addr().ok().map(|a| a.ip()).filter(|a| !a.is_unspecified())
}

/// Says once when the computer moved to another network, or got its network back.
pub struct Moves {
    last: Option<IpAddr>,
}

impl Moves {
    pub fn new(now: Option<IpAddr>) -> Moves {
        Moves { last: now }
    }

    pub fn look(&mut self, now: Option<IpAddr>) -> bool {
        let moved = now.is_some() && now != self.last;
        self.last = now;
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(received: u64, answers: u64, sent: u64) -> Option<Traffic> {
        Some(Traffic { received, answers, sent })
    }

    #[test]
    fn a_quiet_call_is_not_a_lost_one() {
        let start = Instant::now();
        let mut l = Line::new(start);
        // the network's check-ups are answered every 3 s, nobody speaks
        for s in 0..60 {
            assert_eq!(l.look(t(500, s / 3, 900), true, start + Duration::from_secs(s)), (false, false), "second {s}");
        }
    }

    #[test]
    fn a_dead_line_is_noticed_and_joined_again() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut l = Line::new(start);
        assert_eq!(l.look(t(100, 1, 0), true, at(1)), (false, false));
        assert_eq!(l.look(t(100, 1, 0), true, at(5)), (false, false));
        assert_eq!(l.look(t(100, 1, 0), true, at(6)), (true, false));
        assert_eq!(l.look(t(100, 1, 0), true, at(20)), (true, false));
        assert_eq!(l.look(t(100, 1, 0), true, at(21)), (true, true));
        // back before that: nothing to do
        let mut l = Line::new(start);
        l.look(t(100, 1, 0), true, at(1));
        assert!(l.look(t(100, 1, 0), true, at(9)).0);
        assert_eq!(l.look(t(101, 1, 0), true, at(10)), (false, false));
    }

    #[test]
    fn answered_check_ups_do_not_hide_a_dead_line_while_i_send() {
        let start = Instant::now();
        let mut l = Line::new(start);
        let lost = (0..=6).map(|s| l.look(t(2_955_893, 13 + s, 9_000 * s), true, start + Duration::from_secs(s)).0).last();
        assert_eq!(lost, Some(true));
    }

    #[test]
    fn a_repair_that_never_ends_is_given_up() {
        let start = Instant::now();
        let mut l = Line::new(start);
        assert_eq!(l.look(None, false, start), (true, false));
        assert_eq!(l.look(None, false, start + Duration::from_secs(15)), (true, true));
    }

    #[test]
    fn a_move_is_told_once() {
        let (wifi, data) = ("192.168.0.4".parse().ok(), "10.44.1.2".parse().ok());
        let mut m = Moves::new(wifi);
        assert!(!m.look(wifi));
        assert!(m.look(data));
        assert!(!m.look(data));
        // gone, and back on the same network
        assert!(!m.look(None));
        assert!(m.look(data));
    }
}
