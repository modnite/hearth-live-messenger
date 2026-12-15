using System;
using System.IO;
using Avalonia.Media.Imaging;
using SkiaSharp;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// The client stretches the conversation header sky with the window. Scaling the
    /// one wide plate with a high-quality filter gives the same smooth result as the
    /// Windows build's GDI+ bicubic pass; frame and labels stay 1:1 on top.
    /// </summary>
    internal static class ArtScaling
    {
        public static SKBitmap Load(string relativePath)
        {
            try
            {
                using (var stream = AppImages.Open(relativePath))
                {
                    return SKBitmap.Decode(stream);
                }
            }
            catch (Exception)
            {
                return null;
            }
        }

        public static Bitmap ScaleWidth(SKBitmap source, int width)
        {
            if (source == null || width <= 0) return null;
            var info = new SKImageInfo(width, source.Height, SKColorType.Bgra8888, SKAlphaType.Premul);
            using (var scaled = source.Resize(info, SKFilterQuality.High))
            {
                return ToAvalonia(scaled);
            }
        }

        public static Bitmap ToAvalonia(SKBitmap bitmap)
        {
            if (bitmap == null) return null;
            using (var image = SKImage.FromBitmap(bitmap))
            using (var data = image.Encode(SKEncodedImageFormat.Png, 100))
            using (var stream = new MemoryStream(data.ToArray()))
            {
                return new Bitmap(stream);
            }
        }
    }
}
