using System;
using System.IO;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>The client's event sounds; a nudge also buzzes the phone.</summary>
    internal static class Sounds
    {
        public static bool Enabled = true;

        /// <summary>Takes the Windows file name ("nudge.wma") and plays the matching sound.</summary>
        public static void Play(string fileName)
        {
            var name = Path.GetFileNameWithoutExtension(fileName ?? string.Empty);
            try
            {
                if (string.Equals(name, "nudge", StringComparison.OrdinalIgnoreCase)) Platform.Vibrate();
                if (Enabled) Platform.PlaySound(name);
            }
            catch (Exception)
            {
                // Sound is decoration; never let it break a conversation.
            }
        }
    }
}
