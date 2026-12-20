using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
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
            Width = 280;
            Height = 124;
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
            var card = new Border
            {
                Margin = new Thickness(6),
                CornerRadius = new CornerRadius(10),
                BorderThickness = new Thickness(1),
                Padding = new Thickness(12, 10, 12, 12),
                BoxShadow = BoxShadows.Parse("0 2 8 0 #40000000"),
            };
            card.Res(Border.BackgroundProperty, "SkyBand");
            card.Res(Border.BorderBrushProperty, "Line");
            var stack = new StackPanel { Spacing = 6 };
            var caption = new DockPanel();
            var icon = new Image { Source = AppImages.Load("Assets/hearth/app-icon-256.png"), Width = 16, Height = 16, Margin = new Thickness(0, 0, 7, 0) };
            var close = HearthParts.Glyph(HearthParts.Glyphs.Close, 12, "TextSoft");
            var closeHit = new Border { Child = close, Background = Brushes.Transparent, Padding = new Thickness(4) };
            closeHit.PointerReleased += (s, e) =>
            {
                e.Handled = true;
                Close();
            };
            DockPanel.SetDock(icon, Dock.Left);
            DockPanel.SetDock(closeHit, Dock.Right);
            caption.Children.Add(icon);
            caption.Children.Add(closeHit);
            caption.Children.Add(HearthParts.Text("Hearth Live Messenger", 11.5, "TextSoft"));
            _sender = HearthParts.Text(string.Empty, 13, "Text", bold: true);
            _message = new TextBlock { FontSize = 12.5, TextWrapping = TextWrapping.Wrap, TextTrimming = TextTrimming.CharacterEllipsis, MaxHeight = 36 };
            _message.Res(TextBlock.ForegroundProperty, "Text");
            stack.Children.Add(caption);
            stack.Children.Add(_sender);
            stack.Children.Add(_message);
            card.Child = stack;
            root.Children.Add(card);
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
