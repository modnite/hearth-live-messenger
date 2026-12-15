using System;
using System.IO;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Per-user local state. Tests and capture runs point HLM_DATA_DIR at a scratch
    /// folder so they never disturb the real profile.
    /// </summary>
    internal static class DataPaths
    {
        public static string Root
        {
            get
            {
                var overridden = Environment.GetEnvironmentVariable("HLM_DATA_DIR");
                return string.IsNullOrWhiteSpace(overridden)
                    ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HearthLiveMessenger")
                    : overridden;
            }
        }

        public static string SignInFile { get { return Path.Combine(Root, "signin.json"); } }

        public static string PlacementFile { get { return Path.Combine(Root, "placement.txt"); } }
    }
}
