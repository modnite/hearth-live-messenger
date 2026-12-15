using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The client's own question box, in place of the stock Windows one: the pale
    /// sheet the Options and call windows use, a blue heading, and skinned buttons
    /// on a white band.
    /// </summary>
    internal static class MessageDialog
    {
        /// <summary>Asks a yes/no question. Returns true only for the confirm button.</summary>
        public static bool Confirm(Window owner, string heading, string body, string confirm, string cancel)
        {
            var sheet = Color.FromRgb(0xEA, 0xF4, 0xFA);
            var window = new Window
            {
                Title = "Hearth Live Messenger",
                Owner = owner,
                WindowStartupLocation = owner == null
                    ? WindowStartupLocation.CenterScreen
                    : WindowStartupLocation.CenterOwner,
                ResizeMode = ResizeMode.NoResize,
                ShowInTaskbar = false,
                SizeToContent = SizeToContent.WidthAndHeight,
                Background = new SolidColorBrush(sheet),
                FontFamily = new FontFamily("Segoe UI"),
                FontSize = 12,
                UseLayoutRounding = true,
                SnapsToDevicePixels = true,
            };
            TextOptions.SetTextFormattingMode(window, TextFormattingMode.Display);

            var root = new DockPanel { Width = 340, LastChildFill = true };

            var band = new Border
            {
                Background = Brushes.White,
                BorderBrush = new SolidColorBrush(Color.FromRgb(0xD8, 0xE8, 0xF0)),
                BorderThickness = new Thickness(0, 1, 0, 0),
                Padding = new Thickness(12, 7, 12, 7),
            };
            DockPanel.SetDock(band, Dock.Bottom);

            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
            var yes = new Button { Content = confirm, MinWidth = 72, Height = 23, IsDefault = true, Margin = new Thickness(0, 0, 6, 0) };
            var no = new Button { Content = cancel, MinWidth = 72, Height = 23, IsCancel = true };
            yes.Click += (s, e) => { window.DialogResult = true; };
            buttons.Children.Add(yes);
            buttons.Children.Add(no);
            band.Child = buttons;
            root.Children.Add(band);

            var text = new StackPanel { Margin = new Thickness(18, 14, 18, 18) };
            text.Children.Add(new TextBlock
            {
                Text = heading,
                FontSize = 15,
                Foreground = new SolidColorBrush(Color.FromRgb(0x35, 0x5A, 0x88)),
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 6),
            });
            if (!string.IsNullOrEmpty(body))
            {
                text.Children.Add(new TextBlock
                {
                    Text = body,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                    TextWrapping = TextWrapping.Wrap,
                });
            }
            root.Children.Add(text);

            window.Content = root;
            window.Loaded += (s, e) => yes.Focus();
            return window.ShowDialog() == true;
        }
    }
}
