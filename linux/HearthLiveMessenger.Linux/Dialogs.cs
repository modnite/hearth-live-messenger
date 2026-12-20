using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// HearthDialog: the one popup. Section-style title, body, pill buttons on the right (Cancel plain,
    /// the confirm primary or danger). Escape always closes it.
    /// </summary>
    internal static class Dialogs
    {
        public static Window NewSheet(string title, double width, double height)
        {
            var window = new Window
            {
                Title = title,
                Width = width,
                SizeToContent = height <= 0 ? SizeToContent.Height : SizeToContent.Manual,
                CanResize = false,
                ShowInTaskbar = false,
                WindowStartupLocation = WindowStartupLocation.CenterOwner,
                Icon = new WindowIcon(AppImages.Open("Assets/app.ico")),
            };
            if (height > 0) window.Height = height;
            window.KeyDown += (s, e) => { if (e.Key == Key.Escape) window.Close(); };
            return window;
        }

        public static Button NewButton(string text, double width, bool isDefault = false, bool isCancel = false)
        {
            var button = new Button { Content = text, IsDefault = isDefault, IsCancel = isCancel, MinWidth = Math.Min(width, 72) };
            if (isDefault) button.Classes.Add("primary");
            return button;
        }

        /// <summary>A dialog card: title, body, buttons. Returns the window and the button row.</summary>
        private static Window Card(string title, Control body, out StackPanel buttons, double width = 340)
        {
            var window = NewSheet(title, width, 0);
            var panel = new StackPanel { Margin = new Thickness(18, 16, 18, 16), Spacing = 12 };
            panel.Children.Add(new TextBlock { Text = title, FontSize = 16 }.Res(TextBlock.ForegroundProperty, "Section"));
            if (body != null) panel.Children.Add(body);
            buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Spacing = 8, Margin = new Thickness(0, 4, 0, 0) };
            panel.Children.Add(buttons);
            window.Content = panel;
            return window;
        }

        private static TextBlock Body(string text)
        {
            return new TextBlock { Text = text ?? string.Empty, TextWrapping = TextWrapping.Wrap, FontSize = 13 }.Res(TextBlock.ForegroundProperty, "Text");
        }

        /// <summary>Two-step verification prompt. Returns null when cancelled.</summary>
        public static async Task<string> AskCodeAsync(Window owner, string message)
        {
            var code = new TextBox { MaxLength = 12, Watermark = "Code", Width = 160, HorizontalAlignment = HorizontalAlignment.Left };
            var body = new StackPanel { Spacing = 10 };
            if (!string.IsNullOrWhiteSpace(message)) body.Children.Add(Body(message));
            body.Children.Add(code);
            StackPanel buttons;
            var window = Card("Two-step sign-in", body, out buttons);
            var cancel = NewButton("Cancel", 72, isCancel: true);
            var ok = NewButton("Sign in", 72, isDefault: true);
            buttons.Children.Add(cancel);
            buttons.Children.Add(ok);

            string result = null;
            ok.Click += (s, e) => { result = code.Text; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            window.Opened += (s, e) => code.Focus();
            await window.ShowDialog(owner);
            return result;
        }

        /// <summary>A question; true when confirmed.</summary>
        public static Task<bool> ConfirmAsync(Window owner, string title, string question)
        {
            return ConfirmAsync(owner, title, question, "OK", false);
        }

        public static async Task<bool> ConfirmAsync(Window owner, string title, string question, string confirm, bool danger)
        {
            StackPanel buttons;
            var window = Card(title, string.IsNullOrEmpty(question) ? null : Body(question), out buttons);
            var cancel = NewButton("Cancel", 72, isCancel: true);
            var yes = new Button { Content = confirm, IsDefault = true };
            yes.Classes.Add(danger ? "danger" : "primary");
            buttons.Children.Add(cancel);
            buttons.Children.Add(yes);

            var answer = false;
            yes.Click += (s, e) => { answer = true; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            await window.ShowDialog(owner);
            return answer;
        }

        /// <summary>One line of text (rename a group, a topic). Null when cancelled.</summary>
        public static async Task<string> AskTextAsync(Window owner, string title, string initial, string label, string confirm = "Save")
        {
            var box = new TextBox { Text = initial ?? string.Empty, Watermark = label };
            StackPanel buttons;
            var window = Card(title, box, out buttons);
            var cancel = NewButton("Cancel", 72, isCancel: true);
            var ok = NewButton(confirm, 72, isDefault: true);
            buttons.Children.Add(cancel);
            buttons.Children.Add(ok);
            string result = null;
            ok.Click += (s, e) => { result = box.Text; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            window.Opened += (s, e) => { box.Focus(); box.SelectAll(); };
            await window.ShowDialog(owner);
            return result;
        }

        /// <summary>Pick from a list (add people, forward to). Multiple picks when <paramref name="many"/>.</summary>
        public static async Task<List<T>> PickAsync<T>(Window owner, string title, IList<T> items, Func<T, string> label, bool many, string confirm)
        {
            var search = new TextBox { Watermark = "Search" };
            search.Classes.Add("search");
            var list = new StackPanel { Spacing = 2 };
            var chosen = new HashSet<int>();
            var rows = new List<Control>();
            Button ok = null;
            Window window = null;
            for (var i = 0; i < items.Count; i++)
            {
                var index = i;
                Control row;
                if (many)
                {
                    var check = new CheckBox { Content = label(items[i]), Margin = new Thickness(4, 4) };
                    check.IsCheckedChanged += (s, e) => { if (check.IsChecked == true) chosen.Add(index); else chosen.Remove(index); ok.IsEnabled = chosen.Count > 0; };
                    row = check;
                }
                else
                {
                    var b = new Border { Padding = new Thickness(8, 6), CornerRadius = new CornerRadius(6), Child = HearthParts.Text(label(items[i]), 13) };
                    b.Classes.Add("row");
                    b.PointerReleased += (s, e) => { chosen.Clear(); chosen.Add(index); window.Close(); };
                    row = b;
                }
                row.Tag = label(items[i]);
                rows.Add(row);
                list.Children.Add(row);
            }
            search.TextChanged += (s, e) =>
            {
                var q = (search.Text ?? string.Empty).Trim();
                foreach (var r in rows) r.IsVisible = q.Length == 0 || ((string)r.Tag).IndexOf(q, StringComparison.CurrentCultureIgnoreCase) >= 0;
            };
            var body = new StackPanel { Spacing = 8 };
            body.Children.Add(search);
            body.Children.Add(new ScrollViewer { Content = list, MaxHeight = 300 });
            StackPanel buttons;
            window = Card(title, body, out buttons);
            var cancel = NewButton("Cancel", 72, isCancel: true);
            buttons.Children.Add(cancel);
            var confirmed = !many;
            cancel.Click += (s, e) => { confirmed = false; chosen.Clear(); window.Close(); };
            if (many)
            {
                ok = NewButton(confirm, 72, isDefault: true);
                ok.IsEnabled = false;
                ok.Click += (s, e) => { confirmed = true; window.Close(); };
                buttons.Children.Add(ok);
            }
            window.Opened += (s, e) => search.Focus();
            await window.ShowDialog(owner);
            if (!confirmed && many) return new List<T>();
            return chosen.OrderBy(i => i).Select(i => items[i]).ToList();
        }
    }

    internal static class CodePromptWindow
    {
        public static Task<string> AskAsync(Window owner, string message)
        {
            return Dialogs.AskCodeAsync(owner, message);
        }
    }
}
