using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Shapes;
using Avalonia.Input;
using Avalonia.Media;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The client's status dropdown on its baked plate: the four presence rows and
    /// "Sign out", shown as a light-dismiss popup under the name.
    /// </summary>
    internal sealed class StatusMenu
    {
        private static readonly string[] Labels = { "Available", "Busy", "Away", "Appear offline" };
        private static readonly string[] Statuses =
        {
            Core.PresenceStatus.Online, Core.PresenceStatus.Busy, Core.PresenceStatus.Away, Core.PresenceStatus.Invisible,
        };
        private static readonly double[] InkTops = { 5, 23, 42, 59 };

        private readonly Popup _popup;

#if ANDROID
        private ContextMenu _menu;

        /// <summary>
        /// On a phone the 282x108 plate is far too small to tap (rows under 20 dp): the same
        /// choices go in a touch-sized menu, each with its icon cut from the plate.
        /// </summary>
        private void BuildTouchMenu(Avalonia.Media.Imaging.Bitmap plate)
        {
            _menu = new ContextMenu();
            for (var i = 0; i < Labels.Length; i++)
            {
                var index = i;
                var item = new MenuItem { Header = Labels[i] };
                if (plate != null)
                {
                    item.Icon = new Image
                    {
                        Source = new Avalonia.Media.Imaging.CroppedBitmap(plate, new PixelRect(7, 6 + i * 18, 12, 12)),
                        Width = 12,
                        Height = 12,
                    };
                }
                item.Click += (s, e) => PresenceChosen?.Invoke(Statuses[index]);
                _menu.Items.Add(item);
            }
            _menu.Items.Add(new Separator());
            var signOut = new MenuItem { Header = "Sign out" };
            signOut.Click += (s, e) => SignOutChosen?.Invoke();
            _menu.Items.Add(signOut);
        }
#endif

        public StatusMenu()
        {
            var canvas = new Canvas { Width = 282, Height = 108, Background = Brushes.White };
            var plate = AppImages.Load("Assets/status-menu.png");
#if ANDROID
            BuildTouchMenu(plate as Avalonia.Media.Imaging.Bitmap);
#endif
            if (plate != null)
            {
                canvas.Children.Add(new Image { Source = plate, Width = 282, Height = 108, Stretch = Stretch.None });
            }

            for (var i = 0; i < Labels.Length; i++)
            {
                AddHit(canvas, i, 2 + i * 19.5, 19.5);
                var label = new WlmText { Text = Labels[i], FontSize = 12, IsHitTestVisible = false };
                Canvas.SetLeft(label, 29);
                Canvas.SetTop(label, InkTops[i]);
                canvas.Children.Add(label);
            }

            AddHit(canvas, 4, 82, 24);
            var signOut = new WlmText
            {
                Text = "Sign out from here (" + Environment.MachineName + ")",
                FontSize = 12,
                IsHitTestVisible = false,
            };
            Canvas.SetLeft(signOut, 29);
            Canvas.SetTop(signOut, 86);
            canvas.Children.Add(signOut);

            _popup = new Popup
            {
                Child = new Border { Child = canvas, BoxShadow = BoxShadows.Parse("2 2 4 0 #40000000") },
                IsLightDismissEnabled = true,
                Placement = PlacementMode.Bottom,
            };
        }

        public event Action<string> PresenceChosen;
        public event Action SignOutChosen;

        private void AddHit(Canvas canvas, int index, double top, double height)
        {
            var hit = new Rectangle
            {
                Width = 276,
                Height = height,
                Fill = Brushes.Transparent,
                Cursor = new Cursor(StandardCursorType.Hand),
            };
            hit.PointerEntered += (s, e) => hit.Fill = new SolidColorBrush(Color.FromArgb(0x40, 0x80, 0xC8, 0xF0));
            hit.PointerExited += (s, e) => hit.Fill = Brushes.Transparent;
            hit.PointerReleased += (s, e) =>
            {
                e.Handled = true;
                _popup.IsOpen = false;
                if (index < Statuses.Length) PresenceChosen?.Invoke(Statuses[index]);
                else SignOutChosen?.Invoke();
            };
            Canvas.SetLeft(hit, 2);
            Canvas.SetTop(hit, top);
            canvas.Children.Add(hit);
        }

        public void Open(Control anchor, Point offset)
        {
#if ANDROID
            _menu.Open(anchor);
            return;
#endif
            // The popup needs a place in the logical tree. On a phone, popups are drawn in the
            // window's overlay layer, and one with no logical parent is never styled or laid
            // out there: it opens at 0x0, invisible, while its light-dismiss layer eats taps.
            if (_popup.Parent == null && anchor.Parent is Panel panel)
            {
                panel.Children.Add(_popup);
                _popup.Closed += (s, e) => Avalonia.Threading.Dispatcher.UIThread.Post(() => panel.Children.Remove(_popup));
            }
            _popup.PlacementTarget = anchor;
            _popup.HorizontalOffset = offset.X;
            _popup.VerticalOffset = offset.Y;
            _popup.IsOpen = true;
        }
    }
}
