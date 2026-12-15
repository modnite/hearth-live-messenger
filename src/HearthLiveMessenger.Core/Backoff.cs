using System;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// Reconnect schedule for the /ws channel. The server pings every 25 s and declares a user
    /// offline after 20 s, so recovery has to be fast at first and patient later.
    /// </summary>
    public static class Backoff
    {
        public static readonly TimeSpan DefaultMin = TimeSpan.FromSeconds(1);
        public static readonly TimeSpan DefaultMax = TimeSpan.FromSeconds(30);

        /// <summary>
        /// attempt 0 yields min; each attempt doubles up to max; jitter spreads a fleet of
        /// reconnecting clients without ever going below min or above max.
        /// </summary>
        public static TimeSpan Delay(int attempt, TimeSpan min, TimeSpan max, double jitterFraction, Random random)
        {
            if (attempt < 0) attempt = 0;
            if (min < TimeSpan.Zero) min = TimeSpan.Zero;
            if (max < min) max = min;
            if (jitterFraction < 0) jitterFraction = 0;
            if (jitterFraction > 1) jitterFraction = 1;

            double minMs = min.TotalMilliseconds;
            double maxMs = max.TotalMilliseconds;

            // Cap the exponent before it overflows: 2^20 * minMs is already past any sane max.
            int exponent = Math.Min(attempt, 20);
            double raw = minMs * Math.Pow(2, exponent);
            if (double.IsInfinity(raw) || raw > maxMs) raw = maxMs;

            double ms = raw;
            if (jitterFraction > 0 && random != null)
            {
                double spread = raw * jitterFraction;
                ms = raw + (random.NextDouble() * 2 - 1) * spread;
            }

            if (ms < minMs) ms = minMs;
            if (ms > maxMs) ms = maxMs;
            return TimeSpan.FromMilliseconds(ms);
        }

        public static TimeSpan Delay(int attempt)
        {
            return Delay(attempt, DefaultMin, DefaultMax, 0.2, new Random());
        }
    }
}
