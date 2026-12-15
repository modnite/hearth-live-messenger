using System;
using System.Collections.Generic;
using System.IO;
using System.Windows.Media;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Event sounds, taken from the installed client's own set (git-ignored).
    /// WPF's MediaPlayer handles WMA and must be used from the UI thread; players
    /// are held until playback ends so they are not collected mid-sound.
    /// </summary>
    internal static class Sounds
    {
        private static readonly List<MediaPlayer> Active = new List<MediaPlayer>();

        /// <summary>Set from the Options sheet; persisted in settings.json.</summary>
        public static bool Enabled = true;

        /// <summary>Set while the user is Busy: the client stays quiet then.</summary>
        public static bool Muted;

        public static void Play(string fileName)
        {
            if (!Enabled || Muted) return;
            try
            {
                var path = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Assets", fileName);
                if (!File.Exists(path)) return;

                var player = new MediaPlayer { Volume = 0.7 };
                player.Open(new Uri(path));
                player.MediaEnded += (s, e) => Release(player);
                player.MediaFailed += (s, e) => Release(player);
                Active.Add(player);
                player.Play();
            }
            catch (Exception)
            {
                // Sound is decoration; never let it break a conversation.
            }
        }

        private static void Release(MediaPlayer player)
        {
            try
            {
                player.Close();
            }
            catch (Exception)
            {
            }
            Active.Remove(player);
        }
    }
}
