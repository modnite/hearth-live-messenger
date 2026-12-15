using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// The skin is cut 1:1 at 100 % and drawn with nearest-neighbour sampling so
    /// every pixel lands exactly. At 125 % or 150 % nearest-neighbour doubles some
    /// rows and columns and not others, which reads as jagged, uneven art; there the
    /// art is smoothed instead. At 100 % and 200 % nothing changes.
    /// </summary>
    internal static class DpiArt
    {
        private static bool _registered;

        public static void Register()
        {
            if (_registered) return;
            _registered = true;
            EventManager.RegisterClassHandler(typeof(Image), FrameworkElement.LoadedEvent,
                new RoutedEventHandler(OnImageLoaded));
        }

        private static void OnImageLoaded(object sender, RoutedEventArgs e)
        {
            var image = sender as Image;
            if (image == null) return;
            if (RenderOptions.GetBitmapScalingMode(image) != BitmapScalingMode.NearestNeighbor) return;

            var scale = GdiText.DeviceScale(image);
            if (IsWhole(scale)) return;
            RenderOptions.SetBitmapScalingMode(image, BitmapScalingMode.HighQuality);
        }

        private static bool IsWhole(double scale)
        {
            return Math.Abs(scale - Math.Round(scale)) < 0.01;
        }
    }
}
