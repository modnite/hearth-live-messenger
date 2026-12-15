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
        }

        private readonly string _path;
        private State _state;

        private LocalSettings(string path, State state)
        {
            _path = path;
            _state = state;
        }

        public static LocalSettings Load()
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
