using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace HearthLiveMessenger.App
{
    /// <summary>The status dropdown of the design: four presence choices with their coloured squares, then Sign out.</summary>
    internal sealed class StatusMenuWindow : Window
    {
        private static readonly string[] Labels = { "Available", "Busy", "Away", "Appear offline" };
        private static readonly string[] Statuses = { Core.PresenceStatus.Online, Core.PresenceStatus.Busy, Core.PresenceStatus.Away, Core.PresenceStatus.Invisible };
        private static readonly string[] Colours = { "#3FB53F", "#D33333", "#E9A31A", "#9A9A9A" };

        private bool _closed;

        public StatusMenuWindow(string current = null)
        {
            WindowStyle = WindowStyle.None;
            ResizeMode = ResizeMode.NoResize;
            ShowInTaskbar = false;
            SizeToContent = SizeToContent.WidthAndHeight;
            WindowStartupLocation = WindowStartupLocation.Manual;
            Background = Brushes.White;
            FontFamily = new FontFamily("Segoe UI");
            FontSize = 12;

            var list = new StackPanel { Width = 220, Margin = new Thickness(4) };
            for (var i = 0; i < Labels.Length; i++)
            {
                var status = Statuses[i];
                var row = new StackPanel { Orientation = Orientation.Horizontal, Height = 24, Background = Brushes.Transparent, Cursor = Cursors.Hand };
                row.Children.Add(new System.Windows.Shapes.Rectangle { Width = 10, Height = 10, RadiusX = 2, RadiusY = 2, Margin = new Thickness(12, 0, 10, 0), Fill = (Brush)new BrushConverter().ConvertFromString(Colours[i]), VerticalAlignment = VerticalAlignment.Center });
                row.Children.Add(new TextBlock { Text = Labels[i] + (status == current ? "  ✓" : ""), VerticalAlignment = VerticalAlignment.Center, Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)) });
                Hover(row);
                row.MouseLeftButtonUp += (s, e) => { e.Handled = true; var h = PresenceChosen; if (h != null) h(status); CloseOnce(); };
                list.Children.Add(row);
            }
            list.Children.Add(new Separator { Margin = new Thickness(0, 3, 0, 3), Background = new SolidColorBrush(Color.FromRgb(0xD8, 0xE8, 0xF0)) });
            var signOut = new StackPanel { Orientation = Orientation.Horizontal, Height = 24, Background = Brushes.Transparent, Cursor = Cursors.Hand };
            signOut.Children.Add(new TextBlock { Text = "Sign out from here", Margin = new Thickness(32, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)) });
            Hover(signOut);
            signOut.MouseLeftButtonUp += (s, e) => { e.Handled = true; var h = SignOutChosen; if (h != null) h(); CloseOnce(); };
            list.Children.Add(signOut);

            Content = new Border { BorderBrush = new SolidColorBrush(Color.FromRgb(0x9B, 0xB7, 0xC7)), BorderThickness = new Thickness(1), Child = list };
            Deactivated += (s, e) => CloseOnce();
        }

        public event Action<string> PresenceChosen;
        public event Action SignOutChosen;

        private static void Hover(Panel row)
        {
            row.MouseEnter += (s, e) => row.Background = new LinearGradientBrush(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90);
            row.MouseLeave += (s, e) => row.Background = Brushes.Transparent;
        }

        private void CloseOnce()
        {
            if (_closed) return;
            _closed = true;
            try { Close(); } catch (InvalidOperationException) { }
        }
    }
}
