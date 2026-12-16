using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HearthLiveMessenger.App
{
    /// <summary>A small modal question with a few fields, in the same look as Options. Returns the answers, or null when cancelled.</summary>
    internal static class Prompt
    {
        public sealed class Item
        {
            public Item(string label, string value, bool secret = false, bool readOnly = false) { Label = label; Value = value; Secret = secret; ReadOnly = readOnly; }
            public string Label, Value; public bool Secret, ReadOnly;
        }

        public static string[] Show(Window owner, string title, string message, params Item[] items)
        {
            var window = new Window
            {
                Title = title, Owner = owner, WindowStartupLocation = WindowStartupLocation.CenterOwner, SizeToContent = SizeToContent.Height, Width = 440,
                ResizeMode = ResizeMode.NoResize, Background = (Brush)new BrushConverter().ConvertFromString("#EEF4F8"), FontFamily = new FontFamily("Segoe UI"), FontSize = 12,
            };
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 18, Foreground = (Brush)new BrushConverter().ConvertFromString("#355A88"), Margin = new Thickness(0, 0, 0, 6) });
            if (!string.IsNullOrEmpty(message)) panel.Children.Add(new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 10), Foreground = (Brush)new BrushConverter().ConvertFromString("#333333") });
            var boxes = new Control[items.Length];
            for (var i = 0; i < items.Length; i++)
            {
                panel.Children.Add(new TextBlock { Text = items[i].Label, Margin = new Thickness(0, 4, 0, 2) });
                if (items[i].Secret) boxes[i] = new PasswordBox { Height = 24, VerticalContentAlignment = VerticalAlignment.Center, Password = items[i].Value ?? "" };
                else boxes[i] = new TextBox { Height = items[i].ReadOnly ? 48 : 24, VerticalContentAlignment = VerticalAlignment.Center, Text = items[i].Value ?? "", IsReadOnly = items[i].ReadOnly, TextWrapping = TextWrapping.Wrap, AcceptsReturn = items[i].ReadOnly };
                boxes[i].BorderBrush = (Brush)new BrushConverter().ConvertFromString("#8FB6CC");
                panel.Children.Add(boxes[i]);
            }
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 14, 0, 0) };
            var ok = new Button { Content = "OK", Width = 72, Height = 23, IsDefault = true, Margin = new Thickness(0, 0, 8, 0) };
            var cancel = new Button { Content = "Cancel", Width = 72, Height = 23, IsCancel = true };
            ok.Click += (s, e) => window.DialogResult = true;
            buttons.Children.Add(ok); buttons.Children.Add(cancel);
            panel.Children.Add(buttons);
            window.Content = panel;
            if (boxes.Length > 0) window.Loaded += (s, e) => boxes[0].Focus();
            if (window.ShowDialog() != true) return null;
            var result = new string[items.Length];
            for (var i = 0; i < items.Length; i++)
                result[i] = boxes[i] is PasswordBox ? ((PasswordBox)boxes[i]).Password : ((TextBox)boxes[i]).Text;
            return result;
        }
    }
}
