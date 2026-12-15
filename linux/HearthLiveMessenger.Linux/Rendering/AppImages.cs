using System;
using System.Collections.Generic;
using Avalonia.Media.Imaging;
using Avalonia.Platform;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>Loads (and caches) the embedded art by its Windows-relative path, e.g. "Assets/tray.png".</summary>
    internal static class AppImages
    {
        private static readonly Dictionary<string, Bitmap> Cache = new Dictionary<string, Bitmap>(StringComparer.Ordinal);

        public static Uri UriFor(string relativePath)
        {
            return new Uri("avares://hearth-live-messenger/" + relativePath.TrimStart('/'));
        }

        public static Bitmap Load(string relativePath)
        {
            Bitmap image;
            if (Cache.TryGetValue(relativePath, out image)) return image;
            try
            {
                using (var stream = AssetLoader.Open(UriFor(relativePath)))
                {
                    image = new Bitmap(stream);
                }
            }
            catch (Exception)
            {
                image = null;
            }
            Cache[relativePath] = image;
            return image;
        }

        public static System.IO.Stream Open(string relativePath)
        {
            return AssetLoader.Open(UriFor(relativePath));
        }
    }
}
