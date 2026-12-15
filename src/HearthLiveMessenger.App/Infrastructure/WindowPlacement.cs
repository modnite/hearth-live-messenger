using System;
using System.Globalization;
using System.IO;
using System.Windows;
using System.Windows.Forms;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Remembers where the contact-list window was left, like the client. The
    /// file lives beside the app's local data, never in the repository.
    ///
    /// Positions are device-independent pixels, which match physical pixels at
    /// the 100% scaling the reference capture uses.
    /// </summary>
    internal static class WindowPlacement
    {
        private static string FilePath { get { return DataPaths.PlacementFile; } }
        private static readonly double MinWidth = 200;
        private static readonly double MinHeight = 200;

        /// <summary>Applies the saved bounds if they still land on a monitor.</summary>
        public static void Restore(Window window)
        {
            try
            {
                if (!File.Exists(FilePath)) return;

                var parts = File.ReadAllText(FilePath).Split(',');
                if (parts.Length < 5) return;

                var rect = new Rect(
                    double.Parse(parts[0], CultureInfo.InvariantCulture),
                    double.Parse(parts[1], CultureInfo.InvariantCulture),
                    double.Parse(parts[2], CultureInfo.InvariantCulture),
                    double.Parse(parts[3], CultureInfo.InvariantCulture));
                var state = int.Parse(parts[4], CultureInfo.InvariantCulture) == 1
                    ? WindowState.Maximized
                    : WindowState.Normal;

                rect = Clamp(rect);

                window.WindowStartupLocation = WindowStartupLocation.Manual;
                window.Left = rect.Left;
                window.Top = rect.Top;
                window.Width = rect.Width;
                window.Height = rect.Height;
                window.WindowState = state;
            }
            catch (Exception)
            {
                // A corrupt or unreadable file just means default placement.
            }
        }

        public static void Save(Window window)
        {
            try
            {
                var bounds = window.RestoreBounds;
                if (bounds.IsEmpty || bounds.Width < 1 || bounds.Height < 1) return;

                var state = window.WindowState == WindowState.Maximized ? 1 : 0;
                var text = string.Join(",", new[]
                {
                    bounds.Left.ToString("R", CultureInfo.InvariantCulture),
                    bounds.Top.ToString("R", CultureInfo.InvariantCulture),
                    bounds.Width.ToString("R", CultureInfo.InvariantCulture),
                    bounds.Height.ToString("R", CultureInfo.InvariantCulture),
                    state.ToString(CultureInfo.InvariantCulture)
                });

                var directory = Path.GetDirectoryName(FilePath);
                if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
                File.WriteAllText(FilePath, text);
            }
            catch (Exception)
            {
                // Placement is a convenience; never let it break shutdown.
            }
        }

        /// <summary>Pulls the rectangle onto the monitor it mostly occupies.</summary>
        private static Rect Clamp(Rect rect)
        {
            var width = Math.Max(rect.Width, MinWidth);
            var height = Math.Max(rect.Height, MinHeight);

            var screen = Screen.PrimaryScreen;
            var bestArea = 0.0;
            var best = ToRect(screen.WorkingArea);
            foreach (var candidate in Screen.AllScreens)
            {
                var area = ToRect(candidate.WorkingArea);
                var overlap = Rect.Intersect(rect, area);
                var size = overlap.IsEmpty ? 0 : overlap.Width * overlap.Height;
                if (size > bestArea)
                {
                    bestArea = size;
                    best = area;
                }
            }

            width = Math.Min(width, best.Width);
            height = Math.Min(height, best.Height);

            // Keep the title bar reachable even if the old position is off-screen.
            var left = Math.Min(Math.Max(rect.Left, best.Left - width + 80), best.Right - 80);
            var top = Math.Min(Math.Max(rect.Top, best.Top), best.Bottom - 40);
            return new Rect(left, top, width, height);
        }

        private static Rect ToRect(System.Drawing.Rectangle rectangle) =>
            new Rect(rectangle.X, rectangle.Y, rectangle.Width, rectangle.Height);
    }
}
