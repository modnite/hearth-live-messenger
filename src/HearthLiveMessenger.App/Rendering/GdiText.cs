using System;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Drawing = System.Drawing;
using Drawing2D = System.Drawing.Drawing2D;
using DrawingText = System.Drawing.Text;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Draws a short static string with the same rasteriser the real client uses:
    /// GDI+ <c>DrawString</c> with ClearType and grid-fit hinting. WPF's own text
    /// stack uses fractional advances and a different hinting phase, which shows up
    /// as 2-8 px width drift and different anti-aliasing on every label, so all
    /// static chrome text goes through here.
    ///
    /// The element's layout bounds are exactly the ink box of the rendered text, so
    /// placing it at the reference ink coordinate reproduces the reference position
    /// without per-string baseline fudging.
    /// </summary>
    public sealed class GdiText : FrameworkElement
    {
        private const int Pad = 8;

        /// <summary>ClearType gamma/contrast the installed client renders with.</summary>
        private const int TextContrastGGX = 2;

        public static readonly DependencyProperty TextProperty = DependencyProperty.Register(
            nameof(Text), typeof(string), typeof(GdiText),
            new FrameworkPropertyMetadata(string.Empty, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        public static readonly DependencyProperty FontFamilyNameProperty = DependencyProperty.Register(
            nameof(FontFamilyName), typeof(string), typeof(GdiText),
            new FrameworkPropertyMetadata("Segoe UI", FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        /// <summary>Em size in device-independent pixels (96 dpi), as in WPF.</summary>
        public static readonly DependencyProperty FontSizeProperty = DependencyProperty.Register(
            nameof(FontSize), typeof(double), typeof(GdiText),
            new FrameworkPropertyMetadata(12.0, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        public static readonly DependencyProperty IsBoldProperty = DependencyProperty.Register(
            nameof(IsBold), typeof(bool), typeof(GdiText),
            new FrameworkPropertyMetadata(false, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        public static readonly DependencyProperty IsItalicProperty = DependencyProperty.Register(
            nameof(IsItalic), typeof(bool), typeof(GdiText),
            new FrameworkPropertyMetadata(false, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        public static readonly DependencyProperty ForegroundProperty = DependencyProperty.Register(
            nameof(Foreground), typeof(Color), typeof(GdiText),
            new FrameworkPropertyMetadata(Colors.Black, FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        /// <summary>
        /// Opaque plate colour the text is rasterised on. ClearType needs an opaque
        /// background; keep it equal to whatever sits under the text.
        /// </summary>
        public static readonly DependencyProperty BackgroundProperty = DependencyProperty.Register(
            nameof(Background), typeof(Color), typeof(GdiText),
            new FrameworkPropertyMetadata(Colors.White, FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        /// <summary>
        /// Optional art the text is composited onto (e.g. the contact-list sky). The
        /// rasteriser needs the real backdrop for ClearType, and the element then
        /// covers exactly the pixels it was built from, so there is no visible box.
        /// </summary>
        public static readonly DependencyProperty BackdropProperty = DependencyProperty.Register(
            nameof(Backdrop), typeof(string), typeof(GdiText),
            new FrameworkPropertyMetadata(null, FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        /// <summary>
        /// Art supplied at runtime (for plates that are scaled with the window).
        /// Takes precedence over <see cref="Backdrop"/>.
        /// </summary>
        public static readonly DependencyProperty BackdropSourceProperty = DependencyProperty.Register(
            nameof(BackdropSource), typeof(BitmapSource), typeof(GdiText),
            new FrameworkPropertyMetadata(null, OnBackdropChanged));

        /// <summary>Where the backdrop's top-left sits relative to this element's ink origin.</summary>
        public static readonly DependencyProperty BackdropOriginXProperty = DependencyProperty.Register(
            nameof(BackdropOriginX), typeof(double), typeof(GdiText),
            new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        public static readonly DependencyProperty BackdropOriginYProperty = DependencyProperty.Register(
            nameof(BackdropOriginY), typeof(double), typeof(GdiText),
            new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender, OnVisualChanged));

        private BitmapSource _bitmap;

        // Device pixels per DIP the bitmap was built for. At 100 % this is 1 and the
        // element is exactly the measured client pixels; above that the text is
        // rasterised at the real device size instead of being stretched up.
        private double _scale = 1.0;

        public GdiText()
        {
            RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.NearestNeighbor);
            RenderOptions.SetEdgeMode(this, EdgeMode.Aliased);
        }

        public string Text
        {
            get { return (string)GetValue(TextProperty); }
            set { SetValue(TextProperty, value); }
        }

        public string FontFamilyName
        {
            get { return (string)GetValue(FontFamilyNameProperty); }
            set { SetValue(FontFamilyNameProperty, value); }
        }

        public double FontSize
        {
            get { return (double)GetValue(FontSizeProperty); }
            set { SetValue(FontSizeProperty, value); }
        }

        public bool IsBold
        {
            get { return (bool)GetValue(IsBoldProperty); }
            set { SetValue(IsBoldProperty, value); }
        }

        public bool IsItalic
        {
            get { return (bool)GetValue(IsItalicProperty); }
            set { SetValue(IsItalicProperty, value); }
        }

        public Color Foreground
        {
            get { return (Color)GetValue(ForegroundProperty); }
            set { SetValue(ForegroundProperty, value); }
        }

        public Color Background
        {
            get { return (Color)GetValue(BackgroundProperty); }
            set { SetValue(BackgroundProperty, value); }
        }

        public string Backdrop
        {
            get { return (string)GetValue(BackdropProperty); }
            set { SetValue(BackdropProperty, value); }
        }

        public BitmapSource BackdropSource
        {
            get { return (BitmapSource)GetValue(BackdropSourceProperty); }
            set { SetValue(BackdropSourceProperty, value); }
        }

        public double BackdropOriginX
        {
            get { return (double)GetValue(BackdropOriginXProperty); }
            set { SetValue(BackdropOriginXProperty, value); }
        }

        public double BackdropOriginY
        {
            get { return (double)GetValue(BackdropOriginYProperty); }
            set { SetValue(BackdropOriginYProperty, value); }
        }

        private static void OnVisualChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            var text = (GdiText)d;
            text._bitmap = null;
            text.InvalidateMeasure();
            text.InvalidateVisual();
        }

        private static void OnBackdropChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            var text = (GdiText)d;
            text._bitmap = null;
            text.InvalidateMeasure();
            text.InvalidateVisual();
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            Build();
            return _bitmap == null
                ? new Size(0, 0)
                : new Size(_bitmap.PixelWidth / _scale, _bitmap.PixelHeight / _scale);
        }

        protected override void OnRender(DrawingContext dc)
        {
            Build();
            if (_bitmap != null)
            {
                dc.DrawImage(_bitmap, new Rect(0, 0, _bitmap.PixelWidth / _scale, _bitmap.PixelHeight / _scale));
            }
        }

        protected override void OnDpiChanged(DpiScale oldDpi, DpiScale newDpi)
        {
            base.OnDpiChanged(oldDpi, newDpi);
            _bitmap = null;
            InvalidateMeasure();
            InvalidateVisual();
        }

        /// <summary>Device pixels per DIP for this element (1 at 100 %, 1.25 at 125 %...).</summary>
        internal static double DeviceScale(Visual visual)
        {
            try
            {
                var dpi = VisualTreeHelper.GetDpi(visual);
                return dpi.DpiScaleX > 0 ? dpi.DpiScaleX : 1.0;
            }
            catch (Exception)
            {
                return 1.0;
            }
        }

        private void Build()
        {
            if (_bitmap != null || string.IsNullOrEmpty(Text))
            {
                return;
            }

            var scale = DeviceScale(this);
            _scale = scale;
            var pad = (int)Math.Ceiling(Pad * scale);

            using (var font = new Drawing.Font(
                FontFamilyName,
                (float)(FontSize * scale * 72.0 / 96.0),
                (IsBold ? Drawing.FontStyle.Bold : Drawing.FontStyle.Regular) |
                (IsItalic ? Drawing.FontStyle.Italic : Drawing.FontStyle.Regular),
                Drawing.GraphicsUnit.Point))
            using (var format = (Drawing.StringFormat)Drawing.StringFormat.GenericTypographic.Clone())
            using (var big = new Drawing.Bitmap(1, 1))
            using (var probe = Drawing.Graphics.FromImage(big))
            {
                format.FormatFlags |= Drawing.StringFormatFlags.MeasureTrailingSpaces;

                probe.TextRenderingHint = DrawingText.TextRenderingHint.ClearTypeGridFit;
                probe.TextContrast = TextContrastGGX;
                Drawing.SizeF measured = probe.MeasureString(Text, font, new Drawing.PointF(0, 0), format);

                int width = (int)Math.Ceiling(measured.Width) + pad * 2;
                int height = (int)Math.Ceiling(measured.Height) + pad * 2;
                if (width <= pad * 2 || height <= pad * 2)
                {
                    return;
                }

                using (var canvas = new Drawing.Bitmap(width, height, Drawing.Imaging.PixelFormat.Format32bppRgb))
                {
                    int left, top, right, bottom;

                    // Pass 1: on the flat background colour, to find the ink box.
                    using (var g = Drawing.Graphics.FromImage(canvas))
                    {
                        Draw(g, font, format, null, pad, scale);
                    }

                    if (!TryGetInkBounds(canvas, out left, out top, out right, out bottom))
                    {
                        return;
                    }

                    // Pass 2: on the real art, cropped to the same box, so the
                    // element reproduces exactly the pixels it covers.
                    var backdrop = BackdropSource != null
                        ? ToGdiBitmap(BackdropSource)
                        : (Backdrop == null ? null : LoadBackdrop(Backdrop));
                    if (backdrop != null && scale != 1.0)
                    {
                        // The art is drawn stretched to the same device scale on
                        // screen, so the text is composited onto a matching copy.
                        var scaled = ScaleArt(backdrop, scale);
                        backdrop.Dispose();
                        backdrop = scaled;
                    }
                    if (backdrop != null)
                    {
                        using (backdrop)
                        using (var g = Drawing.Graphics.FromImage(canvas))
                        {
                            Draw(g, font, format, backdrop, pad, scale);
                        }
                    }

                    int inkWidth = right - left + 1;
                    int inkHeight = bottom - top + 1;

                    using (var ink = canvas.Clone(
                        new Drawing.Rectangle(left, top, inkWidth, inkHeight),
                        Drawing.Imaging.PixelFormat.Format32bppRgb))
                    {
                        var data = ink.LockBits(
                            new Drawing.Rectangle(0, 0, inkWidth, inkHeight),
                            Drawing.Imaging.ImageLockMode.ReadOnly,
                            Drawing.Imaging.PixelFormat.Format32bppRgb);

                        try
                        {
                            int stride = data.Stride;
                            var pixels = new byte[stride * inkHeight];
                            System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);
                            _bitmap = BitmapSource.Create(
                                inkWidth, inkHeight, 96 * scale, 96 * scale,
                                PixelFormats.Bgr32, null, pixels, stride);
                            _bitmap.Freeze();
                        }
                        finally
                        {
                            ink.UnlockBits(data);
                        }
                    }
                }
            }
        }

        private void Draw(Drawing.Graphics g, Drawing.Font font, Drawing.StringFormat format,
            Drawing.Bitmap backdrop, int pad, double scale)
        {
            if (backdrop == null)
            {
                g.Clear(ToDrawing(Background));
            }
            else
            {
                // Align the art with the screen: the element's ink origin is at
                // (Pad, Pad) on the canvas, and the art's origin is offset from it.
                g.DrawImageUnscaled(backdrop,
                    pad - (int)Math.Round(BackdropOriginX * scale),
                    pad - (int)Math.Round(BackdropOriginY * scale));
            }

            g.TextRenderingHint = DrawingText.TextRenderingHint.ClearTypeGridFit;
            // Matches the client's ClearType gamma (measured 2; GDI+ defaults to 4).
            g.TextContrast = TextContrastGGX;
            g.SmoothingMode = Drawing2D.SmoothingMode.None;

            using (var brush = new Drawing.SolidBrush(ToDrawing(Foreground)))
            {
                g.DrawString(Text, font, brush, pad, pad, format);
            }
        }

        /// <summary>Art resampled to device pixels, the way WPF smooths it on screen.</summary>
        private static Drawing.Bitmap ScaleArt(Drawing.Bitmap source, double scale)
        {
            var width = Math.Max(1, (int)Math.Round(source.Width * scale));
            var height = Math.Max(1, (int)Math.Round(source.Height * scale));
            var target = new Drawing.Bitmap(width, height, Drawing.Imaging.PixelFormat.Format32bppArgb);
            using (var g = Drawing.Graphics.FromImage(target))
            {
                g.InterpolationMode = Drawing2D.InterpolationMode.HighQualityBicubic;
                g.PixelOffsetMode = Drawing2D.PixelOffsetMode.HighQuality;
                using (var attributes = new Drawing.Imaging.ImageAttributes())
                {
                    attributes.SetWrapMode(Drawing2D.WrapMode.TileFlipXY);
                    g.DrawImage(source, new Drawing.Rectangle(0, 0, width, height),
                        0, 0, source.Width, source.Height, Drawing.GraphicsUnit.Pixel, attributes);
                }
            }
            return target;
        }

        /// <summary>Runtime art: PNG round-trip keeps the exact pixels the caller drew.</summary>
        private static Drawing.Bitmap ToGdiBitmap(BitmapSource source)
        {
            try
            {
                var encoder = new PngBitmapEncoder();
                encoder.Frames.Add(BitmapFrame.Create(source));
                using (var stream = new System.IO.MemoryStream())
                {
                    encoder.Save(stream);
                    stream.Position = 0;
                    using (var loaded = new Drawing.Bitmap(stream))
                    {
                        return new Drawing.Bitmap(loaded);
                    }
                }
            }
            catch (Exception)
            {
                return null;
            }
        }

        private static Drawing.Bitmap LoadBackdrop(string path)
        {
            try
            {
                var resource = Application.GetResourceStream(new Uri(path, UriKind.Relative));
                if (resource == null) return null;
                using (var stream = resource.Stream)
                using (var loaded = new Drawing.Bitmap(stream))
                {
                    return new Drawing.Bitmap(loaded);
                }
            }
            catch (Exception)
            {
                return null;
            }
        }

        private bool TryGetInkBounds(Drawing.Bitmap canvas, out int left, out int top, out int right, out int bottom)
        {
            var background = ToDrawing(Background);
            int tolerance = 6;

            left = int.MaxValue;
            top = int.MaxValue;
            right = -1;
            bottom = -1;

            var data = canvas.LockBits(
                new Drawing.Rectangle(0, 0, canvas.Width, canvas.Height),
                Drawing.Imaging.ImageLockMode.ReadOnly,
                Drawing.Imaging.PixelFormat.Format32bppRgb);

            try
            {
                int stride = data.Stride;
                var pixels = new byte[stride * canvas.Height];
                System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);

                for (int y = 0; y < canvas.Height; y++)
                {
                    int row = y * stride;
                    for (int x = 0; x < canvas.Width; x++)
                    {
                        int i = row + x * 4;
                        int db = Math.Abs(pixels[i] - background.B);
                        int dg = Math.Abs(pixels[i + 1] - background.G);
                        int dr = Math.Abs(pixels[i + 2] - background.R);
                        if (dr > tolerance || dg > tolerance || db > tolerance)
                        {
                            if (x < left) { left = x; }
                            if (x > right) { right = x; }
                            if (y < top) { top = y; }
                            if (y > bottom) { bottom = y; }
                        }
                    }
                }
            }
            finally
            {
                canvas.UnlockBits(data);
            }

            return right >= 0;
        }

        private static Drawing.Color ToDrawing(Color color)
        {
            return Drawing.Color.FromArgb(color.A, color.R, color.G, color.B);
        }
    }
}
