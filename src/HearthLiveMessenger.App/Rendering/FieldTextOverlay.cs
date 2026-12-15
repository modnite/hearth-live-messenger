using System;
using System.Drawing;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Drawing = System.Drawing;
using Drawing2D = System.Drawing.Drawing2D;
using DrawingText = System.Drawing.Text;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Draws a field's live text with the same rasteriser the client uses.
    ///
    /// Evidence (docs/PARITY-MEASUREMENTS.md §11): the client's typed text in a
    /// DirectUI field is byte-identical to GDI+ <c>DrawString</c>, ClearType,
    /// contrast 2. WPF's text stack is not: it advances glyphs differently and
    /// phases the sub-pixels differently, which was visible on every typed
    /// character. The WPF <see cref="TextBox"/> therefore stays in place as the
    /// input engine (keyboard, selection, clipboard, undo) with transparent ink
    /// and caret, and this element paints what is actually seen.
    ///
    /// Sizes come from the reference: text origin (4, 1) inside the field
    /// interior, caret 1x15 at y 3, 11 px Segoe UI, black.
    /// </summary>
    public sealed class FieldTextOverlay : FrameworkElement
    {
        private const string Family = "Segoe UI";
        private const int TextContrastGGX = 2;
        private const int SelectionY = 2;
        private const int SelectionHeight = 17;

        /// <summary>Client password mask. Not measured yet; captured later with the sign-in states.</summary>
        private const string MaskGlyph = "\u25CF";

        private static readonly Drawing.Color Ink = Drawing.Color.FromArgb(0, 0, 0);
        private static readonly Drawing.Color Plate = Drawing.Color.White;
        private static readonly Drawing.Color Selection = Drawing.Color.FromArgb(0xB8, 0xD9, 0xF0);



        private TextBox _source;
        private bool _mask;
        private BitmapSource _bitmap;
        private double _scale = 1.0;
        private bool _attached;
        private bool _caretOn = true;
        private System.Windows.Threading.DispatcherTimer _blink;

        /// <summary>Em size in device-independent pixels (the client's fields use 11, its search box 12).</summary>
        public double FontSizePx { get; set; } = 11.0;

        /// <summary>Text origin inside the overlay: the caret sits here.</summary>
        public int TextOriginX { get; set; } = 4;

        /// <summary>Cap tops land 3 px below the caret top in the sign-in fields.</summary>
        public int TextOriginY { get; set; } = 2;

        public int CaretTop { get; set; } = 3;
        public int CaretHeight { get; set; } = 15;
        public bool Mask { get { return _mask; } }

        public FieldTextOverlay()
        {
            IsHitTestVisible = false;
            RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.NearestNeighbor);
            RenderOptions.SetEdgeMode(this, EdgeMode.Aliased);
        }

        /// <summary>Binds the overlay to its input host. Call once, after the host exists.</summary>
        public void Attach(TextBox source, bool mask)
        {
            if (source == null) throw new ArgumentNullException("source");
            if (_attached) throw new InvalidOperationException("already attached");

            _source = source;
            _mask = mask;
            _attached = true;

            source.TextChanged += (s, e) => Invalidate();
            source.SelectionChanged += (s, e) => Invalidate();
            source.GotKeyboardFocus += (s, e) => { StartBlink(); Invalidate(); };
            source.LostKeyboardFocus += (s, e) => { StopBlink(); Invalidate(); };
            source.IsVisibleChanged += (s, e) => Invalidate();
            IsVisibleChanged += (s, e) => Invalidate();
        }

        /// <summary>
        /// The client blinks the caret; the empty field keeps it solid so the
        /// reference capture (focused, empty) stays reproducible.
        /// </summary>
        private void StartBlink()
        {
            if (_blink != null) return;
            _blink = new System.Windows.Threading.DispatcherTimer
            {
                Interval = TimeSpan.FromMilliseconds(530),
            };
            _blink.Tick += (s, e) =>
            {
                if ((_source.Text ?? string.Empty).Length == 0)
                {
                    _caretOn = true;
                }
                else
                {
                    _caretOn = !_caretOn;
                }
                Invalidate();
            };
            _blink.Start();
        }

        private void StopBlink()
        {
            if (_blink == null) return;
            _blink.Stop();
            _blink = null;
            _caretOn = true;
        }

        private void Invalidate()
        {
            _bitmap = null;
            InvalidateVisual();
        }

        protected override void OnRender(DrawingContext dc)
        {
            if (_source == null) return;
            if (_bitmap == null) _bitmap = Build();
            if (_bitmap != null)
            {
                dc.DrawImage(_bitmap, new Rect(0, 0, _bitmap.PixelWidth / _scale, _bitmap.PixelHeight / _scale));
            }
        }

        protected override void OnDpiChanged(DpiScale oldDpi, DpiScale newDpi)
        {
            base.OnDpiChanged(oldDpi, newDpi);
            Invalidate();
        }

        private BitmapSource Build()
        {
            // Everything below is laid out in DIPs; above 100 % the bitmap is made at
            // device resolution and GDI+ scales the drawing, so the glyphs are hinted
            // for the real pixel size instead of being stretched afterwards.
            var scale = GdiText.DeviceScale(this);
            _scale = scale;
            int dipWidth = (int)Math.Round(ActualWidth);
            int dipHeight = (int)Math.Round(ActualHeight);
            if (dipWidth <= 6 || dipHeight <= 6) return null;
            int width = dipWidth;
            int height = dipHeight;

            var text = _source.Text ?? string.Empty;
            var shown = _mask ? new string('\u25CF', text.Length) : text;
            var caretIndex = _source.CaretIndex;
            if (caretIndex > shown.Length) caretIndex = shown.Length;

            bool focused = _source.IsKeyboardFocused;
            bool hasSelection = focused && _source.SelectionLength > 0;

            // An empty, unfocused field shows only the baked placeholder underneath.
            if (shown.Length == 0 && !focused) return null;

            // A focused empty field must show the caret without hiding the baked
            // placeholder, so that state paints on a transparent plate.
            bool transparentPlate = shown.Length == 0 && !hasSelection;
            var pixelFormat = transparentPlate
                ? System.Drawing.Imaging.PixelFormat.Format32bppArgb
                : System.Drawing.Imaging.PixelFormat.Format32bppRgb;

            using (var bitmap = new Bitmap(
                       (int)Math.Round(dipWidth * scale), (int)Math.Round(dipHeight * scale), pixelFormat))
            using (var g = Graphics.FromImage(bitmap))
            using (var font = new Drawing.Font(Family, (float)(FontSizePx * 72.0 / 96.0),
                       Drawing.FontStyle.Regular, Drawing.GraphicsUnit.Point))
            using (var format = (Drawing.StringFormat)Drawing.StringFormat.GenericTypographic.Clone())
            using (var brush = new Drawing.SolidBrush(Ink))
            {
                format.FormatFlags |= Drawing.StringFormatFlags.MeasureTrailingSpaces;

                if (transparentPlate) g.Clear(Drawing.Color.Transparent);
                else g.Clear(Plate);
                if (scale != 1.0) g.ScaleTransform((float)scale, (float)scale);

                g.TextRenderingHint = DrawingText.TextRenderingHint.ClearTypeGridFit;
                g.TextContrast = TextContrastGGX;
                g.SmoothingMode = Drawing2D.SmoothingMode.None;
                g.SetClip(new Rectangle(0, 0, width, height));

                int caretX = TextOriginX + Measure(shown.Substring(0, caretIndex), font, scale);
                int scroll = Math.Max(0, caretX - (width - TextOriginX - 2));

                if (hasSelection)
                {
                    int start = Math.Min(_source.SelectionStart, _source.SelectionStart + _source.SelectionLength);
                    int end = Math.Max(_source.SelectionStart, _source.SelectionStart + _source.SelectionLength);
                    int x1 = TextOriginX + Measure(shown.Substring(0, start), font, scale) - scroll;
                    int x2 = TextOriginX + Measure(shown.Substring(0, end), font, scale) - scroll;
                    using (var fill = new Drawing.SolidBrush(Selection))
                    {
                        g.FillRectangle(fill, x1, SelectionY, Math.Max(1, x2 - x1), SelectionHeight);
                    }
                }

                if (shown.Length > 0)
                {
                    g.DrawString(shown, font, brush, TextOriginX - scroll, TextOriginY, format);
                }

                if (focused && (_caretOn || shown.Length == 0))
                {
                    int x = caretX - scroll;
                    if (x < TextOriginX) x = TextOriginX;
                    if (x > width - 2) x = width - 2;
                    g.FillRectangle(brush, x, CaretTop, 1, CaretHeight);
                }

                return ToBitmapSource(bitmap, transparentPlate, scale);
            }
        }

        /// <summary>Width of a prefix in whole pixels, as GDI+ would advance it.</summary>
        private int Measure(string prefix, Drawing.Font font, double scale)
        {
            if (string.IsNullOrEmpty(prefix)) return 0;

            using (var probe = new Bitmap(1, 1))
            using (var g = Graphics.FromImage(probe))
            using (var format = (Drawing.StringFormat)Drawing.StringFormat.GenericTypographic.Clone())
            {
                format.FormatFlags |= Drawing.StringFormatFlags.MeasureTrailingSpaces;
                g.TextRenderingHint = DrawingText.TextRenderingHint.ClearTypeGridFit;
                g.TextContrast = TextContrastGGX;
                // Same transform as the drawing, so advances match the hinted glyphs.
                if (scale != 1.0) g.ScaleTransform((float)scale, (float)scale);

                var ranges = new[] { new Drawing.CharacterRange(0, prefix.Length) };
                format.SetMeasurableCharacterRanges(ranges);
                var regions = g.MeasureCharacterRanges(prefix, font,
                    new RectangleF(0, -TextOriginY, 10000, 40), format);
                var bounds = regions[0].GetBounds(g);
                return (int)Math.Round(bounds.Right);
            }
        }

        private static BitmapSource ToBitmapSource(Bitmap bitmap, bool alpha, double scale)
        {
            var data = bitmap.LockBits(
                new Rectangle(0, 0, bitmap.Width, bitmap.Height),
                System.Drawing.Imaging.ImageLockMode.ReadOnly,
                bitmap.PixelFormat);

            try
            {
                int stride = data.Stride;
                var pixels = new byte[stride * bitmap.Height];
                System.Runtime.InteropServices.Marshal.Copy(data.Scan0, pixels, 0, pixels.Length);

                var source = BitmapSource.Create(
                    bitmap.Width, bitmap.Height, 96 * scale, 96 * scale,
                    alpha ? PixelFormats.Bgra32 : PixelFormats.Bgr32, null, pixels, stride);
                source.Freeze();
                return source;
            }
            finally
            {
                bitmap.UnlockBits(data);
            }
        }

        // Keeps the GDI+ objects alive for the lifetime of the overlay (one per field).
        // No public dispose: overlays live as long as the window.
    }
}
