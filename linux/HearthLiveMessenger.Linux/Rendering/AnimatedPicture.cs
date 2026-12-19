using System;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Threading;
using SkiaSharp;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// A picture that plays when it moves: animated WebP and GIF (stickers, GIFs), and still PNG, JPEG or WebP otherwise.
    /// Frames are decoded one at a time into a single buffer as they come due, so a grid of animated stickers costs one
    /// picture's memory each, not every frame's. It plays only while it is on screen.
    /// </summary>
    internal sealed class AnimatedPicture : Image
    {
        private SKCodec _codec;
        private SKCodecFrameInfo[] _frames;
        private WriteableBitmap _bitmap;
        private DispatcherTimer _timer;
        private int _frame;
        private byte[] _data;
        private bool _attached;

        public AnimatedPicture()
        {
            Stretch = Stretch.Uniform;
            RenderOptions.SetBitmapInterpolationMode(this, BitmapInterpolationMode.HighQuality);
        }

        /// <summary>Loads the bytes on a worker thread; false when they are not a picture.</summary>
        public async Task<bool> SetBytesAsync(byte[] data)
        {
            Stop();
            _data = data;
            if (data == null || data.Length == 0) return false;
            var ok = await Task.Run(() => Open(data)).ConfigureAwait(true);
            if (!ok || !ReferenceEquals(_data, data)) return ok;
            Source = _bitmap;
            InvalidateMeasure();
            if (_frames.Length > 1 && _attached) Start();
            return true;
        }

        public PixelSize PictureSize { get { return _bitmap == null ? default(PixelSize) : _bitmap.PixelSize; } }

        private bool Open(byte[] data)
        {
            try
            {
                var codec = SKCodec.Create(SKData.CreateCopy(data));
                if (codec == null) return false;
                var info = new SKImageInfo(codec.Info.Width, codec.Info.Height, SKColorType.Bgra8888, SKAlphaType.Premul);
                if (info.Width <= 0 || info.Height <= 0 || info.Width > 4096 || info.Height > 4096) { codec.Dispose(); return false; }
                var bitmap = new WriteableBitmap(new PixelSize(info.Width, info.Height), new Vector(96, 96), PixelFormat.Bgra8888, AlphaFormat.Premul);
                var frames = codec.FrameInfo ?? new SKCodecFrameInfo[0];
                using (var fb = bitmap.Lock())
                {
                    var result = codec.GetPixels(info, fb.Address, fb.RowBytes, new SKCodecOptions(0));
                    if (result != SKCodecResult.Success && result != SKCodecResult.IncompleteInput) { codec.Dispose(); return false; }
                }
                var old = _codec;
                _codec = codec;
                _frames = frames.Length > 1 ? frames : new SKCodecFrameInfo[1];
                _bitmap = bitmap;
                _frame = 0;
                if (old != null) old.Dispose();
                return true;
            }
            catch (Exception)
            {
                return false;
            }
        }

        private void Start()
        {
            if (_timer != null || _frames == null || _frames.Length < 2) return;
            _timer = new DispatcherTimer(DispatcherPriority.Background);
            _timer.Tick += (s, e) => Advance();
            _timer.Interval = Due(_frame);
            _timer.Start();
        }

        private void Stop()
        {
            if (_timer == null) return;
            _timer.Stop();
            _timer = null;
        }

        private TimeSpan Due(int frame)
        {
            var ms = _frames[frame].Duration;
            return TimeSpan.FromMilliseconds(ms < 20 ? 100 : ms);
        }

        private void Advance()
        {
            if (_codec == null || _bitmap == null) return;
            var next = (_frame + 1) % _frames.Length;
            var info = new SKImageInfo(_bitmap.PixelSize.Width, _bitmap.PixelSize.Height, SKColorType.Bgra8888, SKAlphaType.Premul);
            using (var fb = _bitmap.Lock())
            {
                // The buffer still holds the frame before, which is what the codec builds this one on.
                var prior = next == 0 ? -1 : _frame;
                _codec.GetPixels(info, fb.Address, fb.RowBytes, new SKCodecOptions(next, prior));
            }
            _frame = next;
            _timer.Interval = Due(_frame);
            InvalidateVisual();
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            _attached = true;
            if (_frames != null && _frames.Length > 1) Start();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            _attached = false;
            Stop();
        }
    }
}
