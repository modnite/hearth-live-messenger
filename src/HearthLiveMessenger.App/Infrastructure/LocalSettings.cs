using System;
using System.IO;
using Newtonsoft.Json;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Small per-user preferences (not server state). Stored beside the sign-in
    /// data, never in the repository.
    /// </summary>
    public sealed class LocalSettings
    {
        private sealed class State
        {
            [JsonProperty("sounds")] public bool Sounds { get; set; } = true;
            [JsonProperty("closeToTray")] public bool CloseToTray { get; set; } = true;
            [JsonProperty("awayWhenIdle")] public bool AwayWhenIdle { get; set; } = true;
            [JsonProperty("awayAfterMinutes")] public int AwayAfterMinutes { get; set; } = 5;
            [JsonProperty("toasts")] public bool Toasts { get; set; } = true;
            [JsonProperty("sendTyping")] public bool SendTyping { get; set; } = true;
            [JsonProperty("shakeOnNudge")] public bool ShakeOnNudge { get; set; } = true;
            [JsonProperty("appearOffline")] public bool AppearOffline { get; set; }
            [JsonProperty("askBeforeOpen")] public bool AskBeforeOpen { get; set; } = true;
            [JsonProperty("downloadFolder")] public string DownloadFolder { get; set; }
            [JsonProperty("compactList")] public bool CompactList { get; set; }
            [JsonProperty("hideConnection")] public bool HideConnection { get; set; }
            [JsonProperty("textScale")] public int TextScale { get; set; } = 100;
            [JsonProperty("fullSizePhotos")] public bool FullSizePhotos { get; set; } = true;
            [JsonProperty("crashReports")] public bool CrashReports { get; set; }
            [JsonProperty("cameraOffInCalls")] public bool CameraOffInCalls { get; set; }
            [JsonProperty("skin")] public string Skin { get; set; } = "Hearth";
            [JsonProperty("skinPacks")] public System.Collections.Generic.List<string> SkinPacks { get; set; } = new System.Collections.Generic.List<string>();
            [JsonProperty("bubbles")] public bool Bubbles { get; set; } = true;
            [JsonProperty("saysLines")] public bool SaysLines { get; set; } = true;
            [JsonProperty("framedTiles")] public bool FramedTiles { get; set; } = true;
            [JsonProperty("accent")] public string Accent { get; set; }
            [JsonProperty("wallpaper")] public string Wallpaper { get; set; } = "sky";
            [JsonProperty("favorites")] public System.Collections.Generic.List<string> Favorites { get; set; } = new System.Collections.Generic.List<string>();
        }

        private readonly string _path;
        private State _state;

        private LocalSettings(string path, State state)
        {
            _path = path;
            _state = state;
        }

        private static LocalSettings _current;

        /// <summary>The one shared copy, so a change in Options is seen by every window at once.</summary>
        public static LocalSettings Current { get { return Load(); } }

        public static LocalSettings Load()
        {
            if (_current != null) return _current;
            return _current = Read();
        }

        private static LocalSettings Read()
        {
            var path = Path.Combine(DataPaths.Root, "settings.json");
            try
            {
                if (File.Exists(path))
                {
                    var text = File.ReadAllText(path);
                    if (!string.IsNullOrWhiteSpace(text))
                    {
                        return new LocalSettings(path, JsonConvert.DeserializeObject<State>(text) ?? new State());
                    }
                }
            }
            catch (Exception)
            {
            }
            return new LocalSettings(path, new State());
        }

        public bool SoundsEnabled
        {
            get { return _state.Sounds; }
            set { _state.Sounds = value; Save(); }
        }

        public bool CloseToTray
        {
            get { return _state.CloseToTray; }
            set { _state.CloseToTray = value; Save(); }
        }

        /// <summary>Show me as Away after this long without keyboard or mouse input.</summary>
        public bool AwayWhenIdle
        {
            get { return _state.AwayWhenIdle; }
            set { _state.AwayWhenIdle = value; Save(); }
        }

        public int AwayAfterMinutes
        {
            get { return _state.AwayAfterMinutes < 1 ? 5 : _state.AwayAfterMinutes; }
            set { _state.AwayAfterMinutes = Math.Max(1, Math.Min(240, value)); Save(); }
        }

        public bool Toasts { get { return _state.Toasts; } set { _state.Toasts = value; Save(); } }
        public bool SendTyping { get { return _state.SendTyping; } set { _state.SendTyping = value; Save(); } }
        public bool ShakeOnNudge { get { return _state.ShakeOnNudge; } set { _state.ShakeOnNudge = value; Save(); } }
        /// <summary>Sign in as Appear offline (this PC only: the server keeps the status you last set).</summary>
        public bool AppearOffline { get { return _state.AppearOffline; } set { _state.AppearOffline = value; Save(); } }
        public bool AskBeforeOpen { get { return _state.AskBeforeOpen; } set { _state.AskBeforeOpen = value; Save(); } }
        public string DownloadFolder { get { return _state.DownloadFolder; } set { _state.DownloadFolder = value; Save(); } }
        public bool HideConnection { get { return _state.HideConnection; } set { _state.HideConnection = value; Save(); } }
        public bool CompactList { get { return _state.CompactList; } set { _state.CompactList = value; Save(); } }
        public int TextScale { get { return Math.Max(80, Math.Min(150, _state.TextScale)); } set { _state.TextScale = value; Save(); } }
        public bool FullSizePhotos { get { return _state.FullSizePhotos; } set { _state.FullSizePhotos = value; Save(); } }
        public bool CrashReports { get { return _state.CrashReports; } set { _state.CrashReports = value; Save(); } }
        public bool CameraOffInCalls { get { return _state.CameraOffInCalls; } set { _state.CameraOffInCalls = value; Save(); } }
        /// <summary>Contacts pinned to the top of the list. Kept on this PC.</summary>
        public System.Collections.Generic.IReadOnlyList<string> Favorites { get { return _state.Favorites ?? new System.Collections.Generic.List<string>(); } }

        public bool IsFavorite(string userId) { return _state.Favorites != null && _state.Favorites.Contains(userId); }

        public void SetFavorite(string userId, bool on)
        {
            if (_state.Favorites == null) _state.Favorites = new System.Collections.Generic.List<string>();
            _state.Favorites.Remove(userId);
            if (on) _state.Favorites.Add(userId);
            Save();
        }

        public System.Collections.Generic.List<string> SkinPacks { get { return _state.SkinPacks ?? (_state.SkinPacks = new System.Collections.Generic.List<string>()); } }
        public void AddSkinPack(string json) { SkinPacks.Add(json); Save(); }
        public bool Bubbles { get { return _state.Bubbles; } set { _state.Bubbles = value; Save(); } }
        public bool SaysLines { get { return _state.SaysLines; } set { _state.SaysLines = value; Save(); } }
        public bool FramedTiles { get { return _state.FramedTiles; } set { _state.FramedTiles = value; Save(); } }
        public string Accent { get { return _state.Accent; } set { _state.Accent = value; Save(); } }
        public string Wallpaper { get { return _state.Wallpaper ?? "sky"; } set { _state.Wallpaper = value; Save(); } }

        public string Skin { get { return _state.Skin ?? "Hearth"; } set { _state.Skin = value; Save(); } }

        /// <summary>Every preference as JSON, for a backup.</summary>
        public Newtonsoft.Json.Linq.JObject Dump() { return Newtonsoft.Json.Linq.JObject.FromObject(_state); }

        /// <summary>Take preferences from a backup. Unknown keys are ignored.</summary>
        public void Restore(Newtonsoft.Json.Linq.JObject values)
        {
            try { _state = values.ToObject<State>() ?? _state; Save(); } catch (Exception) { }
        }

        private void Save()
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(_path));
                File.WriteAllText(_path, JsonConvert.SerializeObject(_state, Formatting.Indented));
            }
            catch (Exception)
            {
            }
        }
    }
}
