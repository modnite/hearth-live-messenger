using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Display pictures, decoded once and kept both in memory and on disk. The
    /// server serves full-resolution phone photos (1-2 MB); downloading them on
    /// every conversation open made the tiles fill in late. The cache key is the
    /// avatar path, which changes whenever the picture changes server-side.
    /// </summary>
    internal static class AvatarCache
    {
        private const int MaxPixels = 192;

        private static readonly object Gate = new object();
        private static readonly Dictionary<string, BitmapSource> Memory =
            new Dictionary<string, BitmapSource>(StringComparer.Ordinal);
        private static readonly Dictionary<string, Task<BitmapSource>> Pending =
            new Dictionary<string, Task<BitmapSource>>(StringComparer.Ordinal);
        private static readonly SemaphoreSlim Downloads = new SemaphoreSlim(3);

        public static string DirectoryPath
        {
            get { return Path.Combine(DataPaths.Root, "avatars"); }
        }

        public static Task<BitmapSource> GetAsync(HearthApiClient api, string path)
        {
            if (api == null || string.IsNullOrWhiteSpace(path))
                return Task.FromResult<BitmapSource>(null);

            lock (Gate)
            {
                BitmapSource cached;
                if (Memory.TryGetValue(path, out cached)) return Task.FromResult(cached);

                Task<BitmapSource> pending;
                if (Pending.TryGetValue(path, out pending)) return pending;

                pending = LoadAsync(api, path);
                Pending[path] = pending;
                return pending;
            }
        }

        /// <summary>Warms the cache for a set of paths; failures are ignored.</summary>
        public static void Prefetch(HearthApiClient api, IEnumerable<string> paths)
        {
            if (api == null || paths == null) return;
            foreach (var path in paths.Where(p => !string.IsNullOrWhiteSpace(p)).Distinct(StringComparer.Ordinal))
            {
                var ignored = GetAsync(api, path);
            }
        }

        private static async Task<BitmapSource> LoadAsync(HearthApiClient api, string path)
        {
            try
            {
                var file = Path.Combine(DirectoryPath, FileName(path));
                var disk = LoadFile(file);
                if (disk != null) return Remember(path, disk);

                byte[] bytes;
                await Downloads.WaitAsync().ConfigureAwait(false);
                try
                {
                    bytes = await api.GetBytesAsync(path).ConfigureAwait(false);
                }
                finally
                {
                    Downloads.Release();
                }
                if (bytes == null || bytes.Length == 0) return null;

                var bitmap = DecodeSquare(bytes, MaxPixels);
                if (bitmap == null) return null;

                SaveFile(bitmap, file);
                return Remember(path, bitmap);
            }
            catch (Exception ex)
            {
                try
                {
                    File.AppendAllText(Path.Combine(Path.GetTempPath(), "hlm-errors.log"),
                        DateTime.Now.ToString("s") + " avatar cache " + path + ": " + ex.Message + Environment.NewLine);
                }
                catch (Exception) { }
                return null;
            }
            finally
            {
                lock (Gate) { Pending.Remove(path); }
            }
        }

        private static BitmapSource Remember(string path, BitmapSource bitmap)
        {
            lock (Gate) { Memory[path] = bitmap; }
            return bitmap;
        }

        /// <summary>Centre-crops to a square and caps the side at 192 px.</summary>
        private static BitmapSource DecodeSquare(byte[] bytes, int maxPixels)
        {
            var image = new BitmapImage();
            image.BeginInit();
            image.CacheOption = BitmapCacheOption.OnLoad;
            image.StreamSource = new MemoryStream(bytes);
            image.EndInit();
            image.Freeze();

            var side = Math.Min(image.PixelWidth, image.PixelHeight);
            if (side <= 0) return null;

            var crop = new CroppedBitmap(image,
                new Int32Rect((image.PixelWidth - side) / 2, (image.PixelHeight - side) / 2, side, side));

            BitmapSource result = crop;
            if (side > maxPixels)
            {
                var scale = maxPixels / (double)side;
                result = new TransformedBitmap(crop, new ScaleTransform(scale, scale));
            }
            result.Freeze();
            return result;
        }

        private static BitmapSource LoadFile(string path)
        {
            try
            {
                if (!File.Exists(path)) return null;
                var image = new BitmapImage();
                image.BeginInit();
                image.CacheOption = BitmapCacheOption.OnLoad;
                image.UriSource = new Uri(path, UriKind.Absolute);
                image.EndInit();
                image.Freeze();
                return image;
            }
            catch (Exception)
            {
                return null;
            }
        }

        private static void SaveFile(BitmapSource bitmap, string path)
        {
            try
            {
                System.IO.Directory.CreateDirectory(DirectoryPath);
                var encoder = new PngBitmapEncoder();
                encoder.Frames.Add(BitmapFrame.Create(bitmap));
                var temp = path + ".tmp";
                using (var stream = File.Create(temp))
                {
                    encoder.Save(stream);
                }
                if (File.Exists(path)) File.Delete(path);
                File.Move(temp, path);
            }
            catch (Exception)
            {
                // A read-only profile still gets the in-memory copy.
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
