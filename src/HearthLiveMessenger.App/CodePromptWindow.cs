using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Two-step verification prompt. The client draws this with the messenger
    /// chrome; that state has not been captured yet, so this is a plain OS-framed
    /// dialog sized like the measured message boxes (see docs/SCOPE.md).
    /// </summary>
    internal static class CodePromptWindow
    {
        public static string Ask(Window owner, string message)
        {
            var window = new Window
            {
                Title = "Hearth Live Messenger",
                Width = 360,
                Height = 170,
                ResizeMode = ResizeMode.NoResize,
                WindowStartupLocation = owner == null
                    ? WindowStartupLocation.CenterScreen
                    : WindowStartupLocation.CenterOwner,
                Owner = owner,
                ShowInTaskbar = false,
                Background = new SolidColorBrush(Color.FromRgb(0xF2, 0xF7, 0xFA)),
                FontFamily = new FontFamily("Segoe UI"),
                FontSize = 12,
            };

            var panel = new StackPanel { Margin = new Thickness(14) };

            panel.Children.Add(new TextBlock
            {
                Text = string.IsNullOrWhiteSpace(message)
                    ? "Enter the two-step verification code for your account."
                    : message,
                TextWrapping = TextWrapping.Wrap,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                Margin = new Thickness(0, 0, 0, 8),
            });

            var code = new TextBox
            {
                Width = 120,
                HorizontalAlignment = HorizontalAlignment.Left,
                MaxLength = 12,
                FontFamily = new FontFamily("Segoe UI"),
                FontSize = 12,
            };
            panel.Children.Add(code);

            var buttons = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Right,
                Margin = new Thickness(0, 12, 0, 0),
            };

            var ok = new Button { Content = "OK", Width = 72, Height = 23, IsDefault = true, Margin = new Thickness(0, 0, 6, 0) };
            var cancel = new Button { Content = "Cancel", Width = 72, Height = 23, IsCancel = true };
            buttons.Children.Add(ok);
            buttons.Children.Add(cancel);
            panel.Children.Add(buttons);

            window.Content = panel;
            code.Focus();

            string result = null;
            ok.Click += (s, e) =>
            {
                result = code.Text;
                window.DialogResult = true;
            };

            window.ShowDialog();
            return result;
        }
    }
}
