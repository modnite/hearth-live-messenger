using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Small helpers shared by the code-built windows (Options, Add, conversation panes, dialogs).</summary>
    internal static class Ui
    {
        public static SolidColorBrush Brush(string hex) { return new SolidColorBrush(Color.Parse(hex)); }

        public static Window NewWindow(string title, double width, double height, bool resize = false)
        {
            var window = new Window
            {
                Title = title, Width = width, Height = height, CanResize = resize, ShowInTaskbar = false,
                WindowStartupLocation = WindowStartupLocation.CenterOwner,
                Background = Brush("#EEF4F8"),
            };
            try { window.Icon = new WindowIcon(Rendering.AppImages.Open("Assets/app.ico")); } catch (Exception) { }
            return window;
        }

        public static Button Btn(string text, Action click, double minWidth = 0)
        {
            var b = new Button { Content = text, Height = 23, MinWidth = minWidth, Padding = new Thickness(12, 0) };
            if (click != null) b.Click += (s, e) => click();
            return b;
        }

        public static TextBox Field(string text, double width, bool readOnly = false, bool secret = false)
        {
            var box = new TextBox { Text = text ?? "", Width = width, Height = 24, IsReadOnly = readOnly };
            box.Classes.Add("wlm");
            if (secret) box.PasswordChar = '•';
            return box;
        }

        public static TextBlock Text(string text, string colour = "#333333", double size = 12, bool bold = false)
        {
            return new TextBlock { Text = text, Foreground = Brush(colour), FontSize = size, FontWeight = bold ? FontWeight.SemiBold : FontWeight.Normal, VerticalAlignment = VerticalAlignment.Center };
        }
    }

    /// <summary>A small modal question with a few fields, in the same look as Options. Null when cancelled.</summary>
    internal static class Prompt
    {
        public sealed class Item
        {
            public Item(string label, string value, bool secret = false, bool readOnly = false) { Label = label; Value = value; Secret = secret; ReadOnly = readOnly; }
            public string Label, Value; public bool Secret, ReadOnly;
        }

        public static async Task<string[]> ShowAsync(Window owner, string title, string message, params Item[] items)
        {
            var window = Ui.NewWindow(title, 440, 100);
            window.SizeToContent = SizeToContent.Height;
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 18, Foreground = Ui.Brush("#355A88"), Margin = new Thickness(0, 0, 0, 6) });
            if (!string.IsNullOrEmpty(message)) panel.Children.Add(new TextBlock { Text = message, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 10) });
            var boxes = new TextBox[items.Length];
            for (var i = 0; i < items.Length; i++)
            {
                panel.Children.Add(new TextBlock { Text = items[i].Label, Margin = new Thickness(0, 4, 0, 2) });
                var box = new TextBox { Height = items[i].ReadOnly ? 48 : 24, Text = items[i].Value ?? "", IsReadOnly = items[i].ReadOnly, TextWrapping = TextWrapping.Wrap, AcceptsReturn = items[i].ReadOnly };
                box.Classes.Add("wlm");
                if (items[i].Secret) box.PasswordChar = '•';
                boxes[i] = box;
                panel.Children.Add(box);
            }
            var ok = Dialogs.NewButton("OK", 72, isDefault: true);
            var cancel = Dialogs.NewButton("Cancel", 72, isCancel: true);
            ok.Margin = new Thickness(0, 0, 8, 0);
            panel.Children.Add(new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 14, 0, 0), Children = { ok, cancel } });
            window.Content = panel;
            var accepted = false;
            ok.Click += (s, e) => { accepted = true; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            if (boxes.Length > 0) window.Opened += (s, e) => boxes[0].Focus();
            await window.ShowDialog(owner);
            return accepted ? boxes.Select(b => b.Text ?? "").ToArray() : null;
        }
    }

    /// <summary>The client's own question box: the pale sheet, a blue heading, buttons on a white band.</summary>
    internal static class MessageDialog
    {
        public static async Task<bool> ConfirmAsync(Window owner, string heading, string body, string confirm, string cancel)
        {
            var window = Ui.NewWindow("Hearth Live Messenger", 340, 100);
            window.SizeToContent = SizeToContent.Height;
            window.Background = Ui.Brush("#EAF4FA");
            var yes = Dialogs.NewButton(confirm, 72, isDefault: true);
            var no = Dialogs.NewButton(cancel, 72, isCancel: true);
            yes.Margin = new Thickness(0, 0, 6, 0);
            var band = new Border
            {
                Background = Brushes.White, BorderBrush = Ui.Brush("#D8E8F0"), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(12, 7),
                Child = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Children = { yes, no } },
            };
            var text = new StackPanel { Margin = new Thickness(18, 14, 18, 18) };
            text.Children.Add(new TextBlock { Text = heading, FontSize = 15, Foreground = Ui.Brush("#355A88"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, 6) });
            if (!string.IsNullOrEmpty(body)) text.Children.Add(new TextBlock { Text = body, TextWrapping = TextWrapping.Wrap });
            var root = new StackPanel { Children = { text, band } };
            window.Content = root;
            var ok = false;
            yes.Click += (s, e) => { ok = true; window.Close(); };
            no.Click += (s, e) => window.Close();
            await window.ShowDialog(owner);
            return ok;
        }
    }

    /// <summary>A plain list to pick from, in the board's palette.</summary>
    internal static class ChoiceWindow
    {
        public static async Task<List<int>> PickAsync(Window owner, string title, string button, IList<string> labels, bool multiple)
        {
            var list = new ListBox { SelectionMode = multiple ? SelectionMode.Multiple | SelectionMode.Toggle : SelectionMode.Single, Margin = new Thickness(0, 0, 0, 10), BorderBrush = Ui.Brush("#8FB6CC"), BorderThickness = new Thickness(1) };
            foreach (var label in labels) list.Items.Add(new TextBlock { Text = label });
            var ok = Dialogs.NewButton(button, 80, isDefault: true);
            var cancel = Dialogs.NewButton("Cancel", 72, isCancel: true);
            ok.Margin = new Thickness(0, 0, 8, 0);
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Children = { ok, cancel } };
            var panel = new DockPanel { Margin = new Thickness(14) };
            DockPanel.SetDock(buttons, Dock.Bottom);
            panel.Children.Add(buttons);
            panel.Children.Add(list);
            var window = Ui.NewWindow(title, 380, 360);
            window.Content = panel;
            var accepted = false;
            ok.Click += (s, e) => { accepted = true; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            await window.ShowDialog(owner);
            if (!accepted) return null;
            return list.Selection.SelectedIndexes.ToList();
        }
    }

    /// <summary>The Photos entry of the strip: every picture shared in the room.</summary>
    internal sealed class MediaWindow : Window
    {
        public MediaWindow(HearthAccount account, Room room)
        {
            Title = "Photos"; Width = 520; Height = 460; WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Background = Ui.Brush("#EEF6FB");
            var wrap = new WrapPanel { Margin = new Thickness(10) };
            Content = new ScrollViewer { VerticalScrollBarVisibility = Avalonia.Controls.Primitives.ScrollBarVisibility.Auto, Content = wrap };
            Opened += async (s, e) =>
            {
                try
                {
                    var items = await account.Session.Api.GetMediaAsync(room.Id);
                    foreach (var item in items.Where(i => i.IsImage))
                    {
                        var image = new Image { Width = 112, Height = 112, Stretch = Stretch.UniformToFill };
                        wrap.Children.Add(new Border { Margin = new Thickness(4), BorderThickness = new Thickness(2), BorderBrush = Ui.Brush("#CFE3EF"), CornerRadius = new CornerRadius(6), ClipToBounds = true, Child = image });
                        try
                        {
                            var bytes = await account.Session.DownloadAttachmentAsync(room.Id, item);
                            if (bytes == null || bytes.Length == 0) continue;
                            using (var stream = new System.IO.MemoryStream(bytes)) image.Source = Bitmap.DecodeToWidth(stream, 224);
                        }
                        catch (Exception) { }
                    }
                }
                catch (Exception) { }
            };
        }
    }
}
