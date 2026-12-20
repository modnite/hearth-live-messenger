using System;
using Avalonia;
using Avalonia.Controls;
using HearthLiveMessenger.App.Hearth;

namespace HearthLiveMessenger.App
{
    /// <summary>The status menu under your name: a Hearth menu with each status's square, then Sign out.</summary>
    internal sealed class StatusMenu
    {
        private static readonly string[] Labels = { "Available", "Busy", "Away", "Appear offline" };
        private static readonly string[] Statuses =
        {
            Core.PresenceStatus.Online, Core.PresenceStatus.Busy, Core.PresenceStatus.Away, Core.PresenceStatus.Invisible,
        };

        private readonly ContextMenu _menu = new ContextMenu();

        public StatusMenu()
        {
            for (var i = 0; i < Labels.Length; i++)
            {
                var index = i;
                var item = new MenuItem { Header = Labels[i], Icon = HearthParts.PresenceSquare(Statuses[i]) };
                item.Click += (s, e) => PresenceChosen?.Invoke(Statuses[index]);
                _menu.Items.Add(item);
            }
            _menu.Items.Add(new Separator());
            var signOut = new MenuItem { Header = "Sign out" };
            signOut.Click += (s, e) => SignOutChosen?.Invoke();
            _menu.Items.Add(signOut);
        }

        public event Action<string> PresenceChosen;
        public event Action SignOutChosen;

        public void Open(Control anchor, Point offset)
        {
            _menu.PlacementTarget = anchor;
            _menu.Placement = PlacementMode.BottomEdgeAlignedLeft;
            _menu.HorizontalOffset = offset.X;
            _menu.VerticalOffset = offset.Y;
            _menu.Open(anchor);
        }
    }
}
