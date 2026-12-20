//! Reconnect schedule for the /ws channel. The server pings every 25 s and declares a user offline after
//! 20 s, so recovery has to be fast at first and patient later.

use rand::Rng;
use std::time::Duration;

pub const DEFAULT_MIN: Duration = Duration::from_secs(1);
pub const DEFAULT_MAX: Duration = Duration::from_secs(30);

/// Attempt 0 yields `min`; each attempt doubles up to `max`; jitter spreads a fleet of reconnecting clients
/// without ever going below `min` or above `max`. `jitter_fraction` is clamped to 0..=1.
pub fn delay<R: Rng + ?Sized>(attempt: i64, min: Duration, max: Duration, jitter_fraction: f64, random: Option<&mut R>) -> Duration {
    let attempt = attempt.max(0);
    let max = if max < min { min } else { max };
    let jitter = if jitter_fraction.is_nan() { 0.0 } else { jitter_fraction.clamp(0.0, 1.0) };

    let min_ms = min.as_secs_f64() * 1000.0;
    let max_ms = max.as_secs_f64() * 1000.0;

    // Cap the exponent before it overflows: 2^20 * min is already past any sane max.
    let exponent = attempt.min(20) as i32;
    let mut raw = min_ms * 2f64.powi(exponent);
    if raw.is_infinite() || raw > max_ms {
        raw = max_ms;
    }

    let mut ms = raw;
    if jitter > 0.0 {
        if let Some(r) = random {
            let spread = raw * jitter;
            ms = raw + (r.gen::<f64>() * 2.0 - 1.0) * spread;
        }
    }
    ms = ms.clamp(min_ms, max_ms);
    Duration::from_secs_f64(ms / 1000.0)
}

/// The default schedule (1 s .. 30 s, 20 % jitter).
pub fn default_delay(attempt: i64) -> Duration {
    delay(attempt, DEFAULT_MIN, DEFAULT_MAX, 0.2, Some(&mut rand::thread_rng()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    const MIN: Duration = Duration::from_secs(1);
    const MAX: Duration = Duration::from_secs(30);

    fn ms(d: Duration) -> f64 {
        d.as_secs_f64() * 1000.0
    }
    fn plain(attempt: i64, min: Duration, max: Duration) -> Duration {
        delay::<StdRng>(attempt, min, max, 0.0, None)
    }

    #[test]
    fn first_attempt_uses_the_floor() {
        assert!((ms(plain(0, MIN, MAX)) - 1000.0).abs() < 0.001);
    }

    #[test]
    fn attempts_double() {
        for (a, want) in [(0, 1000.0), (1, 2000.0), (2, 4000.0), (3, 8000.0)] {
            assert!((ms(plain(a, MIN, MAX)) - want).abs() < 0.001);
        }
    }

    #[test]
    fn ceiling_holds_forever() {
        for a in [5, 60, i32::MAX as i64, i64::MAX] {
            assert!((ms(plain(a, MIN, MAX)) - 30000.0).abs() < 0.001);
        }
    }

    #[test]
    fn negative_attempt_treated_as_first() {
        assert!((ms(plain(-5, MIN, MAX)) - 1000.0).abs() < 0.001);
    }

    #[test]
    fn jitter_stays_within_floor_and_ceiling() {
        let mut r = StdRng::seed_from_u64(12345);
        for attempt in 0..40 {
            for _ in 0..50 {
                let d = delay(attempt, MIN, MAX, 0.5, Some(&mut r));
                assert!(d >= MIN && d <= MAX, "attempt {attempt}");
            }
        }
    }

    #[test]
    fn jitter_actually_varies() {
        let mut r = StdRng::seed_from_u64(7);
        let first = delay(3, MIN, MAX, 0.5, Some(&mut r));
        let varied = (0..20).any(|_| delay(3, MIN, MAX, 0.5, Some(&mut r)) != first);
        assert!(varied, "jitter must not produce a fixed delay");
    }

    #[test]
    fn degenerate_inputs_are_sanitised() {
        assert!(ms(plain(0, Duration::ZERO, Duration::ZERO)).abs() < 0.001);
        assert!((ms(plain(0, MIN, Duration::ZERO)) - 1000.0).abs() < 0.001);
        let mut r = StdRng::seed_from_u64(1);
        let d = delay(1, MIN, MAX, 99.0, Some(&mut r));
        assert!(d >= MIN && d <= MAX);
    }
}
