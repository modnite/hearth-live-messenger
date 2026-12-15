using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Flashes a window's taskbar button until the user brings it forward, the way
    /// the client signals a new message in a conversation that is open but not focused.
    /// </summary>
    internal static class TaskbarFlash
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct FLASHWINFO
        {
            public uint cbSize;
            public IntPtr hwnd;
            public uint dwFlags;
            public uint uCount;
            public uint dwTimeout;
        }

        private const uint FLASHW_STOP = 0;
        private const uint FLASHW_TRAY = 0x2;
        private const uint FLASHW_TIMERNOFG = 0xC;

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool FlashWindowEx(ref FLASHWINFO info);

        /// <summary>Flashes the taskbar button until the window is activated.</summary>
        public static void Start(Window window)
        {
            Flash(window, FLASHW_TRAY | FLASHW_TIMERNOFG);
        }

        public static void Stop(Window window)
        {
            Flash(window, FLASHW_STOP);
        }

        private static void Flash(Window window, uint flags)
        {
            if (window == null) return;
            try
            {
                var hwnd = new WindowInteropHelper(window).Handle;
                if (hwnd == IntPtr.Zero) return;
                var info = new FLASHWINFO
                {
                    cbSize = (uint)Marshal.SizeOf(typeof(FLASHWINFO)),
                    hwnd = hwnd,
                    dwFlags = flags,
                    uCount = uint.MaxValue,
                    dwTimeout = 0
                };
                FlashWindowEx(ref info);
            }
            catch (Exception)
            {
                // Decoration only.
            }
        }
    }
}
