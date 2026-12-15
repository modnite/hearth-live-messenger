using System;
using System.IO;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>Per-user state in the app's private storage (nothing else can read it).</summary>
    internal static class DataPaths
    {
        public static string Root { get { return Platform.DataRoot; } }

        public static string SignInFile { get { return Path.Combine(Root, "signin.json"); } }

        public static string ErrorLog { get { return Path.Combine(Root, "errors.log"); } }
    }

    internal static class Log
    {
        private static readonly object Gate = new object();

        public static void Write(string text)
        {
            try
            {
                lock (Gate)
                {
                    Directory.CreateDirectory(DataPaths.Root);
                    var path = DataPaths.ErrorLog;
                    // Keep the log small on a phone: start over past 512 KB.
                    var info = new FileInfo(path);
                    if (info.Exists && info.Length > 512 * 1024) info.Delete();
                    File.AppendAllText(path, DateTime.Now.ToString("s") + " " + text + Environment.NewLine);
                }
            }
            catch (Exception)
            {
            }
#if ANDROID
            try { global::Android.Util.Log.Info("HearthLiveMessenger", text); } catch (Exception) { }
#endif
        }
    }
}
