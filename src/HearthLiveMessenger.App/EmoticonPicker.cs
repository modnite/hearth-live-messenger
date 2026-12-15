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
        public static Popup Show(Window owner, UIElement anchor, Action<string> onChosen)
        {
            var panel = new StackPanel { Margin = new Thickness(8) };
            panel.Children.Add(new TextBlock
            {
                Text = "Your emoticons",
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.FromRgb(0x35, 0x5A, 0x88)),
                Margin = new Thickness(2, 0, 0, 6),
            });

            var grid = new WrapPanel { Width = 300 };
            var popup = new Popup
            {
                PlacementTarget = anchor,
                Placement = PlacementMode.Top,
                StaysOpen = true,
                AllowsTransparency = false,
                HorizontalOffset = -40,
                VerticalOffset = -4,
            };

            for (var i = 0; i < Files.Length; i++)
            {
                var index = i;
                var image = Image(Files[i]);
                var button = new Button
                {
                    Width = 28,
                    Height = 28,
                    Margin = new Thickness(1),
                    Style = Application.Current == null
                        ? null
                        : Application.Current.TryFindResource("WlmCellButton") as Style,
                    ToolTip = EmoticonTable.CodeAt(i),
                    Content = image == null ? null : new Image { Source = image, Width = 20, Height = 20 },
                };
                button.Click += (s, e) =>
                {
                    popup.IsOpen = false;
                    if (onChosen != null) onChosen(EmoticonTable.CodeAt(index));
                };
                grid.Children.Add(button);
            }
            panel.Children.Add(grid);

            popup.Child = new Border
            {
                Background = new SolidColorBrush(PanelBackground),
                BorderBrush = new SolidColorBrush(Color.FromRgb(0x9A, 0xC3, 0xDE)),
                BorderThickness = new Thickness(1),
                Child = panel,
            };
            popup.IsOpen = true;
            return popup;
        }
    }
}
