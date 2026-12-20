using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.Hearth
{
    /// <summary>Attached properties the Hearth templates read: corner radius, watermark, empty-password flag.</summary>
    public static class HA
    {
        public static readonly DependencyProperty RadiusProperty = DependencyProperty.RegisterAttached(
            "Radius", typeof(CornerRadius), typeof(HA), new FrameworkPropertyMetadata(new CornerRadius(15)));
        public static CornerRadius GetRadius(DependencyObject o) { return (CornerRadius)o.GetValue(RadiusProperty); }
        public static void SetRadius(DependencyObject o, CornerRadius v) { o.SetValue(RadiusProperty, v); }

        public static readonly DependencyProperty WatermarkProperty = DependencyProperty.RegisterAttached(
            "Watermark", typeof(string), typeof(HA), new FrameworkPropertyMetadata(null, OnWatermarkChanged));
        public static string GetWatermark(DependencyObject o) { return (string)o.GetValue(WatermarkProperty); }
        public static void SetWatermark(DependencyObject o, string v) { o.SetValue(WatermarkProperty, v); }

        /// <summary>True while a PasswordBox is empty (PasswordBox has no bindable Password).</summary>
        public static readonly DependencyProperty IsEmptyProperty = DependencyProperty.RegisterAttached(
            "IsEmpty", typeof(bool), typeof(HA), new FrameworkPropertyMetadata(true));
        public static bool GetIsEmpty(DependencyObject o) { return (bool)o.GetValue(IsEmptyProperty); }
        public static void SetIsEmpty(DependencyObject o, bool v) { o.SetValue(IsEmptyProperty, v); }

        private static void OnWatermarkChanged(DependencyObject o, DependencyPropertyChangedEventArgs e)
        {
            var pb = o as PasswordBox;
            if (pb == null || e.OldValue != null) return;
            pb.PasswordChanged += (s, a) => SetIsEmpty(pb, pb.SecurePassword.Length == 0);
        }
    }

    public static class HearthParts
    {
        /// <summary>Binds a property to an "H.*" resource so it follows theme changes.</summary>
        public static T Res<T>(this T element, DependencyProperty property, string key) where T : FrameworkElement
        {
            element.SetResourceReference(property, "H." + key);
            return element;
        }

        public static Style S(string key)
        {
            return Application.Current.TryFindResource("H." + key) as Style;
        }

        public static string PresenceKey(string status)
        {
            if (status == PresenceStatus.Online) return "SqOnline";
            if (status == PresenceStatus.Busy) return "SqBusy";
            if (status == PresenceStatus.Away) return "SqAway";
            return "SqOffline";
        }

        public static bool IsOnline(string status)
        {
            return status == PresenceStatus.Online || status == PresenceStatus.Busy || status == PresenceStatus.Away;
        }

        /// <summary>.p: the 10 px presence square.</summary>
        public static Border PresenceSquare(string status)
        {
            var b = new Border { Width = 10, Height = 10, CornerRadius = new CornerRadius(2), VerticalAlignment = VerticalAlignment.Center };
            return b.Res(Border.BackgroundProperty, PresenceKey(status));
        }

        public static void SetPresence(Border square, string status)
        {
            square.Res(Border.BackgroundProperty, PresenceKey(status));
        }

        public static TextBlock Text(string text, double size = 12.5, string colour = "Text", bool bold = false)
        {
            var t = new TextBlock { Text = text ?? string.Empty, FontSize = size, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
            if (bold) t.FontWeight = FontWeights.SemiBold;
            return t.Res(TextBlock.ForegroundProperty, colour);
        }

        /// <summary>A word link ("Accept", "Review") that runs an action.</summary>
        public static Button Word(string text, Action onClick, bool danger = false, bool link = false)
        {
            var b = new Button { Content = text, Style = S(danger ? "WordDanger" : link ? "LinkStyle" : "Word") };
            b.Click += (s, e) => { e.Handled = true; onClick(); };
            return b;
        }

        public static Button Pill(string text, Action onClick, bool primary = false, bool danger = false)
        {
            var b = new Button { Content = text };
            if (primary) b.Style = S("Primary");
            else if (danger) b.Style = S("DangerStyle");
            b.Click += (s, e) => onClick();
            return b;
        }

        public static void SetPrimary(Button b, bool primary)
        {
            b.Style = primary ? S("Primary") : Application.Current.TryFindResource(typeof(Button)) as Style;
        }

        /// <summary>A small vector glyph (Material-style 24-unit path) in a colour resource.</summary>
        public static Path Glyph(string data, double size = 16, string colour = "Section")
        {
            var p = new Path { Data = Geometry.Parse(data), Width = size, Height = size, Stretch = Stretch.Uniform };
            return p.Res(Shape.FillProperty, colour);
        }

        public static Button IconButton(string glyph, string tip, Action onClick, double size = 16)
        {
            var b = new Button { Content = Glyph(glyph, size), Style = S("Icon"), ToolTip = tip };
            b.Click += (s, e) => onClick();
            return b;
        }

        /// <summary>Header separator for list sections: "Available (2)".</summary>
        public static FrameworkElement SectionTitle(string text, string count)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(10, 9, 8, 3) };
            row.Children.Add(Text(text, 15, "Section"));
            if (!string.IsNullOrEmpty(count))
            {
                var c = Text(count, 12, "TextFaint");
                c.VerticalAlignment = VerticalAlignment.Bottom;
                c.Margin = new Thickness(6, 0, 0, 2);
                row.Children.Add(c);
            }
            return row;
        }

        /// <summary>A Hearth context menu (styled by the implicit ContextMenu style).</summary>
        public static MenuItem Item(string header, Action run, bool danger = false)
        {
            var item = new MenuItem { Header = header };
            if (danger) item.Res(Control.ForegroundProperty, "Danger");
            item.Click += (s, e) => run();
            return item;
        }

        /// <summary>Glyph paths (24-unit), drawn once here so every window uses the same art.</summary>
        public static class Glyphs
        {
            public const string AddPerson = "M15,12C17.21,12 19,10.21 19,8C19,5.79 17.21,4 15,4C12.79,4 11,5.79 11,8C11,10.21 12.79,12 15,12M6,10V7H4V10H1V12H4V15H6V12H9V10M15,14C12.33,14 7,15.33 7,18V20H23V18C23,15.33 17.67,14 15,14Z";
            public const string Group = "M16,13C15.71,13 15.38,13 15.03,13.05C16.19,13.89 17,15 17,16.5V19H23V16.5C23,14.17 18.33,13 16,13M8,13C5.67,13 1,14.17 1,16.5V19H15V16.5C15,14.17 10.33,13 8,13M8,11A3,3 0 0,0 11,8A3,3 0 0,0 8,5A3,3 0 0,0 5,8A3,3 0 0,0 8,11M16,11A3,3 0 0,0 19,8A3,3 0 0,0 16,5A3,3 0 0,0 13,8A3,3 0 0,0 16,11Z";
            public const string Menu = "M3,6H21V8H3V6M3,11H21V13H3V11M3,16H21V18H3V16Z";
            public const string Gear = "M12,15.5A3.5,3.5 0 0,1 8.5,12A3.5,3.5 0 0,1 12,8.5A3.5,3.5 0 0,1 15.5,12A3.5,3.5 0 0,1 12,15.5M19.43,12.97C19.47,12.65 19.5,12.33 19.5,12C19.5,11.67 19.47,11.34 19.43,11L21.54,9.37C21.73,9.22 21.78,8.95 21.66,8.73L19.66,5.27C19.54,5.05 19.27,4.96 19.05,5.05L16.56,6.05C16.04,5.66 15.5,5.32 14.87,5.07L14.5,2.42C14.46,2.18 14.25,2 14,2H10C9.75,2 9.54,2.18 9.5,2.42L9.13,5.07C8.5,5.32 7.96,5.66 7.44,6.05L4.95,5.05C4.73,4.96 4.46,5.05 4.34,5.27L2.34,8.73C2.21,8.95 2.27,9.22 2.46,9.37L4.57,11C4.53,11.34 4.5,11.67 4.5,12C4.5,12.33 4.53,12.65 4.57,12.97L2.46,14.63C2.27,14.78 2.21,15.05 2.34,15.27L4.34,18.73C4.46,18.95 4.73,19.03 4.95,18.95L7.44,17.94C7.96,18.34 8.5,18.68 9.13,18.93L9.5,21.58C9.54,21.82 9.75,22 10,22H14C14.25,22 14.46,21.82 14.5,21.58L14.87,18.93C15.5,18.67 16.04,18.34 16.56,17.94L19.05,18.95C19.27,19.03 19.54,18.95 19.66,18.73L21.66,15.27C21.78,15.05 21.73,14.78 21.54,14.63L19.43,12.97Z";
            public const string Lock = "M12,17A2,2 0 0,0 14,15C14,13.89 13.1,13 12,13A2,2 0 0,0 10,15A2,2 0 0,0 12,17M18,8A2,2 0 0,1 20,10V20A2,2 0 0,1 18,22H6A2,2 0 0,1 4,20V10C4,8.89 4.9,8 6,8H7V6A5,5 0 0,1 12,1A5,5 0 0,1 17,6V8H18M12,3A3,3 0 0,0 9,6V8H15V6A3,3 0 0,0 12,3Z";
            public const string Star = "M12,17.27L18.18,21L16.54,13.97L22,9.24L14.81,8.62L12,2L9.19,8.62L2,9.24L7.45,13.97L5.82,21L12,17.27Z";
            public const string Chevron = "M7,10L12,15L17,10H7Z";
            public const string Close = "M19,6.41L17.59,5L12,10.59L6.41,5L5,6.41L10.59,12L5,17.59L6.41,19L12,13.41L17.59,19L19,17.59L13.41,12L19,6.41Z";
            public const string Smile = "M12,2C6.47,2 2,6.5 2,12A10,10 0 0,0 12,22A10,10 0 0,0 22,12A10,10 0 0,0 12,2M12,20A8,8 0 0,1 4,12A8,8 0 0,1 12,4A8,8 0 0,1 20,12A8,8 0 0,1 12,20M15.5,11A1.5,1.5 0 0,0 17,9.5A1.5,1.5 0 0,0 15.5,8A1.5,1.5 0 0,0 14,9.5A1.5,1.5 0 0,0 15.5,11M8.5,11A1.5,1.5 0 0,0 10,9.5A1.5,1.5 0 0,0 8.5,8A1.5,1.5 0 0,0 7,9.5A1.5,1.5 0 0,0 8.5,11M12,17.5C14.33,17.5 16.31,16.04 17.11,14H6.89C7.69,16.04 9.67,17.5 12,17.5Z";
            public const string Mic = "M12,2A3,3 0 0,1 15,5V11A3,3 0 0,1 12,14A3,3 0 0,1 9,11V5A3,3 0 0,1 12,2M19,11C19,14.53 16.39,17.44 13,17.93V21H11V17.93C7.61,17.44 5,14.53 5,11H7A5,5 0 0,0 12,16A5,5 0 0,0 17,11H19Z";
            public const string MicOff = "M19,11C19,12.19 18.66,13.3 18.1,14.28L16.87,13.05C17.14,12.43 17.3,11.74 17.3,11H19M15,11.16L9,5.18V5A3,3 0 0,1 12,2A3,3 0 0,1 15,5V11L15,11.16M4.27,3L21,19.73L19.73,21L15.54,16.81C14.77,17.27 13.91,17.58 13,17.72V21H11V17.72C7.72,17.23 5,14.41 5,11H6.7C6.7,14 9.24,16.1 12,16.1C12.81,16.1 13.6,15.91 14.31,15.58L12.65,13.92L12,14A3,3 0 0,1 9,11V10.28L3,4.27L4.27,3Z";
            public const string Camera = "M17,10.5V7A1,1 0 0,0 16,6H4A1,1 0 0,0 3,7V17A1,1 0 0,0 4,18H16A1,1 0 0,0 17,17V13.5L21,17.5V6.5L17,10.5Z";
            public const string CameraOff = "M3.27,2L2,3.27L4.73,6H4A1,1 0 0,0 3,7V17A1,1 0 0,0 4,18H16C16.2,18 16.39,17.92 16.54,17.82L19.73,21L21,19.73M21,6.5L17,10.5V7A1,1 0 0,0 16,6H9.82L21,17.18V6.5Z";
            public const string Share = "M20,18C21.1,18 22,17.1 22,16V6C22,4.89 21.1,4 20,4H4C2.89,4 2,4.89 2,6V16A2,2 0 0,0 4,18H0V20H24V18H20M4,16V6H20V16H4M12,7L8,11H11V14H13V11H16L12,7Z";
            public const string Grid = "M3,11H11V3H3M5,5H9V9H5M13,21H21V13H13M15,15H19V19H15M3,21H11V13H3M5,15H9V19H5M13,3V11H21V3M19,9H15V5H19Z";
            public const string Focus = "M3,3H21V15H3V3M5,5V13H19V5H5M3,17H8V21H3V17M10,17H14V21H10V17M16,17H21V21H16V17Z";
            public const string Tune = "M3,17V19H9V17H3M3,5V7H13V5H3M13,21V19H21V17H13V15H11V21H13M7,9V11H3V13H7V15H9V9H7M21,13V11H11V13H21M15,9H17V7H21V5H17V3H15V9Z";
            public const string HangUp = "M12,9C10.4,9 8.85,9.25 7.4,9.72V12.82C7.4,13.22 7.17,13.56 6.84,13.72C5.86,14.21 4.97,14.84 4.17,15.57C4,15.75 3.75,15.86 3.5,15.86C3.2,15.86 2.95,15.74 2.77,15.56L0.29,13.08C0.11,12.9 0,12.65 0,12.38C0,12.1 0.11,11.85 0.29,11.67C3.34,8.77 7.46,7 12,7C16.54,7 20.66,8.77 23.71,11.67C23.89,11.85 24,12.1 24,12.38C24,12.65 23.89,12.9 23.71,13.08L21.23,15.56C21.05,15.74 20.8,15.86 20.5,15.86C20.25,15.86 20,15.75 19.82,15.57C19.03,14.84 18.14,14.21 17.16,13.72C16.83,13.56 16.6,13.22 16.6,12.82V9.72C15.15,9.25 13.6,9 12,9Z";
            public const string Phone = "M6.62,10.79C8.06,13.62 10.38,15.94 13.21,17.38L15.41,15.18C15.69,14.9 16.08,14.82 16.43,14.93C17.55,15.3 18.75,15.5 20,15.5A1,1 0 0,1 21,16.5V20A1,1 0 0,1 20,21A17,17 0 0,1 3,4A1,1 0 0,1 4,3H7.5A1,1 0 0,1 8.5,4C8.5,5.25 8.7,6.45 9.07,7.57C9.18,7.92 9.1,8.31 8.82,8.59L6.62,10.79Z";
            public const string Fullscreen = "M5,5H10V7H7V10H5V5M14,5H19V10H17V7H14V5M17,14H19V19H14V17H17V14M10,17V19H5V14H7V17H10Z";
            public const string Speaking = "M4,14H7V20H4V14M10,9H13V20H10V9M16,4H19V20H16V4Z";
        }
    }

    /// <summary>
    /// FramedTile: a square picture inside a 3 px ring, green when online, grey otherwise (the board's
    /// .tile). With tiles turned off in Appearance it is a plain rounded picture with a presence square.
    /// </summary>
    public sealed class FramedTile : Grid
    {
        private readonly Border _ring;
        private readonly Border _clip;
        private readonly Image _image;
        private readonly TextBlock _letter;
        private readonly Border _shine;
        private readonly Border _square;
        private readonly double _size;
        private bool _online;
        private string _status;

        public FramedTile(double size)
        {
            _size = size;
            Width = size + 6;
            Height = size + 6;
            VerticalAlignment = VerticalAlignment.Top;
            _ring = new Border { CornerRadius = new CornerRadius(8), Padding = new Thickness(3) };
            _image = new Image { Stretch = Stretch.UniformToFill, Width = size, Height = size, Visibility = Visibility.Collapsed };
            RenderOptions.SetBitmapScalingMode(_image, BitmapScalingMode.HighQuality);
            _letter = new TextBlock { FontSize = Math.Max(11, size * 0.42), FontWeight = FontWeights.SemiBold, Foreground = Brushes.White, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
            var fill = new Grid();
            fill.Children.Add(_letter);
            fill.Children.Add(_image);
            _clip = new Border { CornerRadius = new CornerRadius(5), Width = size, Height = size, Child = fill, Background = new SolidColorBrush(Color.FromRgb(0x6F, 0xA8, 0xD6)) };
            _clip.SizeChanged += (s, e) => ClipRound();
            _shine = new Border { CornerRadius = new CornerRadius(5), BorderThickness = new Thickness(1), BorderBrush = new SolidColorBrush(Color.FromArgb(0x99, 0xFF, 0xFF, 0xFF)), Width = size, Height = size, IsHitTestVisible = false };
            var inner = new Grid();
            inner.Children.Add(_clip);
            inner.Children.Add(_shine);
            _ring.Child = inner;
            _square = new Border { Width = 10, Height = 10, CornerRadius = new CornerRadius(2), BorderThickness = new Thickness(2), HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom, Visibility = Visibility.Collapsed };
            _square.Res(Border.BorderBrushProperty, "Surface");
            Children.Add(_ring);
            Children.Add(_square);
            HearthResources.Changed += Restyle;
            Unloaded += (s, e) => HearthResources.Changed -= Restyle;
            Loaded += (s, e) => { HearthResources.Changed -= Restyle; HearthResources.Changed += Restyle; Restyle(); };
            Restyle();
        }

        private void ClipRound()
        {
            var r = _clip.CornerRadius.TopLeft;
            _clip.Clip = new RectangleGeometry(new Rect(0, 0, _clip.ActualWidth, _clip.ActualHeight), r, r);
        }

        public void SetPicture(ImageSource picture)
        {
            _image.Source = picture;
            _image.Visibility = picture != null ? Visibility.Visible : Visibility.Collapsed;
        }

        /// <summary>The fallback when there is no picture: the name's first letter on a colour from the name.</summary>
        public void SetName(string name)
        {
            name = (name ?? "?").Trim();
            _letter.Text = name.Length == 0 ? "?" : char.ToUpperInvariant(name[0]).ToString();
            var colours = new uint[] { 0xFF5DA9D6, 0xFF9B7BD4, 0xFFE38E4D, 0xFF4FB286, 0xFFD46A8E, 0xFF6C8BD8, 0xFFC9A23A };
            var h = 0;
            foreach (var c in name) h = h * 31 + c;
            _clip.Background = new SolidColorBrush(HearthResources.C(colours[(h & 0x7FFFFFFF) % colours.Length]));
        }

        public void SetStatus(string status) { _status = status; _online = HearthParts.IsOnline(status); Restyle(); }

        private void Restyle()
        {
            if (HearthResources.Tiles)
            {
                _ring.Padding = new Thickness(3);
                _ring.Res(Border.BackgroundProperty, _online ? "Online" : "Offline");
                _ring.CornerRadius = new CornerRadius(8);
                _ring.Effect = new DropShadowEffect { BlurRadius = 4, ShadowDepth = 1, Direction = 270, Opacity = 0.3 };
                _clip.Width = _clip.Height = _image.Width = _image.Height = _size;
                _clip.CornerRadius = new CornerRadius(5);
                _shine.Visibility = Visibility.Visible;
                _square.Visibility = Visibility.Collapsed;
            }
            else
            {
                _ring.Padding = new Thickness(0);
                _ring.Background = Brushes.Transparent;
                _ring.Effect = null;
                _clip.Width = _clip.Height = _image.Width = _image.Height = _size + 6;
                _clip.CornerRadius = new CornerRadius((_size + 6) * 0.22);
                _shine.Visibility = Visibility.Collapsed;
                _square.Visibility = _status != null ? Visibility.Visible : Visibility.Collapsed;
                if (_status != null) HearthParts.SetPresence(_square, _status);
            }
            ClipRound();
        }
    }
}
