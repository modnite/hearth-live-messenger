using System;
using System.Collections.Generic;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Svg.Skia;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Loads (and caches) the embedded art by its Windows-relative path, e.g. "Assets/tray.png".
    /// When a vector redraw exists at Assets/svg/&lt;same path&gt;.svg (viewBox in 1x pixels),
    /// that is used instead, so the art is drawn sharp at any display scale and the
    /// layout, which is in 1x units, does not move.
    /// </summary>
    internal static class AppImages
    {
        private static readonly Dictionary<string, IImage> Cache = new Dictionary<string, IImage>(StringComparer.Ordinal);
        private static readonly Dictionary<string, Bitmap> Bitmaps = new Dictionary<string, Bitmap>(StringComparer.Ordinal);

        /// <summary>Set HLM_RASTER_ART=1 to ignore the SVG set (for comparing).</summary>
        private static readonly bool RasterOnly = Environment.GetEnvironmentVariable("HLM_RASTER_ART") == "1";

        public static Uri UriFor(string relativePath)
        {
            return new Uri("avares://hearth-live-messenger/" + relativePath.TrimStart('/'));
        }

        /// <summary>"Assets/emoticons/emo-01.png" -> "Assets/svg/emoticons/emo-01.svg".</summary>
        public static string SvgPathFor(string relativePath)
        {
            var path = relativePath.TrimStart('/');
            if (!path.StartsWith("Assets/", StringComparison.Ordinal)) return null;
            var rest = path.Substring("Assets/".Length);
            var dot = rest.LastIndexOf('.');
            if (dot > 0) rest = rest.Substring(0, dot);
            return "Assets/svg/" + rest + ".svg";
        }

        /// <summary>The art as something an Image can show: the SVG if there is one, else the PNG.</summary>
        public static IImage Load(string relativePath)
        {
            IImage image;
            if (Cache.TryGetValue(relativePath, out image)) return image;

            image = RasterOnly ? null : LoadSvg(relativePath);
            if (image == null) image = LoadBitmap(relativePath);
            Cache[relativePath] = image;
            return image;
        }

        /// <summary>The PNG itself, for code that needs pixels (brushes, cropping).</summary>
        public static Bitmap LoadBitmap(string relativePath)
        {
            Bitmap image;
            if (Bitmaps.TryGetValue(relativePath, out image)) return image;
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
            Bitmaps[relativePath] = image;
            return image;
        }

        public static bool HasSvg(string relativePath)
        {
            var svg = SvgPathFor(relativePath);
            return !RasterOnly && svg != null && AssetLoader.Exists(UriFor(svg));
        }

        private static IImage LoadSvg(string relativePath)
        {
            if (!HasSvg(relativePath)) return null;
            try
            {
                var source = SvgSource.Load(UriFor(SvgPathFor(relativePath)).ToString(), null);
                return source == null ? null : new SvgImage { Source = source };
            }
            catch (Exception ex)
            {
                Infrastructure.Log.Write("svg " + relativePath + ": " + ex.Message);
                return null;
            }
        }

        public static System.IO.Stream Open(string relativePath)
        {
            return AssetLoader.Open(UriFor(relativePath));
        }
    }

    /// <summary>
    /// XAML: Source="{r:Art contact-header.png}" loads Assets/contact-header.png through
    /// <see cref="AppImages.Load"/>, so XAML art gets the SVG redraws too.
    /// </summary>
    public sealed class ArtExtension : MarkupExtension
    {
        public ArtExtension() { }
        public ArtExtension(string path) { Path = path; }

        public string Path { get; set; }

        public override object ProvideValue(IServiceProvider serviceProvider)
        {
            return AppImages.Load("Assets/" + (Path ?? string.Empty).TrimStart('/'));
        }
    }
}
