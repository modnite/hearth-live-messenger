using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>The "Your emoticons" picker: the client's 40 emoticons in a grid.</summary>
    internal static class EmoticonPicker
    {
        public static readonly string[] Files = BuildFiles();

        public static IImage Image(string file)
        {
            return AppImages.Load("Assets/emoticons/" + file);
        }

        private static string[] BuildFiles()
        {
            var files = new string[40];
            for (var i = 0; i < files.Length; i++) files[i] = string.Format("emo-{0:00}.png", i + 1);
            return files;
        }

        /// <summary>The Emoji tab of the drawer: a plain grid of glow-on-hover cells.</summary>
        public static Control Grid(Action<string> onChosen)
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
                    Cursor = new Avalonia.Input.Cursor(Avalonia.Input.StandardCursorType.Hand),
                    Child = image == null ? null : new Image { Source = image, Width = 24, Height = 24 },
                };
                ToolTip.SetTip(cell, EmoticonTable.CodeAt(i));
                cell.PointerEntered += (s, e) => cell.Background = Hearth.HearthResources.Brush("Glow");
                cell.PointerExited += (s, e) => cell.Background = Brushes.Transparent;
                cell.PointerReleased += (s, e) =>
                {
                    e.Handled = true;
                    onChosen?.Invoke(EmoticonTable.CodeAt(index));
                };
                grid.Children.Add(cell);
            }
            return grid;
        }

        public static Control Build(Action<string> onChosen)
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
            for (var i = 0; i < Files.Length; i++)
            {
                var index = i;
                var image = Image(Files[i]);
                var cell = new Border
                {
                    Width = 28,
                    Height = 28,
                    Margin = new Thickness(1),
                    Background = Brushes.White,
                    BorderBrush = new SolidColorBrush(Color.FromRgb(0xD6, 0xE7, 0xF2)),
                    BorderThickness = new Thickness(1),
                    Cursor = new Avalonia.Input.Cursor(Avalonia.Input.StandardCursorType.Hand),
                    Child = image == null ? null : new Image { Source = image, Width = 20, Height = 20 },
                };
                ToolTip.SetTip(cell, EmoticonTable.CodeAt(i));
                cell.PointerEntered += (s, e) => cell.Background = new SolidColorBrush(Color.FromRgb(0xE3, 0xF5, 0xFE));
                cell.PointerExited += (s, e) => cell.Background = Brushes.White;
                cell.PointerReleased += (s, e) =>
                {
                    e.Handled = true;
                    onChosen?.Invoke(EmoticonTable.CodeAt(index));
                };
                grid.Children.Add(cell);
            }
            panel.Children.Add(grid);

            return new Border
            {
                Background = new SolidColorBrush(Color.FromRgb(0xF7, 0xFB, 0xFE)),
                BorderBrush = new SolidColorBrush(Color.FromRgb(0x9A, 0xC3, 0xDE)),
                BorderThickness = new Thickness(1),
                Child = panel,
            };
        }
    }
}
