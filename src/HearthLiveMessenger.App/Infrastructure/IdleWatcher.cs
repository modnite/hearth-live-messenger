using System;
using System.Runtime.InteropServices;
using System.Windows.Threading;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Watches keyboard and mouse input across the whole session (not just this
    /// app) and reports when the user goes idle and comes back.
    /// </summary>
    internal sealed class IdleWatcher : IDisposable
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct LASTINPUTINFO
        {
            public uint cbSize;
            public uint dwTime;
        }

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetLastInputInfo(ref LASTINPUTINFO info);

        private readonly DispatcherTimer _timer;
        private bool _idle;

        public IdleWatcher()
        {
            _timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(15) };
            _timer.Tick += (s, e) => Check();
        }

        /// <summary>How long without input before <see cref="BecameIdle"/>. Zero turns it off.</summary>
        public TimeSpan Threshold { get; set; } = TimeSpan.FromMinutes(5);

        public event Action BecameIdle;
        public event Action BecameActive;

        public void Start() { _timer.Start(); }

        public void Stop()
        {
            _timer.Stop();
            _idle = false;
        }

        /// <summary>Time since the last keyboard or mouse input anywhere in the session.</summary>
        public static TimeSpan IdleTime()
        {
            var info = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)) };
            if (!GetLastInputInfo(ref info)) return TimeSpan.Zero;
            // Both are 32-bit tick counts, so unsigned subtraction survives the wrap.
            var elapsed = unchecked((uint)Environment.TickCount - info.dwTime);
            return TimeSpan.FromMilliseconds(elapsed);
        }

        private void Check()
        {
            if (Threshold <= TimeSpan.Zero)
            {
                if (_idle) { _idle = false; BecameActive?.Invoke(); }
                return;
            }

            var idle = IdleTime() >= Threshold;
            if (idle == _idle) return;
            _idle = idle;
            if (idle) BecameIdle?.Invoke();
            else BecameActive?.Invoke();
        }

        public void Dispose() { _timer.Stop(); }
    }
}
