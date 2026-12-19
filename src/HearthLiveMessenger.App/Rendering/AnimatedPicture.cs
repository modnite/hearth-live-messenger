using System;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using SkiaSharp;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// A picture that plays when it moves: animated WebP and GIF (stickers, GIFs), and still PNG, JPEG or WebP otherwise.
    /// WPF reads neither WebP (without the Store codec) nor animation, so Skia decodes it. Frames are decoded one at a time into
    /// a single buffer as they come due, so a grid of animated stickers costs one picture's memory each. It plays only while
    /// it is on screen.
    /// </summary>
    internal sealed class AnimatedPicture : Image
    {
        private SKCodec _codec;
        private SKCodecFrameInfo[] _frames;
        private WriteableBitmap _bitmap;
        private DispatcherTimer _timer;
        private int _frame;
        private byte[] _data;
        private bool _loaded;

        public AnimatedPicture()
        {
            Stretch = Stretch.Uniform;
            RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.HighQuality);
            Loaded += (s, e) => { _loaded = true; Start(); };
            Unloaded += (s, e) => { _loaded = false; Stop(); };
        }

        public int PictureWidth { get { return _bitmap == null ? 0 : _bitmap.PixelWidth; } }
        public int PictureHeight { get { return _bitmap == null ? 0 : _bitmap.PixelHeight; } }

        /// <summary>Opens the bytes on a worker thread, then shows the first frame; false when they are not a picture.</summary>
        public async Task<bool> SetBytesAsync(byte[] data)
        {
            Stop();
            _data = data;
            if (data == null || data.Length == 0) return false;
            var codec = await Task.Run(() => OpenCodec(data)).ConfigureAwait(true);
            if (codec == null) return false;
            if (!ReferenceEquals(_data, data)) { codec.Dispose(); return false; }
            try
            {
                var bitmap = new WriteableBitmap(codec.Info.Width, codec.Info.Height, 96, 96, PixelFormats.Pbgra32, null);
                if (!Decode(codec, bitmap, 0, -1)) { codec.Dispose(); return false; }
                if (_codec != null) _codec.Dispose();
                _codec = codec;
                var frames = codec.FrameInfo ?? new SKCodecFrameInfo[0];
                _frames = frames.Length > 1 ? frames : new SKCodecFrameInfo[1];
                _bitmap = bitmap;
                _frame = 0;
                Source = bitmap;
                if (_loaded) Start();
                return true;
            }
            catch (Exception)
            {
                codec.Dispose();
                return false;
            }
        }

        private static SKCodec OpenCodec(byte[] data)
        {
            try
            {
                var codec = SKCodec.Create(SKData.CreateCopy(data));
                if (codec == null) return null;
                var w = codec.Info.Width;
                var h = codec.Info.Height;
                if (w <= 0 || h <= 0 || w > 4096 || h > 4096) { codec.Dispose(); return null; }
                return codec;
            }
            catch (Exception)
            {
                return null;
            }
        }

        private static bool Decode(SKCodec codec, WriteableBitmap bitmap, int frame, int prior)
        {
            var info = new SKImageInfo(bitmap.PixelWidth, bitmap.PixelHeight, SKColorType.Bgra8888, SKAlphaType.Premul);
            bitmap.Lock();
            try
            {
                var result = codec.GetPixels(info, bitmap.BackBuffer, bitmap.BackBufferStride, new SKCodecOptions(frame, prior));
                bitmap.AddDirtyRect(new Int32Rect(0, 0, bitmap.PixelWidth, bitmap.PixelHeight));
                return result == SKCodecResult.Success || result == SKCodecResult.IncompleteInput;
            }
            finally
            {
                bitmap.Unlock();
            }
        }

        private void Start()
        {
            if (_timer != null || _frames == null || _frames.Length < 2) return;
            _timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = Due(_frame) };
            _timer.Tick += (s, e) => Advance();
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
            if (_codec == null || _bitmap == null || _timer == null) return;
            var next = (_frame + 1) % _frames.Length;
            // The buffer still holds the frame before, which is what the codec builds this one on.
            Decode(_codec, _bitmap, next, next == 0 ? -1 : _frame);
            _frame = next;
            _timer.Interval = Due(_frame);
        }
    }
}
