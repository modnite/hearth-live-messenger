using System;
using System.Windows;
using System.Windows.Media.Imaging;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Loads art plates and scales them horizontally. The client stretches the
    /// conversation header sky with the window; scaling one wide plate gives the
    /// same smooth result, while the picture frame and labels stay 1:1 on top.
    /// </summary>
    public static class ArtScaling
    {
        /// <summary>GDI+ copy of a pack resource, for scaling and for text backdrops.</summary>
        public static System.Drawing.Bitmap Load(string packPath)
        {
            try
            {
                var resource = Application.GetResourceStream(new Uri(packPath, UriKind.Relative));
                if (resource == null) return null;
                using (var stream = resource.Stream)
                using (var loaded = new System.Drawing.Bitmap(stream))
                {
                    return new System.Drawing.Bitmap(loaded);
                }
            }
            catch (Exception)
            {
                return null;
            }
        }

        /// <summary>Scales to the requested width with a high-quality horizontal filter.</summary>
        public static BitmapSource ScaleWidth(System.Drawing.Bitmap source, int width)
        {
            if (source == null || width <= 0) return null;

            using (var target = new System.Drawing.Bitmap(
                width, source.Height, System.Drawing.Imaging.PixelFormat.Format32bppRgb))
            {
                using (var g = System.Drawing.Graphics.FromImage(target))
                {
                    g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
                    g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.HighQuality;
                    g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.HighQuality;
                    g.DrawImage(source,
                        new System.Drawing.Rectangle(0, 0, width, source.Height),
                        0, 0, source.Width, source.Height,
                        System.Drawing.GraphicsUnit.Pixel);
                }

                var data = target.LockBits(
                    new System.Drawing.Rectangle(0, 0, target.Width, target.Height),
                    System.Drawing.Imaging.ImageLockMode.ReadOnly,
                    System.Drawing.Imaging.PixelFormat.Format32bppRgb);
                try
                {
                    var stride = data.Stride;
                    var pixels = new byte[stride * target.Height];
                    System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);

                    var bitmap = BitmapSource.Create(
                        target.Width, target.Height, 96, 96,
                        System.Windows.Media.PixelFormats.Bgr32, null, pixels, stride);
                    bitmap.Freeze();
                    return bitmap;
                }
                finally
                {
                    target.UnlockBits(data);
                }
            }
        }
    }
}
