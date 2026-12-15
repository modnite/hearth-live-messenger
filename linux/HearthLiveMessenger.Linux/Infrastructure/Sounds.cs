using System;
using System.Diagnostics;
using System.IO;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// The client's event sounds (converted once from its WMA files to WAV), played
    /// through whatever the desktop's sound server offers: PipeWire, PulseAudio,
    /// then plain ALSA. Playback runs in a child process, so nothing blocks the UI.
    /// </summary>
    internal static class Sounds
    {
        private static readonly string[] Players = { "pw-play", "paplay", "aplay" };
        private static string _player;
        private static bool _probed;

        public static bool Enabled = true;

        /// <summary>Takes the Windows file name ("nudge.wma") and plays the matching WAV.</summary>
        public static void Play(string fileName)
        {
            if (!Enabled) return;
            try
            {
                var path = Path.Combine(AppContext.BaseDirectory, "Assets", "sounds",
                    Path.GetFileNameWithoutExtension(fileName) + ".wav");
                if (!File.Exists(path)) return;

                var player = FindPlayer();
                if (player == null) return;

                var info = new ProcessStartInfo(player)
                {
                    UseShellExecute = false,
                    RedirectStandardError = true,
                    RedirectStandardOutput = true,
                };
                if (player.EndsWith("aplay", StringComparison.Ordinal)) info.ArgumentList.Add("-q");
                info.ArgumentList.Add(path);
                var process = Process.Start(info);
                if (process != null)
                {
                    process.EnableRaisingEvents = true;
                    process.Exited += (s, e) => process.Dispose();
                }
            }
            catch (Exception)
            {
                // Sound is decoration; never let it break a conversation.
            }
        }

        private static string FindPlayer()
        {
            if (_probed) return _player;
            _probed = true;
            var path = Environment.GetEnvironmentVariable("PATH") ?? "/usr/bin:/bin";
            foreach (var name in Players)
            {
                foreach (var dir in path.Split(':'))
                {
                    if (string.IsNullOrEmpty(dir)) continue;
                    var candidate = Path.Combine(dir, name);
                    if (File.Exists(candidate))
                    {
                        _player = candidate;
                        return _player;
                    }
                }
            }
            return null;
        }
    }
}
