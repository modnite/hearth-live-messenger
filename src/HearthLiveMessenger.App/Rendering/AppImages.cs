using System;
using System.Collections.Generic;
using System.Windows.Media.Imaging;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Loads embedded art from code. A relative <see cref="Uri"/> alone resolves
    /// against the process directory, not the assembly, so every code-created
    /// image must go through a pack URI.
    /// </summary>
    internal static class AppImages
    {
        private static readonly Dictionary<string, BitmapImage> Cache =
            new Dictionary<string, BitmapImage>(StringComparer.Ordinal);

        public static BitmapImage Load(string relativePath)
        {
            BitmapImage image;
            if (Cache.TryGetValue(relativePath, out image)) return image;

            try
            {
                var loaded = new BitmapImage();
                loaded.BeginInit();
                loaded.UriSource = new Uri("pack://application:,,,/" + relativePath);
                loaded.CacheOption = BitmapCacheOption.OnLoad;
                loaded.EndInit();
                loaded.Freeze();
                image = loaded;
            }
            catch (Exception)
            {
                image = null;
            }

            Cache[relativePath] = image;
            return image;
        }
    }
}
