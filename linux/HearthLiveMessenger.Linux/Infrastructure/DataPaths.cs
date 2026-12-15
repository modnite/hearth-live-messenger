using System;
using System.IO;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Per-user state under $XDG_DATA_HOME/HearthLiveMessenger (normally
    /// ~/.local/share). HLM_DATA_DIR overrides it, as on Windows.
    /// </summary>
    internal static class DataPaths
    {
        public static string Root
        {
            get
            {
                var overridden = Environment.GetEnvironmentVariable("HLM_DATA_DIR");
                if (!string.IsNullOrWhiteSpace(overridden)) return overridden;
                var xdg = Environment.GetEnvironmentVariable("XDG_DATA_HOME");
                if (string.IsNullOrWhiteSpace(xdg))
                    xdg = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".local", "share");
                return Path.Combine(xdg, "HearthLiveMessenger");
            }
        }

        public static string SignInFile { get { return Path.Combine(Root, "signin.json"); } }

        public static string PlacementFile { get { return Path.Combine(Root, "placement.txt"); } }

        public static string ErrorLog { get { return Path.Combine(Root, "errors.log"); } }
    }

    internal static class Log
    {
        public static void Write(string text)
        {
            try
            {
                Directory.CreateDirectory(DataPaths.Root);
                File.AppendAllText(DataPaths.ErrorLog, DateTime.Now.ToString("s") + " " + text + Environment.NewLine);
            }
            catch (Exception)
            {
            }
        }
    }
}
