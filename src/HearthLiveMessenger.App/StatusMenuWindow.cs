using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The client's status dropdown, on its baked plate. Only the rows this client
    /// can act on are live: the four presence choices and "Sign out".
    /// </summary>
    internal sealed class StatusMenuWindow : Window
    {
        private static readonly string[] Labels = { "Available", "Busy", "Away", "Appear offline" };
        private static readonly string[] Statuses =
        {
            Core.PresenceStatus.Online,
            Core.PresenceStatus.Busy,
            Core.PresenceStatus.Away,
            Core.PresenceStatus.Invisible,
        };

        // Ink tops measured from the capture; rows are 18-19 px apart.
        private static readonly double[] InkTops = { 5, 23, 42, 59 };

        private bool _closed;

        public StatusMenuWindow()
        {
            WindowStyle = WindowStyle.None;
            ResizeMode = ResizeMode.NoResize;
            ShowInTaskbar = false;
            SizeToContent = SizeToContent.WidthAndHeight;
            WindowStartupLocation = WindowStartupLocation.Manual;
            AllowsTransparency = false;
            Background = Brushes.White;

            var canvas = new Canvas { Width = 282, Height = 108 };
            var plate = AppImages.Load("Assets/status-menu.png");
            if (plate != null)
            {
                canvas.Children.Add(new Image
                {
                    Source = plate,
                    Width = 282,
                    Height = 108,
                    Stretch = Stretch.None,
                });
            }

            for (var i = 0; i < Labels.Length; i++)
            {
                var label = new GdiText
                {
                    Text = Labels[i],
                    FontSize = 12,
                    Foreground = Color.FromRgb(0x33, 0x33, 0x33),
                    Background = Color.FromRgb(0xF2, 0xF4, 0xF6),
                };
                Canvas.SetLeft(label, 29);
                Canvas.SetTop(label, InkTops[i]);
                canvas.Children.Add(label);
            }

            canvas.Children.Add(new GdiText
            {
                Text = "Sign out from here (" + Environment.MachineName + ")",
                FontSize = 12,
                Foreground = Color.FromRgb(0x33, 0x33, 0x33),
                Background = Color.FromRgb(0xF2, 0xF4, 0xF6),
            });
            Canvas.SetLeft(canvas.Children[canvas.Children.Count - 1], 29);
            Canvas.SetTop(canvas.Children[canvas.Children.Count - 1], 86);

            // Hit areas, 18-20 px tall, over each row.
            AddHit(canvas, 2, 22, 0);
            AddHit(canvas, 2, 22, 1);
            AddHit(canvas, 2, 22, 2);
            AddHit(canvas, 2, 22, 3);
            AddHit(canvas, 2, 26, 4);

            Content = canvas;
            Deactivated += (s, e) => CloseOnce();
        }

        public event Action<string> PresenceChosen;
        public event Action SignOutChosen;

        private void AddHit(Canvas canvas, double left, double top, int index)
        {
            var hit = new Rectangle
            {
                Width = 276,
                Height = top,
                Fill = Brushes.Transparent,
                Cursor = Cursors.Hand,
            };
            hit.MouseLeftButtonUp += (s, e) =>
            {
                e.Handled = true;
                if (index < Statuses.Length) PresenceChosen?.Invoke(Statuses[index]);
                else SignOutChosen?.Invoke();
                CloseOnce();
            };

            // Rows are laid out by stacking: the first four are 22 px apart from
            // y=2, the sign-out row starts at 82.
            var y = index < 4 ? 2 + index * 19.5 : 82.0;
            Canvas.SetLeft(hit, left);
            Canvas.SetTop(hit, y);
            canvas.Children.Add(hit);
        }

        /// <summary>Close once: the deactivate path and the row click race.</summary>
        private void CloseOnce()
        {
            if (_closed) return;
            _closed = true;
            try { Close(); } catch (InvalidOperationException) { }
        }
    }
}
