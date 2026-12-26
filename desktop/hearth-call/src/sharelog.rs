//! What each step of sharing a screen takes, written to the log while it is shared: a slow share on someone's PC
//! can't be told from here otherwise.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use livekit::webrtc::stats::RtcStats;

const EVERY: Duration = Duration::from_secs(10);

/// A step's pictures and time since the last line in the log.
pub struct Step {
    n: AtomicU32,
    micros: AtomicU64,
}

/// Getting the picture from the system.
pub static GRAB: Step = Step::new();
/// Colours, size and handing it to the call.
pub static MAKE: Step = Step::new();
/// My own view of it.
pub static OWN: Step = Step::new();
/// Microseconds that making the picture just grabbed took.
static LAST: AtomicU64 = AtomicU64::new(0);

impl Step {
    const fn new() -> Step {
        Step { n: AtomicU32::new(0), micros: AtomicU64::new(0) }
    }
    pub fn took(&self, time: Duration) {
        self.n.fetch_add(1, Ordering::Relaxed);
        self.micros.fetch_add(time.as_micros() as u64, Ordering::Relaxed);
    }
    /// Pictures a second and milliseconds for each.
    fn read(&self, secs: f64) -> (f64, f64) {
        let n = self.n.swap(0, Ordering::Relaxed) as f64;
        (n / secs, self.micros.swap(0, Ordering::Relaxed) as f64 / 1000.0 / n.max(1.0))
    }
}

/// Gets one picture; what making it took meanwhile (on this same thread) is not counted.
pub fn grabbing<T>(get: impl FnOnce() -> T) -> T {
    LAST.store(0, Ordering::Relaxed);
    let at = Instant::now();
    let got = get();
    if LAST.load(Ordering::Relaxed) > 0 {
        GRAB.took(at.elapsed().saturating_sub(Duration::from_micros(LAST.load(Ordering::Relaxed))));
    }
    got
}

/// Gets one picture, where getting and making are apart.
#[cfg(windows)]
pub fn timed<T>(get: impl FnOnce() -> T) -> T {
    let at = Instant::now();
    let got = get();
    GRAB.took(at.elapsed());
    got
}

/// Makes a picture for the others.
pub fn making<T>(make: impl FnOnce() -> T) -> T {
    let at = Instant::now();
    let made = make();
    MAKE.took(at.elapsed());
    LAST.store(at.elapsed().as_micros().max(1) as u64, Ordering::Relaxed);
    made
}

#[derive(Default)]
pub struct ShareLog {
    since: Option<Instant>,
    encoded: u32,
    time: f64,
    bytes: u64,
}

impl ShareLog {
    /// Once a second. `track`: the shared screen, if there is one.
    pub fn look(&mut self, stats: &[RtcStats], track: Option<&str>) {
        let source = track.and_then(|id| {
            stats.iter().find_map(|s| match s {
                RtcStats::MediaSource(m) if m.source.track_identifier == id => Some(&m.rtc.id),
                _ => None,
            })
        });
        let Some(source) = source else {
            self.since = None;
            return;
        };
        let Some(o) = stats.iter().find_map(|s| match s {
            RtcStats::OutboundRtp(o) if o.outbound.media_source_id == *source => Some(o),
            _ => None,
        }) else {
            return;
        };
        let was = self.since.map(|at| at.elapsed());
        if was.is_some_and(|w| w < EVERY) {
            return;
        }
        if let Some(was) = was {
            let secs = was.as_secs_f64();
            let (e, n) = (&o.outbound, o.outbound.frames_encoded.saturating_sub(self.encoded));
            let ((got, grab), (_, make), (own, own_ms)) = (GRAB.read(secs), MAKE.read(secs), OWN.read(secs));
            log::info!(
                "screen share: {got:.0}/s taken in {grab:.1} ms, made in {make:.1} ms; own view {own:.0}/s in {own_ms:.1} ms; {:.0}/s encoded in {:.1} ms by {}; {}x{} at {:.0} of {:.0} kbit/s, held back by {:?}",
                n as f64 / secs,
                (e.total_encode_time - self.time) * 1000.0 / n.max(1) as f64,
                e.encoder_implementation,
                e.frame_width,
                e.frame_height,
                o.sent.bytes_sent.saturating_sub(self.bytes) as f64 * 8.0 / 1000.0 / secs,
                e.target_bitrate / 1000.0,
                e.quality_limitation_reason,
            );
        }
        if was.is_none() {
            for step in [&GRAB, &MAKE, &OWN] {
                step.read(1.0);
            }
        }
        self.since = Some(Instant::now());
        (self.encoded, self.time, self.bytes) = (o.outbound.frames_encoded, o.outbound.total_encode_time, o.sent.bytes_sent);
    }
}
