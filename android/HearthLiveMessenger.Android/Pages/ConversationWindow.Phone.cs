using System;
using System.Linq;
using Avalonia;
using Avalonia.Controls;

namespace HearthLiveMessenger.App
{
    // Phone-only setup for the shared conversation code (Linux ConversationWindow.axaml.cs).
    public partial class ConversationWindow : IPhonePage
    {
        // The composer runs the full width with even margins, leaving room on the right
        // for the Send button a phone needs (the desktop sends with Enter).
        private const int PhoneInputLeft = 10;
        private const int PhoneInputRight = 10;
        private const int SendWidth = 52;

        /// <summary>
        /// A phone is too narrow for the two 146 px picture tiles beside the transcript,
        /// so conversations open the way the client looks with "Hide display pictures":
        /// the compact sky band and the input across the full width. The band's menu
        /// still shows the pictures again.
        /// </summary>
        void IPhonePage.OnPhoneOpening()
        {
            SendButton.Tapped += async (s, e) =>
            {
                e.Handled = true;
                await SendAsync();
            };
            if (_room == null) return;
            if (_room.IsDirect)
            {
                SetPicturesHidden(true);
                return;
            }

            // Groups: the member list moves off the transcript's left edge into the compact
            // sky band (group name, member count and names; tap it for the full list). The
            // composer and toolbar take the compact positions.
            MemberPanel.IsVisible = false;
            ShowGroupBand();
            MyTileHost.IsVisible = false;
            MyChrome.IsVisible = false;
            _senderIndent = 29;
            _bulletIndent = 36;
            TypingLine.Margin = new Thickness(_bulletIndent, 0, 8, 4);
            PlaceComposer(PhoneInputLeft);
        }

        private void ShowGroupBand()
        {
            BandCanvas.IsVisible = true;
            SetBandHeight(79);
            BandImage.IsVisible = false;
            CompactImage.IsVisible = true;
            BandAvatarClip.IsVisible = false;
            PeerFrameLarge.IsVisible = false;
            PeerFrameSmall.IsVisible = false;
            PeerChevronSmall.IsVisible = false;
            PeerMenuHit.IsVisible = false;
            PeerName.Margin = new Thickness(28, 21, 0, 0);
            PeerName.MaxInkWidth = 200;
            PeerMessage.Margin = new Thickness(28, 42, 0, 0);
            PeerMessage.MaxInkWidth = 270;
            UpdateGroupBand();
            PeerName.GetObservable(BoundsProperty).Subscribe(new BoundsWatcher(this));
            BandCanvas.Tapped += (s, e) => { e.Handled = true; ShowMemberMenu(); };
        }

        /// <summary>"3 members" beside the name, the others' names under it.</summary>
        private void UpdateGroupBand()
        {
            if (_room == null || _room.IsDirect) return;
            var members = (_room.Members ?? new System.Collections.Generic.List<Core.RoomMember>()).Where(m => m != null).ToList();
            PeerStatus.Text = "(" + members.Count + (members.Count == 1 ? " member)" : " members)");
            PeerMessage.Text = string.Join(", ", members.Where(m => m.Id != _selfId).Select(MemberName));
            PeerStatus.Margin = new Thickness(28 + System.Math.Ceiling(PeerName.Bounds.Width) + 6, 25, 0, 0);
        }

        partial void OnGroupMembersShown() => UpdateGroupBand();

        private static string MemberName(Core.HearthUser user) =>
            MainWindow.Displayable(string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName);

        private void ShowMemberMenu()
        {
            var menu = new ContextMenu { Placement = Avalonia.Controls.PlacementMode.Bottom };
            foreach (var member in (_room.Members ?? new System.Collections.Generic.List<Core.RoomMember>()).Where(m => m != null))
            {
                var status = member.Status ?? Core.PresenceStatus.Offline;
                var name = member.Id == _selfId ? MemberName(member) + " (you)" : MemberName(member) + "  " + StatusText(status);
                menu.Items.Add(new MenuItem { Header = name, Icon = StatusIcon(status) });
            }
            menu.Open(BandCanvas);
        }

        /// <summary>The presence square, cut from the status menu plate (rows: online, busy, away, offline).</summary>
        private static Control StatusIcon(string status)
        {
            var plate = Rendering.AppImages.Load("Assets/status-menu.png");
            if (plate == null) return null;
            var row = status == Core.PresenceStatus.Online ? 0
                : status == Core.PresenceStatus.Busy ? 1
                : status == Core.PresenceStatus.Away ? 2 : 3;
            return new Image
            {
                Source = new Avalonia.Media.Imaging.CroppedBitmap(plate, new PixelRect(7, 6 + row * 18, 12, 12)),
                Width = 12,
                Height = 12,
            };
        }

        private sealed class BoundsWatcher : System.IObserver<Rect>
        {
            private readonly ConversationWindow _owner;
            public BoundsWatcher(ConversationWindow owner) { _owner = owner; }
            public void OnNext(Rect value) => _owner.UpdateGroupBand();
            public void OnError(System.Exception error) { }
            public void OnCompleted() { }
        }

        partial void OnLayoutApplied()
        {
            // With the pictures shown again the composer keeps the client's place beside my tile.
            PlaceComposer(_picturesHidden ? PhoneInputLeft : InputLeft);
        }

        private void PlaceComposer(int left)
        {
            var right = PhoneInputRight + SendWidth + 6;
            ComposerRing.Margin = new Thickness(left, 4, right, 0);
            ComposerShadow.Margin = new Thickness(left, 0, right, 0);
            SendButton.Margin = new Thickness(0, 4, PhoneInputRight, 0);
            SendButton.Width = SendWidth;
            ToolbarImage.Margin = new Thickness(left - 1, 31, 0, 0);
            ToolbarBack.Margin = new Thickness(left + 274, 31, PhoneInputRight, 0);
            Canvas.SetLeft(EmoticonHit, 180 + left - 178);
            Canvas.SetLeft(NudgeHit, 250 + left - 178);
            Canvas.SetLeft(AttachHit, 370 + left - 178);
        }
    }
}
