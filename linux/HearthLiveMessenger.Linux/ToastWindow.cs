using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The client's notification popup: the baked plate with a live sender line and
    /// message, sliding up in the bottom-right corner and closing on its own.
    /// </summary>
    internal sealed class ToastWindow : Window
    {
        private readonly DispatcherTimer _timer;
        private readonly TextBlock _sender;
        private readonly TextBlock _message;
        private DispatcherTimer _slide;

        public ToastWindow()
        {
            Width = 219;
            Height = 134;
            SystemDecorations = SystemDecorations.None;
            CanResize = false;
            ShowActivated = false;
            ShowInTaskbar = false;
            Topmost = true;
            Background = Brushes.Transparent;
            TransparencyLevelHint = new[] { WindowTransparencyLevel.Transparent };
            WindowStartupLocation = WindowStartupLocation.Manual;
            Title = "Hearth Live Messenger";

            var root = new Grid { Cursor = new Cursor(StandardCursorType.Hand), Background = Brushes.Transparent };
            root.Children.Add(new Image
            {
                // The plate with its baked caption painted out; the name is drawn live.
                Source = AppImages.Load("Assets/toast-plate-blank.png"),
                Width = 219,
                Height = 134,
                Stretch = Stretch.None,
            });
            root.Children.Add(new WlmText
            {
                Text = "Hearth Live Messenger",
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(39, 18, 0, 0),
            });

            _sender = new TextBlock
            {
                Margin = new Thickness(14, 56, 14, 0),
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                TextAlignment = TextAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                VerticalAlignment = VerticalAlignment.Top,
            };
            _message = new TextBlock
            {
                Margin = new Thickness(14, 72, 14, 0),
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                TextAlignment = TextAlignment.Center,
                TextWrapping = TextWrapping.Wrap,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxHeight = 38,
                VerticalAlignment = VerticalAlignment.Top,
            };
            root.Children.Add(_sender);
            root.Children.Add(_message);

            var close = new Rectangle
            {
                Width = 18,
                Height = 18,
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 10, 10, 0),
                Fill = Brushes.Transparent,
            };
            close.PointerReleased += (s, e) =>
            {
                e.Handled = true;
                Close();
            };
            root.Children.Add(close);
            root.PointerReleased += (s, e) =>
            {
                if (e.Handled) return;
                Close();
                Opened?.Invoke();
            };
            Content = root;

            _timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(6) };
            _timer.Tick += (s, e) => Close();
        }

        public new event Action Opened;

        public void ShowToast(string sender, string message)
        {
            _sender.Text = sender;
            _message.Text = message;

            var screen = Screens.Primary ?? (Screens.All.Count > 0 ? Screens.All[0] : null);
            var scale = screen == null ? 1.0 : screen.Scaling;
            var area = screen == null ? new PixelRect(0, 0, 1280, 800) : screen.WorkingArea;
            var w = (int)Math.Round(Width * scale);
            var h = (int)Math.Round(Height * scale);
            var x = area.Right - w - (int)(12 * scale);
            var restY = area.Bottom - h - (int)(8 * scale);
            var startY = area.Bottom - h + (int)(20 * scale);
            Position = new PixelPoint(x, startY);
            Opacity = 0;
            Show();
            _timer.Start();

            // Slide and fade in over ~220 ms, like the client.
            var started = DateTime.UtcNow;
            _slide = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(15) };
            _slide.Tick += (s, e) =>
            {
                var t = Math.Min(1.0, (DateTime.UtcNow - started).TotalMilliseconds / 220.0);
                var eased = 1 - (1 - t) * (1 - t);
                Position = new PixelPoint(x, (int)Math.Round(startY + (restY - startY) * eased));
                Opacity = Math.Min(1.0, t * 1.2);
                if (t >= 1) _slide.Stop();
            };
            _slide.Start();
        }

        protected override void OnClosed(EventArgs e)
        {
            _timer.Stop();
            _slide?.Stop();
            base.OnClosed(e);
        }
    }
}
