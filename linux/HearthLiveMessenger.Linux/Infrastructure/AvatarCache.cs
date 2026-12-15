using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Media.Imaging;
using HearthLiveMessenger.Core;
using SkiaSharp;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Display pictures, decoded once and kept in memory and on disk (centre-cropped
    /// squares, at most 192 px), exactly as the Windows build does.
    /// </summary>
    internal static class AvatarCache
    {
        private const int MaxPixels = 192;

        private static readonly object Gate = new object();
        private static readonly Dictionary<string, Bitmap> Memory = new Dictionary<string, Bitmap>(StringComparer.Ordinal);
        private static readonly Dictionary<string, Task<Bitmap>> Pending = new Dictionary<string, Task<Bitmap>>(StringComparer.Ordinal);
        private static readonly SemaphoreSlim Downloads = new SemaphoreSlim(3);

        public static string DirectoryPath { get { return Path.Combine(DataPaths.Root, "avatars"); } }

        public static Task<Bitmap> GetAsync(HearthApiClient api, string path)
        {
            if (api == null || string.IsNullOrWhiteSpace(path)) return Task.FromResult<Bitmap>(null);
            if (!path.StartsWith("/", StringComparison.Ordinal)) path = "/" + path;

            lock (Gate)
            {
                Bitmap cached;
                if (Memory.TryGetValue(path, out cached)) return Task.FromResult(cached);
                Task<Bitmap> pending;
                if (Pending.TryGetValue(path, out pending)) return pending;
                pending = LoadAsync(api, path);
                Pending[path] = pending;
                return pending;
            }
        }

        public static void Prefetch(HearthApiClient api, IEnumerable<string> paths)
        {
            if (api == null || paths == null) return;
            foreach (var path in paths.Where(p => !string.IsNullOrWhiteSpace(p)).Distinct(StringComparer.Ordinal))
            {
                _ = GetAsync(api, path);
            }
        }

        private static async Task<Bitmap> LoadAsync(HearthApiClient api, string path)
        {
            try
            {
                var file = Path.Combine(DirectoryPath, FileName(path));
                if (File.Exists(file))
                {
                    try { return Remember(path, new Bitmap(file)); }
                    catch (Exception) { }
                }

                byte[] bytes;
                await Downloads.WaitAsync().ConfigureAwait(false);
                try { bytes = await api.GetBytesAsync(path).ConfigureAwait(false); }
                finally { Downloads.Release(); }
                if (bytes == null || bytes.Length == 0) return null;

                var png = DecodeSquare(bytes, MaxPixels);
                if (png == null) return null;
                try
                {
                    Directory.CreateDirectory(DirectoryPath);
                    File.WriteAllBytes(file + ".tmp", png);
                    File.Move(file + ".tmp", file, true);
                }
                catch (Exception) { }

                using (var stream = new MemoryStream(png)) return Remember(path, new Bitmap(stream));
            }
            catch (Exception ex)
            {
                Log.Write("avatar cache " + path + ": " + ex.Message);
                return null;
            }
            finally
            {
                lock (Gate) { Pending.Remove(path); }
            }
        }

        private static Bitmap Remember(string path, Bitmap bitmap)
        {
            lock (Gate) { Memory[path] = bitmap; }
            return bitmap;
        }

        /// <summary>Centre-crops to a square and caps the side; returns PNG bytes.</summary>
        private static byte[] DecodeSquare(byte[] bytes, int maxPixels)
        {
            using (var decoded = SKBitmap.Decode(bytes))
            {
                if (decoded == null) return null;
                var side = Math.Min(decoded.Width, decoded.Height);
                if (side <= 0) return null;

                var target = Math.Min(side, maxPixels);
                using (var square = new SKBitmap(target, target, SKColorType.Bgra8888, SKAlphaType.Premul))
                using (var canvas = new SKCanvas(square))
                using (var image = SKImage.FromBitmap(decoded))
                {
                    var src = SKRect.Create((decoded.Width - side) / 2f, (decoded.Height - side) / 2f, side, side);
                    using (var paint = new SKPaint { FilterQuality = SKFilterQuality.High, IsAntialias = true })
                    {
                        canvas.DrawImage(image, src, SKRect.Create(0, 0, target, target), paint);
                    }
                    canvas.Flush();
                    using (var outImage = SKImage.FromBitmap(square))
                    using (var data = outImage.Encode(SKEncodedImageFormat.Png, 100))
                    {
                        return data.ToArray();
                    }
                }
            }
        }

        private static string FileName(string path)
        {
            using (var sha = SHA1.Create())
            {
                var hash = sha.ComputeHash(Encoding.UTF8.GetBytes(path));
                var builder = new StringBuilder(hash.Length * 2);
                foreach (var b in hash) builder.Append(b.ToString("x2"));
                return builder.ToString() + ".png";
            }
        }
    }
}
