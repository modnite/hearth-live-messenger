using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Mobile;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The client's "says:" toast on a phone. With the app open it is the same baked
    /// plate, slid down from the top of the screen; with the app in the background
    /// it is an Android notification. A tap opens the conversation either way.
    /// </summary>
    internal sealed class ToastWindow
    {
        private bool _closed;

        public event Action Opened;

        public void ShowToast(string sender, string message)
        {
            var shell = PhoneShell.Current;
            Action tap = () =>
            {
                if (_closed) return;
                Opened?.Invoke();
            };

            if (shell != null && shell.AppInFront)
            {
                shell.ShowToast(BuildPlate(sender, message), TimeSpan.FromSeconds(5), tap);
                return;
            }

            // "Alice says:" is the toast's wording; a notification's title is just the name.
            var title = sender ?? string.Empty;
            if (title.EndsWith(" says:", StringComparison.Ordinal)) title = title.Substring(0, title.Length - 6);
            Platform.NotifyMessage(title, message ?? string.Empty, title, tap);
        }

        public void Close()
        {
            _closed = true;
        }

        private static Avalonia.Media.IImage _plate;

        /// <summary>
        /// The plate as the desktop draws it, minus the black it was captured on:
        /// the black that touches the edges becomes transparent, so the rounded
        /// corners sit on whatever the phone shows.
        /// </summary>
        private static Avalonia.Media.IImage Plate()
        {
            if (_plate != null) return _plate;
            // The vector plate is drawn with transparent corners already.
            if (AppImages.HasSvg("Assets/toast-plate-blank.png")) return _plate = AppImages.Load("Assets/toast-plate-blank.png");
            var source = ArtScaling.Load("Assets/toast-plate-blank.png");
            if (source == null) return _plate = AppImages.LoadBitmap("Assets/toast-plate-blank.png");
            var bitmap = source.Copy(SkiaSharp.SKColorType.Bgra8888);
            int w = bitmap.Width, h = bitmap.Height;
            var seen = new bool[w * h];
            var stack = new System.Collections.Generic.Stack<int>();
            for (var x = 0; x < w; x++) { stack.Push(x); stack.Push((h - 1) * w + x); }
            for (var y = 0; y < h; y++) { stack.Push(y * w); stack.Push(y * w + w - 1); }
            while (stack.Count > 0)
            {
                var i = stack.Pop();
                if (seen[i]) continue;
                seen[i] = true;
                int px = i % w, py = i / w;
                var c = bitmap.GetPixel(px, py);
                if (c.Red > 24 || c.Green > 24 || c.Blue > 24) continue;
                bitmap.SetPixel(px, py, SkiaSharp.SKColors.Transparent);
                if (px > 0) stack.Push(i - 1);
                if (px < w - 1) stack.Push(i + 1);
                if (py > 0) stack.Push(i - w);
                if (py < h - 1) stack.Push(i + w);
            }
            _plate = ArtScaling.ToAvalonia(bitmap);
            return _plate;
        }

        private static Control BuildPlate(string sender, string message)
        {
            var root = new Grid { Width = 219, Height = 134, Background = Brushes.Transparent };
            root.Children.Add(new Image
            {
                // The plate with its baked caption painted out; the name is drawn live.
                Source = Plate(),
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
            root.Children.Add(new TextBlock
            {
                Text = sender,
                Margin = new Thickness(14, 56, 14, 0),
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                TextAlignment = TextAlignment.Center,
                TextTrimming = TextTrimming.CharacterEllipsis,
                VerticalAlignment = VerticalAlignment.Top,
            });
            root.Children.Add(new TextBlock
            {
                Text = message,
                Margin = new Thickness(14, 72, 14, 0),
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                TextAlignment = TextAlignment.Center,
                TextWrapping = TextWrapping.Wrap,
                TextTrimming = TextTrimming.CharacterEllipsis,
                MaxHeight = 38,
                VerticalAlignment = VerticalAlignment.Top,
            });
            return root;
        }
    }
}
