using System;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>Small modal dialogs drawn in the client's sheet colours.</summary>
    internal static class Dialogs
    {
        public static readonly IBrush SheetBrush = new SolidColorBrush(Color.FromRgb(0xEA, 0xF4, 0xFA));

        public static Window NewSheet(string title, double width, double height)
        {
            return new Window
            {
                Title = title,
                Width = width,
                Height = height,
                CanResize = false,
                ShowInTaskbar = false,
                WindowStartupLocation = WindowStartupLocation.CenterOwner,
                Background = SheetBrush,
#if !ANDROID
                Icon = new WindowIcon(AppImages.Open("Assets/app.ico")),
#endif
            };
        }

        public static Button NewButton(string text, double width, bool isDefault = false, bool isCancel = false)
        {
            var button = new Button
            {
                Content = text,
#if ANDROID
                // Finger-sized on the phone.
                Width = Math.Max(width, 76),
                Height = 32,
#else
                Width = width,
                Height = 23,
#endif
                IsDefault = isDefault,
                IsCancel = isCancel,
                Padding = new Thickness(0),
            };
            if (isDefault) button.Classes.Add("default");
            return button;
        }

        /// <summary>Two-step verification prompt. Returns null when cancelled.</summary>
        public static async Task<string> AskCodeAsync(Window owner, string message)
        {
            var window = NewSheet("Hearth Live Messenger", 360, 150);
            window.Background = new SolidColorBrush(Color.FromRgb(0xF2, 0xF7, 0xFA));

            var panel = new StackPanel { Margin = new Thickness(14) };
            panel.Children.Add(new TextBlock
            {
                Text = string.IsNullOrWhiteSpace(message) ? "Enter the two-step verification code for your account." : message,
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 8),
            });
#if ANDROID
            // On the phone every field is a native Android one (Mobile/NativeTextBox).
            var code = new HearthLiveMessenger.App.Mobile.NativeTextBox { Kind = HearthLiveMessenger.App.Mobile.NativeFieldKind.Text, Width = 120, Height = 24, MaxLength = 12, HorizontalAlignment = HorizontalAlignment.Left };
#else
            var code = new TextBox { Width = 120, Height = 24, MaxLength = 12, HorizontalAlignment = HorizontalAlignment.Left };
#endif
            code.Classes.Add("wlm");
            panel.Children.Add(code);

            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 12, 0, 0) };
            var ok = NewButton("OK", 72, isDefault: true);
            ok.Margin = new Thickness(0, 0, 6, 0);
            var cancel = NewButton("Cancel", 72, isCancel: true);
            buttons.Children.Add(ok);
            buttons.Children.Add(cancel);
            panel.Children.Add(buttons);
            window.Content = panel;

            string result = null;
            ok.Click += (s, e) => { result = code.Text; window.Close(); };
            cancel.Click += (s, e) => window.Close();
            window.Opened += (s, e) => code.Focus();
            await window.ShowDialog(owner);
            return result;
        }

        /// <summary>Yes/No question; true for Yes.</summary>
        public static async Task<bool> ConfirmAsync(Window owner, string title, string question)
        {
            var window = NewSheet(title, 320, 110);
            window.Background = Brushes.White;
            var grid = new Grid { RowDefinitions = new RowDefinitions("*,40") };
            grid.Children.Add(new TextBlock
            {
                Text = question,
                Margin = new Thickness(16, 18, 16, 0),
                TextWrapping = TextWrapping.Wrap,
            });
            var footer = new Border { Background = new SolidColorBrush(Color.FromRgb(0xF0, 0xF0, 0xF0)) };
            Grid.SetRow(footer, 1);
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 10, 0) };
            var yes = NewButton("Yes", 72, isDefault: true);
            yes.Margin = new Thickness(0, 0, 6, 0);
            var no = NewButton("No", 72, isCancel: true);
            buttons.Children.Add(yes);
            buttons.Children.Add(no);
            footer.Child = buttons;
            grid.Children.Add(footer);
            window.Content = grid;

            var answer = false;
            yes.Click += (s, e) => { answer = true; window.Close(); };
            no.Click += (s, e) => window.Close();
            await window.ShowDialog(owner);
            return answer;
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
