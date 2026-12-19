using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App
{
    /// <summary>The phone's small input sheets (text prompts and pick lists), full width with finger-sized buttons.</summary>
    internal static class PhoneSheets
    {
        public sealed class Item
        {
            public string Label, Value; public bool Secret, ReadOnly;
            public Item(string label, string value = "", bool secret = false, bool readOnly = false) { Label = label; Value = value; Secret = secret; ReadOnly = readOnly; }
        }

        public static IBrush Ink = new SolidColorBrush(Color.Parse("#355A88"));

        public static NativeTextBox Field(string text, NativeFieldKind kind = NativeFieldKind.Text, bool readOnly = false)
        {
            var box = new NativeTextBox { Kind = kind, Text = text ?? "", Height = 36, IsReadOnly = readOnly, VerticalContentAlignment = VerticalAlignment.Center };
            box.Classes.Add("wlm");
            return box;
        }

        public static Button Btn(string text, Action click, bool primary = false, double minWidth = 76)
        {
            var b = new Button { Content = text, Height = 36, MinWidth = minWidth, Padding = new Thickness(14, 0), HorizontalContentAlignment = HorizontalAlignment.Center, VerticalContentAlignment = VerticalAlignment.Center };
            if (primary) b.Classes.Add("default");
            b.Click += (s, e) => click();
            return b;
        }

        /// <summary>Asks for one or more values. Null when cancelled.</summary>
        public static async Task<string[]> AskAsync(Window owner, string title, string ok, params Item[] items)
        {
            var sheet = new Window { Title = title, Background = Dialogs.SheetBrush };
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14), Spacing = 6 };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 19, Foreground = Ink, Margin = new Thickness(0, 0, 0, 6) });
            var boxes = new List<NativeTextBox>();
            foreach (var item in items)
            {
                panel.Children.Add(new TextBlock { Text = item.Label, Foreground = Ink });
                var box = Field(item.Value, item.Secret ? NativeFieldKind.Password : NativeFieldKind.Text, item.ReadOnly);
                boxes.Add(box);
                panel.Children.Add(box);
            }
            string[] result = null;
            var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Spacing = 8, Margin = new Thickness(0, 10, 0, 0) };
            row.Children.Add(Btn(ok ?? "OK", () => { result = boxes.Select(b => b.Text ?? "").ToArray(); sheet.Close(); }, true));
            row.Children.Add(Btn("Cancel", () => sheet.Close()));
            panel.Children.Add(row);
            sheet.Content = new ScrollViewer { Content = panel };
            await sheet.ShowDialog(owner);
            return result;
        }

        /// <summary>A list to pick from (one or several). Null when cancelled.</summary>
        public static async Task<List<int>> PickAsync(Window owner, string title, string ok, IList<string> labels, bool multiple)
        {
            var sheet = new Window { Title = title, Background = Dialogs.SheetBrush };
            var list = new ListBox { SelectionMode = multiple ? SelectionMode.Multiple | SelectionMode.Toggle : SelectionMode.Single, MaxHeight = 360 };
            foreach (var l in labels) list.Items.Add(new TextBlock { Text = l, Padding = new Thickness(4, 8), TextTrimming = TextTrimming.CharacterEllipsis });
            List<int> result = null;
            var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Spacing = 8, Margin = new Thickness(0, 10, 0, 0) };
            row.Children.Add(Btn(ok, () => { result = list.SelectedItems.Cast<object>().Select(i => list.Items.IndexOf(i)).ToList(); sheet.Close(); }, true));
            row.Children.Add(Btn("Cancel", () => sheet.Close()));
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14), Spacing = 6 };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 19, Foreground = Ink });
            panel.Children.Add(list);
            panel.Children.Add(row);
            sheet.Content = panel;
            await sheet.ShowDialog(owner);
            return result;
        }

        public static async Task<bool> ConfirmAsync(Window owner, string title, string ok)
        {
            var sheet = new Window { Title = title, Background = Dialogs.SheetBrush };
            var yes = false;
            var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Spacing = 8, Margin = new Thickness(0, 14, 0, 0) };
            row.Children.Add(Btn(ok, () => { yes = true; sheet.Close(); }, true));
            row.Children.Add(Btn("Cancel", () => sheet.Close()));
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 19, Foreground = Ink, TextWrapping = TextWrapping.Wrap });
            panel.Children.Add(row);
            sheet.Content = panel;
            await sheet.ShowDialog(owner);
            return yes;
        }
    }
}
