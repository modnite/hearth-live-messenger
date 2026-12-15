using System;
using System.Globalization;
using System.IO;
using Avalonia;
using Avalonia.Controls;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>Remembers the contact list's position and size between runs.</summary>
    internal static class WindowPlacement
    {
        public static void Save(Window window)
        {
            try
            {
                if (window.WindowState != WindowState.Normal) return;
                Directory.CreateDirectory(DataPaths.Root);
                var p = window.Position;
                File.WriteAllText(DataPaths.PlacementFile, string.Join(" ",
                    p.X.ToString(CultureInfo.InvariantCulture), p.Y.ToString(CultureInfo.InvariantCulture),
                    ((int)window.Width).ToString(CultureInfo.InvariantCulture),
                    ((int)window.Height).ToString(CultureInfo.InvariantCulture)));
            }
            catch (Exception)
            {
            }
        }

        public static void Restore(Window window)
        {
            try
            {
                if (!File.Exists(DataPaths.PlacementFile)) return;
                var parts = File.ReadAllText(DataPaths.PlacementFile).Split(' ');
                if (parts.Length != 4) return;
                var x = int.Parse(parts[0], CultureInfo.InvariantCulture);
                var y = int.Parse(parts[1], CultureInfo.InvariantCulture);
                var w = int.Parse(parts[2], CultureInfo.InvariantCulture);
                var h = int.Parse(parts[3], CultureInfo.InvariantCulture);
                if (w < window.MinWidth || h < window.MinHeight) return;
                window.WindowStartupLocation = WindowStartupLocation.Manual;
                window.Position = new PixelPoint(x, y);
                window.Width = w;
                window.Height = h;
            }
            catch (Exception)
            {
            }
        }
    }
}
