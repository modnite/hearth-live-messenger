using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Notification-area presence. The client keeps running when its window is
    /// closed, so the icon is the only way back in.
    ///
    /// The icon art is the client's own app icon (extracted read-only from the
    /// installed build); the right-click menu is a plain menu until the skinned
    /// tray menu is captured and rebuilt.
    /// </summary>
    internal sealed class TrayIcon : IDisposable
    {
        private readonly NotifyIcon _icon;
        private readonly ContextMenuStrip _menu;
        private readonly Icon _handleIcon;
        private readonly IntPtr _handle;
        private bool _balloonShown;

        public TrayIcon(Bitmap icon16, string tooltip)
        {
            _handle = icon16.GetHicon();
            _handleIcon = Icon.FromHandle(_handle);
            _menu = BuildMenu();

            _icon = new NotifyIcon
            {
                Icon = _handleIcon,
                Text = tooltip,
                Visible = true,
                ContextMenuStrip = _menu
            };
            _icon.DoubleClick += (s, e) => RestoreRequested?.Invoke();
        }

        public event Action RestoreRequested;
        public event Action ExitRequested;
        public event Action OptionsRequested;

        private ContextMenuStrip BuildMenu()
        {
            var menu = new ContextMenuStrip();
            var open = new ToolStripMenuItem("Open Hearth Live Messenger");
            open.Font = new Font(open.Font, System.Drawing.FontStyle.Bold);
            open.Click += (s, e) => RestoreRequested?.Invoke();
            menu.Items.Add(open);
            menu.Items.Add(new ToolStripSeparator());
            var options = new ToolStripMenuItem("Options...");
            options.Click += (s, e) => OptionsRequested?.Invoke();
            menu.Items.Add(options);
            menu.Items.Add(new ToolStripSeparator());
            var exit = new ToolStripMenuItem("Exit");
            exit.Click += (s, e) => ExitRequested?.Invoke();
            menu.Items.Add(exit);
            return menu;
        }

        /// <summary>First close only, like the client's "still running" balloon.</summary>
        public void ShowStillRunningBalloon()
        {
            if (_balloonShown) return;
            _balloonShown = true;
            try
            {
                _icon.ShowBalloonTip(6000, "Hearth Live Messenger",
                    "Hearth Live Messenger is still running. Click this icon to reopen it.",
                    ToolTipIcon.None);
            }
            catch (Exception)
            {
                // Balloons are best effort; never block hiding the window.
            }
        }

        public void Dispose()
        {
            if (_icon != null)
            {
                _icon.Visible = false;
                _icon.Dispose();
            }
            _menu?.Dispose();
            _handleIcon?.Dispose();
            if (_handle != IntPtr.Zero) DestroyIcon(_handle);
        }

        [DllImport("user32.dll")]
        private static extern bool DestroyIcon(IntPtr handle);
    }
}
