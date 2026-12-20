using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The "Your emoticons" picker: the client's set cut from the picker capture,
    /// shown as a grid anchored above the smiley. It is a modeless popup, so the
    /// conversation stays usable and the same chevron toggles it closed.
    /// </summary>
    internal static class EmoticonPicker
    {
        private static readonly Dictionary<string, BitmapImage> Cache =
            new Dictionary<string, BitmapImage>(StringComparer.Ordinal);

        public static readonly string[] Files = BuildFiles();

        public static BitmapImage Image(string file)
        {
            return AppImages.Load("Assets/emoticons/" + file);
        }

        private static string[] BuildFiles()
        {
            var files = new string[40];
            for (var i = 0; i < files.Length; i++) files[i] = string.Format("emo-{0:00}.png", i + 1);
            return files;
        }

        private static readonly Color PanelBackground = Color.FromRgb(0xF7, 0xFB, 0xFE);

        /// <summary>Shows the picker above the anchor; selecting an item invokes the callback.</summary>
        /// <summary>The Emoji tab of the drawer: a plain grid of glow-on-hover cells.</summary>
        public static FrameworkElement Grid(Action<string> onChosen)
        {
            var grid = new WrapPanel { Margin = new Thickness(6, 4, 2, 4) };
            for (var i = 0; i < Files.Length; i++)
            {
                var index = i;
                var image = Image(Files[i]);
                var cell = new Border
                {
                    Width = 40,
                    Height = 38,
                    CornerRadius = new CornerRadius(8),
                    Background = Brushes.Transparent,
                    Cursor = System.Windows.Input.Cursors.Hand,
                    Child = image == null ? null : new Image { Source = image, Width = 24, Height = 24 },
                    ToolTip = EmoticonTable.CodeAt(i),
                };
                cell.MouseEnter += (s, e) => cell.Background = Hearth.HearthResources.Brush("Glow");
                cell.MouseLeave += (s, e) => cell.Background = Brushes.Transparent;
                cell.MouseLeftButtonUp += (s, e) =>
                {
                    e.Handled = true;
                    if (onChosen != null) onChosen(EmoticonTable.CodeAt(index));
                };
                grid.Children.Add(cell);
            }
            return grid;
        }
    }
}
