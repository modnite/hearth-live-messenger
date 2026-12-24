using System;
using System.Globalization;
using System.Windows;
using System.Windows.Media;
using HearthLiveMessenger.App.Infrastructure;

namespace HearthLiveMessenger.App.Hearth
{
    /// <summary>
    /// Puts the current Hearth palette into the application's resources: "H.Name" brushes and
    /// "H.Name.Color" colours for every palette entry, plus the design's gradients. Views read them
    /// with DynamicResource / SetResourceReference, so a change in Options repaints every open
    /// window at once. Same keys and values as the Linux client and Hearth Live Messenger for Android.
    /// </summary>
    public static class HearthResources
    {
        public static HearthPalette Palette { get; private set; } = HearthPalette.LightTheme;
        public static bool Dark { get; private set; }
        public static bool Says { get; private set; } = true;
        public static bool Tiles { get; private set; } = true;
        public static bool Compact { get; private set; }

        public static event Action Changed;

        private static bool _titleHook;

        [System.Runtime.InteropServices.DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);

        /// <summary>Windows 10/11 title bars follow the theme (the call window is always dark).</summary>
        public static void DarkTitle(Window window)
        {
            if (window == null) return;
            try
            {
                var hwnd = new System.Windows.Interop.WindowInteropHelper(window).Handle;
                if (hwnd == IntPtr.Zero) return;
                var on = Dark || window is CallWindow ? 1 : 0;
                if (DwmSetWindowAttribute(hwnd, 20, ref on, sizeof(int)) != 0)
                    DwmSetWindowAttribute(hwnd, 19, ref on, sizeof(int));
            }
            catch (Exception) { }
        }

        public static void ApplyFrom(LocalSettings settings)
        {
            var theme = settings == null ? "light" : settings.Theme;
            Dark = theme == "dark" || theme == "black";
            Says = settings == null || settings.SaysLines;
            Tiles = settings == null || settings.FramedTiles;
            Compact = settings != null && settings.CompactList;
            Apply(HearthPalette.For(Dark, theme == "black", ParseAccent(settings == null ? null : settings.Accent)));
        }

        public static uint? ParseAccent(string hex)
        {
            if (string.IsNullOrWhiteSpace(hex)) return null;
            hex = hex.Trim().TrimStart('#');
            uint v;
            if (hex.Length != 6 || !uint.TryParse(hex, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out v)) return null;
            return 0xFF000000u | v;
        }

        public static Color C(uint argb)
        {
            return Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);
        }

        private static SolidColorBrush Solid(Color c, double opacity = 1)
        {
            var b = new SolidColorBrush(c) { Opacity = opacity };
            b.Freeze();
            return b;
        }

        public static void Apply(HearthPalette p)
        {
            Palette = p;
            var app = Application.Current;
            if (app == null) return;
            if (!_titleHook)
            {
                _titleHook = true;
                EventManager.RegisterClassHandler(typeof(Window), FrameworkElement.LoadedEvent, new RoutedEventHandler((s, e) => DarkTitle(s as Window)));
            }
            foreach (Window w in app.Windows) DarkTitle(w);
            var r = app.Resources;
            foreach (var kv in p.All())
            {
                r["H." + kv.Key + ".Color"] = C(kv.Value);
                r["H." + kv.Key] = Solid(C(kv.Value));
            }
            r["H.Bar"] = Vertical(p.BarTop, p.BarBottom);
            r["H.SkyBand"] = Vertical(p.Sky2, p.Sky3);
            r["H.Glossy"] = Vertical(p.GlossyTop, p.GlossyBottom);
            r["H.Plain"] = Vertical(p.PlainTop, p.PlainBottom);
            r["H.Out"] = Vertical(p.OutTop, p.OutBottom);
            r["H.Sel"] = Vertical(p.SelTop, p.SelBottom);
            r["H.Composer"] = Vertical(p.ComposerTop, p.ComposerBottom);
            r["H.Nav"] = Vertical(p.NavTop, p.NavBottom);
            var wall = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
            wall.GradientStops.Add(new GradientStop(C(p.Wall), 0));
            wall.GradientStops.Add(new GradientStop(C(p.Surface), 0.4));
            wall.Freeze();
            r["H.WallWash"] = wall;
            r["H.Glow"] = Solid(C(p.Accent), 0.14);
            r["H.GlowStrong"] = Solid(C(p.Accent), 0.24);
            r["H.Scrim"] = Solid(Color.FromArgb(0x73, 0x0A, 0x1E, 0x2D));
            r["H.Selection"] = Solid(C(p.Accent), 0.35);
            r["H.BarHover"] = Solid(Color.FromArgb(0x2E, 0xFF, 0xFF, 0xFF));
            r["H.BarPress"] = Solid(Color.FromArgb(0x47, 0xFF, 0xFF, 0xFF));
            // The call window is always night sky, whatever the theme.
            r["H.CallBack"] = CallBack();
            r["H.CallTile"] = Solid(Color.FromArgb(0xFF, 0x1E, 0x2E, 0x3B));
            r["H.CallGlass"] = Solid(Color.FromArgb(0xB8, 0x0C, 0x18, 0x22));
            r["H.CallButton.Hover"] = Solid(Color.FromArgb(0xFF, 0x34, 0x47, 0x57));
            r["H.CallRed"] = Solid(Color.FromRgb(0xD9, 0x47, 0x3B));
            r["H.CallGreen"] = Solid(Color.FromRgb(0x2E, 0x9E, 0x4F));
            var handler = Changed;
            if (handler != null) handler();
        }

        public static Brush Brush(string name)
        {
            var app = Application.Current;
            var v = app == null ? null : app.TryFindResource("H." + name) as Brush;
            return v ?? Brushes.Transparent;
        }

        private static LinearGradientBrush Vertical(uint top, uint bottom)
        {
            var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
            b.GradientStops.Add(new GradientStop(C(top), 0));
            b.GradientStops.Add(new GradientStop(C(bottom), 1));
            b.Freeze();
            return b;
        }

        private static Brush CallBack()
        {
            var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x12, 0x2C, 0x3D), 0));
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x0B, 0x1A, 0x25), 0.6));
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x10, 0x2A, 0x33), 1));
            b.Freeze();
            return b;
        }
    }
}
