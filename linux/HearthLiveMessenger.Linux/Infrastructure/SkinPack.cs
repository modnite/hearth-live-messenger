using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia.Media;
using Newtonsoft.Json;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>The colours of a skin. Built-in packs plus any the person imported from a .json file. Same JSON as the Windows client.</summary>
    public sealed class SkinPack
    {
        [JsonProperty("name")] public string Name { get; set; }
        [JsonProperty("skyTop")] public string SkyTop { get; set; }
        [JsonProperty("skyMid")] public string SkyMid { get; set; }
        [JsonProperty("skyBottom")] public string SkyBottom { get; set; }
        [JsonProperty("window")] public string Window { get; set; }
        [JsonProperty("text")] public string Text { get; set; }
        [JsonProperty("mineFrom")] public string MineFrom { get; set; }
        [JsonProperty("mineTo")] public string MineTo { get; set; }
        [JsonProperty("mineEdge")] public string MineEdge { get; set; }
        [JsonProperty("mineText")] public string MineText { get; set; }
        [JsonProperty("theirsBack")] public string TheirsBack { get; set; }
        [JsonProperty("theirsEdge")] public string TheirsEdge { get; set; }
        [JsonProperty("theirsText")] public string TheirsText { get; set; }

        public static readonly SkinPack Hearth = new SkinPack
        {
            Name = "Hearth", SkyTop = "#349CCD", SkyMid = "#8FD0EE", SkyBottom = "#E8F5FB", Window = "#FFFFFF", Text = "#333333",
            MineFrom = "#A6E0F7", MineTo = "#5DB6DF", MineEdge = "#4DA6D0", MineText = "#06324A",
            TheirsBack = "#FFFFFF", TheirsEdge = "#CFE3EF", TheirsText = "#333333",
        };

        public static readonly SkinPack Ember = new SkinPack
        {
            Name = "Ember", SkyTop = "#F08A6B", SkyMid = "#F8C0A8", SkyBottom = "#FDEEE7", Window = "#FFFAF7", Text = "#3A2A24",
            MineFrom = "#FFD7C6", MineTo = "#F2A184", MineEdge = "#E58E6E", MineText = "#4A1F10",
            TheirsBack = "#FFFFFF", TheirsEdge = "#F1D9CD", TheirsText = "#3A2A24",
        };

        public static readonly SkinPack WorkspaceDark = new SkinPack
        {
            Name = "Workspace Dark", SkyTop = "#2B2E33", SkyMid = "#30343A", SkyBottom = "#282B30", Window = "#1F2125", Text = "#E6E6E6",
            MineFrom = "#3F78A8", MineTo = "#2F5B85", MineEdge = "#4A86B8", MineText = "#FFFFFF",
            TheirsBack = "#33373D", TheirsEdge = "#444950", TheirsText = "#E6E6E6",
        };

        public static IEnumerable<SkinPack> BuiltIn() { return new[] { Hearth, Ember, WorkspaceDark }; }

        public static IEnumerable<SkinPack> All()
        {
            var list = BuiltIn().ToList();
            foreach (var json in LocalSettings.Current.SkinPacks)
            {
                try { var pack = JsonConvert.DeserializeObject<SkinPack>(json); if (pack != null && !string.IsNullOrWhiteSpace(pack.Name)) list.Add(pack); }
                catch (Exception) { }
            }
            return list;
        }

        public static SkinPack Current
        {
            get
            {
                var name = LocalSettings.Current.Skin;
                return All().Reverse().FirstOrDefault(p => string.Equals(p.Name, name, StringComparison.OrdinalIgnoreCase)) ?? Hearth;
            }
        }

        public static Color C(string hex, string fallback)
        {
            Color c;
            if (!string.IsNullOrWhiteSpace(hex) && Color.TryParse(hex.Trim(), out c)) return c;
            return Color.Parse(fallback);
        }

        public Color Sky(int i) { return i == 0 ? C(SkyTop, "#349CCD") : i == 1 ? C(SkyMid, "#8FD0EE") : C(SkyBottom, "#E8F5FB"); }

        private static string Hex(Color c) { return "#" + c.R.ToString("X2") + c.G.ToString("X2") + c.B.ToString("X2"); }

        public SkinPack WithAccent(string accent)
        {
            if (string.IsNullOrWhiteSpace(accent)) return this;
            Color c;
            if (!Color.TryParse(accent.Trim(), out c)) return this;
            Func<Color, double, Color> mix = (a, t) => Color.FromRgb((byte)(a.R + (255 - a.R) * t), (byte)(a.G + (255 - a.G) * t), (byte)(a.B + (255 - a.B) * t));
            var copy = (SkinPack)MemberwiseClone();
            copy.MineFrom = Hex(mix(c, 0.55)); copy.MineTo = Hex(c);
            copy.MineEdge = Hex(Color.FromRgb((byte)(c.R * 0.88), (byte)(c.G * 0.88), (byte)(c.B * 0.88)));
            var luma = (c.R * 299 + c.G * 587 + c.B * 114) / 1000;
            copy.MineText = luma > 150 ? "#102430" : "#FFFFFF";
            copy.SkyTop = Hex(c);
            return copy;
        }
    }
}
