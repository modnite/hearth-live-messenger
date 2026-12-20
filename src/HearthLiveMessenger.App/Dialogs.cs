using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using HearthLiveMessenger.App.Hearth;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The Hearth dialog card shared by every small question box: a title, an optional
    /// body, and Cancel / primary buttons on the right. Same layout as the Linux client.
    /// </summary>
    internal static class Dialogs
    {
        public static Window Sheet(Window owner, string title, double width)
        {
            var window = new Window
            {
                Title = title,
                Owner = owner,
                Width = width,
                SizeToContent = SizeToContent.Height,
                ResizeMode = ResizeMode.NoResize,
                ShowInTaskbar = false,
                WindowStartupLocation = owner == null ? WindowStartupLocation.CenterScreen : WindowStartupLocation.CenterOwner,
                Style = HearthParts.S("Window"),
            };
            window.PreviewKeyDown += (s, e) => { if (e.Key == Key.Escape) { e.Handled = true; window.Close(); } };
            return window;
        }

        /// <summary>A dialog card: title, body, buttons. Returns the window and the button row.</summary>
        public static Window Card(Window owner, string title, UIElement body, out StackPanel buttons, double width = 340)
        {
            var window = Sheet(owner, title, width);
            var panel = new StackPanel { Margin = new Thickness(18, 16, 18, 16) };
            panel.Children.Add(HearthParts.Text(title, 16, "Section"));
            if (body != null)
            {
                var holder = new ContentControl { Content = body, Margin = new Thickness(0, 12, 0, 0), Focusable = false };
                panel.Children.Add(holder);
            }
            buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 16, 0, 0) };
            panel.Children.Add(buttons);
            window.Content = panel;
            return window;
        }

        public static TextBlock Body(string text)
        {
            var t = HearthParts.Text(text ?? string.Empty, 13, "Text");
            t.TextWrapping = TextWrapping.Wrap;
            return t;
        }

        public static Button Cancel(string text = "Cancel")
        {
            return new Button { Content = text, IsCancel = true, MinWidth = 72, Margin = new Thickness(0, 0, 8, 0) };
        }

        public static Button Main(string text, bool danger = false)
        {
            return new Button { Content = text, IsDefault = true, MinWidth = 72, Style = HearthParts.S(danger ? "DangerStyle" : "Primary") };
        }

        public static Task<bool> ConfirmAsync(Window owner, string title, string question)
        {
            return ConfirmAsync(owner, title, question, "OK", false);
        }

        public static Task<bool> ConfirmAsync(Window owner, string title, string question, string confirm, bool danger)
        {
            return Task.FromResult(MessageDialog.Confirm(owner, title, question, confirm, "Cancel", danger));
        }

        /// <summary>One line of text (rename a group, a topic). Null when cancelled.</summary>
        public static Task<string> AskTextAsync(Window owner, string title, string initial, string label, string confirm = "Save")
        {
            var box = new TextBox { Text = initial ?? string.Empty };
            HA.SetWatermark(box, label);
            StackPanel buttons;
            var window = Card(owner, title, box, out buttons);
            var cancel = Cancel();
            var ok = Main(confirm);
            ok.Click += (s, e) => window.DialogResult = true;
            buttons.Children.Add(cancel);
            buttons.Children.Add(ok);
            window.Loaded += (s, e) => { box.Focus(); box.SelectAll(); };
            return Task.FromResult(window.ShowDialog() == true ? box.Text : null);
        }

        /// <summary>Pick from a list (add people, forward to). Multiple picks when <paramref name="many"/>.</summary>
        public static Task<List<T>> PickAsync<T>(Window owner, string title, IList<T> items, Func<T, string> label, bool many, string confirm)
        {
            var search = new TextBox { Style = HearthParts.S("Search") };
            HA.SetWatermark(search, "Search");
            var list = new HStack { Spacing = 2 };
            var chosen = new HashSet<int>();
            var rows = new List<FrameworkElement>();
            Button ok = null;
            Window window = null;
            for (var i = 0; i < items.Count; i++)
            {
                var index = i;
                FrameworkElement row;
                if (many)
                {
                    var check = new CheckBox { Content = label(items[i]), Margin = new Thickness(4) };
                    RoutedEventHandler changed = (s, e) => { if (check.IsChecked == true) chosen.Add(index); else chosen.Remove(index); ok.IsEnabled = chosen.Count > 0; };
                    check.Checked += changed;
                    check.Unchecked += changed;
                    row = check;
                }
                else
                {
                    var b = new Border { Padding = new Thickness(8, 6, 8, 6), CornerRadius = new CornerRadius(6), Child = HearthParts.Text(label(items[i]), 13), Style = HearthParts.S("Row") };
                    b.MouseLeftButtonUp += (s, e) => { chosen.Clear(); chosen.Add(index); window.DialogResult = true; };
                    row = b;
                }
                row.Tag = label(items[i]);
                rows.Add(row);
                list.Children.Add(row);
            }
            search.TextChanged += (s, e) =>
            {
                var q = (search.Text ?? string.Empty).Trim();
                foreach (var r in rows) r.Visibility = q.Length == 0 || ((string)r.Tag).IndexOf(q, StringComparison.CurrentCultureIgnoreCase) >= 0 ? Visibility.Visible : Visibility.Collapsed;
            };
            var body = new HStack { Spacing = 8 };
            body.Children.Add(search);
            body.Children.Add(new ScrollViewer { Content = list, MaxHeight = 300, VerticalScrollBarVisibility = ScrollBarVisibility.Auto });
            StackPanel buttons;
            window = Card(owner, title, body, out buttons);
            buttons.Children.Add(Cancel());
            if (many)
            {
                ok = Main(confirm);
                ok.IsEnabled = false;
                ok.Click += (s, e) => window.DialogResult = true;
                buttons.Children.Add(ok);
            }
            window.Loaded += (s, e) => search.Focus();
            var confirmed = window.ShowDialog() == true;
            if (!confirmed) return Task.FromResult(new List<T>());
            return Task.FromResult(chosen.OrderBy(i => i).Select(i => items[i]).ToList());
        }
    }

    /// <summary>Yes/no questions.</summary>
    internal static class MessageDialog
    {
        public static bool Confirm(Window owner, string heading, string body, string confirm, string cancel)
        {
            return Confirm(owner, heading, body, confirm, cancel, false);
        }

        public static bool Confirm(Window owner, string heading, string body, string confirm, string cancel, bool danger)
        {
            StackPanel buttons;
            var window = Dialogs.Card(owner, heading, string.IsNullOrEmpty(body) ? null : Dialogs.Body(body), out buttons);
            var no = Dialogs.Cancel(cancel);
            var yes = Dialogs.Main(confirm, danger);
            yes.Click += (s, e) => window.DialogResult = true;
            buttons.Children.Add(no);
            buttons.Children.Add(yes);
            window.Loaded += (s, e) => yes.Focus();
            return window.ShowDialog() == true;
        }
    }

    /// <summary>A few labelled fields. Null when cancelled.</summary>
    internal static class Prompt
    {
        public sealed class Item
        {
            public Item(string label, string value, bool secret = false, bool readOnly = false) { Label = label; Value = value; Secret = secret; ReadOnly = readOnly; }
            public string Label, Value; public bool Secret, ReadOnly;
        }

        public static string[] Show(Window owner, string title, string message, params Item[] items)
        {
            var body = new StackPanel();
            if (!string.IsNullOrWhiteSpace(message))
            {
                var m = Dialogs.Body(message);
                m.Margin = new Thickness(0, 0, 0, 6);
                body.Children.Add(m);
            }
            var boxes = new Control[items.Length];
            for (var i = 0; i < items.Length; i++)
            {
                if (items[i].Secret)
                {
                    var p = new PasswordBox { Password = items[i].Value ?? string.Empty };
                    HA.SetWatermark(p, items[i].Label);
                    HA.SetIsEmpty(p, p.Password.Length == 0);
                    p.PasswordChanged += (s, e) => HA.SetIsEmpty(p, p.Password.Length == 0);
                    boxes[i] = p;
                }
                else
                {
                    var t = new TextBox { Text = items[i].Value ?? string.Empty, IsReadOnly = items[i].ReadOnly, TextWrapping = items[i].ReadOnly ? TextWrapping.Wrap : TextWrapping.NoWrap };
                    HA.SetWatermark(t, items[i].Label);
                    boxes[i] = t;
                }
                boxes[i].Margin = new Thickness(0, 6, 0, 0);
                body.Children.Add(boxes[i]);
            }
            StackPanel buttons;
            var window = Dialogs.Card(owner, title, body, out buttons, 360);
            var cancel = Dialogs.Cancel();
            var ok = Dialogs.Main("OK");
            ok.Click += (s, e) => window.DialogResult = true;
            buttons.Children.Add(cancel);
            buttons.Children.Add(ok);
            if (boxes.Length > 0) window.Loaded += (s, e) => boxes[0].Focus();
            if (window.ShowDialog() != true) return null;
            var result = new string[items.Length];
            for (var i = 0; i < items.Length; i++)
                result[i] = boxes[i] is PasswordBox ? ((PasswordBox)boxes[i]).Password : ((TextBox)boxes[i]).Text;
            return result;
        }
    }

    /// <summary>Asks for the two-step sign-in code. Null when cancelled.</summary>
    internal static class CodePromptWindow
    {
        public static string Ask(Window owner, string message)
        {
            var code = new TextBox { MaxLength = 12, Width = 160, HorizontalAlignment = HorizontalAlignment.Left };
            HA.SetWatermark(code, "Code");
            var body = new StackPanel();
            if (!string.IsNullOrWhiteSpace(message))
            {
                var m = Dialogs.Body(message);
                m.Margin = new Thickness(0, 0, 0, 10);
                body.Children.Add(m);
            }
            body.Children.Add(code);
            StackPanel buttons;
            var window = Dialogs.Card(owner, "Two-step sign-in", body, out buttons);
            var cancel = Dialogs.Cancel();
            var ok = Dialogs.Main("Sign in");
            ok.Click += (s, e) => window.DialogResult = true;
            buttons.Children.Add(cancel);
            buttons.Children.Add(ok);
            window.Loaded += (s, e) => code.Focus();
            return window.ShowDialog() == true ? (code.Text ?? string.Empty).Trim() : null;
        }
    }
}
