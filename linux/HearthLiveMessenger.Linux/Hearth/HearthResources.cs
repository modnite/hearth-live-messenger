using System;
using System.Globalization;
using Avalonia;
using Avalonia.Media;
using HearthLiveMessenger.App.Infrastructure;

namespace HearthLiveMessenger.App.Hearth
{
    /// <summary>
    /// Puts the current Hearth palette into the application's resources: "H.Name" brushes and
    /// "H.Name.Color" colours for every palette entry, plus the design's gradients. Every view reads
    /// them with DynamicResource, so a change in Options repaints every open window at once.
    /// </summary>
    public static class HearthResources
    {
        public static HearthPalette Palette { get; private set; } = HearthPalette.LightTheme;
        public static bool Dark { get; private set; }
        public static bool Says { get; private set; } = true;
        public static bool Tiles { get; private set; } = true;
        public static bool Compact { get; private set; }

        public static event Action Changed;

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

        public static Color C(uint argb) { return Color.FromUInt32(argb); }

        public static void Apply(HearthPalette p)
        {
            Palette = p;
            var app = Application.Current;
            if (app == null) return;
            var r = app.Resources;
            foreach (var kv in p.All())
            {
                r["H." + kv.Key + ".Color"] = C(kv.Value);
                r["H." + kv.Key] = new SolidColorBrush(C(kv.Value));
            }
            r["H.Bar"] = Vertical(p.BarTop, p.BarBottom);
            r["H.SkyBand"] = Vertical(p.Sky2, p.Sky3);
            r["H.Glossy"] = Vertical(p.GlossyTop, p.GlossyBottom);
            r["H.Plain"] = Vertical(p.PlainTop, p.PlainBottom);
            r["H.Out"] = Vertical(p.OutTop, p.OutBottom);
            r["H.Sel"] = Vertical(p.SelTop, p.SelBottom);
            r["H.Composer"] = Vertical(p.ComposerTop, p.ComposerBottom);
            r["H.Nav"] = Vertical(p.NavTop, p.NavBottom);
            var wall = new LinearGradientBrush { StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative) };
            wall.GradientStops.Add(new GradientStop(C(p.Wall), 0));
            wall.GradientStops.Add(new GradientStop(C(p.Surface), 0.4));
            r["H.WallWash"] = wall;
            r["H.Glow"] = new SolidColorBrush(C(p.Accent), 0.14);
            r["H.GlowStrong"] = new SolidColorBrush(C(p.Accent), 0.24);
            r["H.Scrim"] = new SolidColorBrush(Color.FromArgb(0x73, 0x0A, 0x1E, 0x2D));
            r["H.Selection"] = new SolidColorBrush(C(p.Accent), 0.35);
            // The call window is always night sky, whatever the theme.
            r["H.CallBack"] = CallBack();
            r["H.CallTile"] = new SolidColorBrush(Color.FromArgb(0xFF, 0x1E, 0x2E, 0x3B));
            r["H.CallGlass"] = new SolidColorBrush(Color.FromArgb(0xB8, 0x0C, 0x18, 0x22));
            r["H.CallButton.Hover"] = new SolidColorBrush(Color.FromArgb(0xFF, 0x34, 0x47, 0x57));
            var handler = Changed;
            if (handler != null) handler();
        }

        public static IBrush Brush(string name)
        {
            object v;
            if (Application.Current != null && Application.Current.Resources.TryGetResource("H." + name, null, out v)) return v as IBrush;
            return Brushes.Transparent;
        }

        private static LinearGradientBrush Vertical(uint top, uint bottom)
        {
            var b = new LinearGradientBrush { StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative) };
            b.GradientStops.Add(new GradientStop(C(top), 0));
            b.GradientStops.Add(new GradientStop(C(bottom), 1));
            return b;
        }

        private static IBrush CallBack()
        {
            var b = new LinearGradientBrush { StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(1, 1, RelativeUnit.Relative) };
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x12, 0x2C, 0x3D), 0));
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x0B, 0x1A, 0x25), 0.6));
            b.GradientStops.Add(new GradientStop(Color.FromRgb(0x10, 0x2A, 0x33), 1));
            return b;
        }
    }
}
