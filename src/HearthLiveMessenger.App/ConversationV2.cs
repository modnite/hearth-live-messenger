using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Diagnostics;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App
{
    /// <summary>The conversation window as drawn in the v2 boards: tool strip, sky band, bubbles, group pane, composer.</summary>
    public partial class ConversationWindow
    {
        private double _textSize = Math.Round(12.0 * LocalSettings.Current.TextScale / 100.0 * 2) / 2;
        private SkinPack Skin { get { return SkinPack.Current.WithAccent(LocalSettings.Current.Accent); } }

        /// <summary>The chosen skin, wallpaper and tile frame, applied to this window's own surfaces.</summary>
        private void ApplySkin()
        {
            var skin = Skin;
            var settings = LocalSettings.Current;
            var window = new SolidColorBrush(SkinPack.C(skin.Window, "#FFFFFF"));
            Root.Background = window;
            Background = window;
            var wall = settings.Wallpaper;
            Brush paper = window;
            if (!string.IsNullOrEmpty(wall) && wall != "sky" && wall != "none" && System.IO.File.Exists(wall))
            {
                try
                {
                    var image = new BitmapImage();
                    image.BeginInit(); image.CacheOption = BitmapCacheOption.OnLoad; image.UriSource = new Uri(wall); image.EndInit(); image.Freeze();
                    paper = new ImageBrush(image) { Stretch = Stretch.UniformToFill, Opacity = 0.35 };
                }
                catch (Exception) { }
            }
            else if (wall == "sky")
            {
                paper = new LinearGradientBrush(window.Color, skin.Sky(2), 90);
            }
            TranscriptBox.Background = paper;
            TranscriptBox.Foreground = new SolidColorBrush(SkinPack.C(skin.Text, "#333333"));
            ToolStrip.Background = new LinearGradientBrush(skin.Sky(0), Color.FromRgb((byte)(skin.Sky(0).R * 0.8), (byte)(skin.Sky(0).G * 0.8), (byte)(skin.Sky(0).B * 0.8)), 90);
            MemberPanel.Background = window;
            ComposerArea.Background = window;
            ComposerRing.Background = new SolidColorBrush(SkinPack.C(skin.TheirsBack, "#FFFFFF"));
            ComposerRing.BorderBrush = new SolidColorBrush(SkinPack.C(skin.TheirsEdge, "#CFE3EF"));
            Composer.Foreground = new SolidColorBrush(SkinPack.C(skin.TheirsText, "#333333"));
            BandTile.BorderThickness = settings.FramedTiles ? new Thickness(3) : new Thickness(0);
        }

        private int NameLeft { get { return _picturesHidden ? 28 : 116; } }

        private static BitmapSource Sky(int width, int height)
        {
            var skin = SkinPack.Current.WithAccent(LocalSettings.Current.Accent);
            var wash = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
            wash.GradientStops.Add(new GradientStop(skin.Sky(0), 0));
            wash.GradientStops.Add(new GradientStop(skin.Sky(1), 0.55));
            wash.GradientStops.Add(new GradientStop(skin.Sky(2), 1));
            var visual = new DrawingVisual();
            using (var dc = visual.RenderOpen()) dc.DrawRectangle(wash, null, new Rect(0, 0, width, height));
            var bitmap = new RenderTargetBitmap(width, height, 96, 96, PixelFormats.Pbgra32);
            bitmap.Render(visual);
            bitmap.Freeze();
            return bitmap;
        }

        private void UpdateBandArt()
        {
            if (!_room.IsDirect) return;
            var width = (int)Math.Round(BandCanvas.ActualWidth);
            var height = (int)Math.Round(BandCanvas.ActualHeight);
            if (width <= 0 || height <= 0 || width == _bandWidth) return;
            _bandWidth = width;
            var sky = Sky(width, height);
            BandImage.Source = sky;
            PeerName.BackdropSource = sky; PeerName.BackdropOriginY = 18;
            PeerStatus.BackdropSource = sky; PeerStatus.BackdropOriginY = 24;
            PeerMessage.BackdropSource = sky; PeerMessage.BackdropOriginY = 44;
            PeerLock.BackdropSource = sky; PeerLock.BackdropOriginY = 62;
            PositionStatus();
        }

        private void PositionStatus()
        {
            if (!_room.IsDirect) return;
            var left = NameLeft;
            PeerName.Margin = new Thickness(left, 18, 0, 0);
            PeerName.BackdropOriginX = left;
            var after = left + (PeerName.ActualWidth > 0 ? (int)Math.Ceiling(PeerName.ActualWidth) : 0) + 8;
            PeerStatus.Margin = new Thickness(after, 24, 0, 0);
            PeerStatus.BackdropOriginX = after;
            PeerMessage.Margin = new Thickness(left, 44, 0, 0);
            PeerMessage.BackdropOriginX = left;
            PeerMessage.Visibility = string.IsNullOrEmpty(PeerMessage.Text) ? Visibility.Collapsed : Visibility.Visible;
            PeerLock.Margin = new Thickness(left, string.IsNullOrEmpty(PeerMessage.Text) ? 44 : 62, 0, 0);
            PeerLock.BackdropOriginX = left;
            PeerLock.BackdropOriginY = string.IsNullOrEmpty(PeerMessage.Text) ? 44 : 62;
        }

        private void ApplyLayout()
        {
            if (!_room.IsDirect) return;
            PositionStatus();
            _bandWidth = -1;
            UpdateBandArt();
            if (_store != null) Render();
        }

        private void ApplyPeerSize() { }

        private void ApplyMySize() { }

        private void SetPicturesHidden(bool hidden)
        {
            _picturesHidden = hidden;
            BandTile.Visibility = hidden ? Visibility.Collapsed : Visibility.Visible;
            BandTile.BorderThickness = LocalSettings.Current.FramedTiles ? new Thickness(3) : new Thickness(0);
            BandAvatar.Visibility = BandTile.Visibility;
            ApplyLayout();
        }

        // ------------------------------------------------------------------ the tool strip

        private async void OnVideoClick(object sender, MouseButtonEventArgs e) { e.Handled = true; await StartCallAsync(true); }

        private async void OnCallClick(object sender, MouseButtonEventArgs e) { e.Handled = true; await StartCallAsync(false); }

        private async Task StartCallAsync(bool camera)
        {
            try
            {
                await _account.Session.Realtime.CallStartAsync(_room.Id).ConfigureAwait(true);
                var started = StartedCall;
                if (started != null) started(_room, _peerName, camera);
            }
            catch (Exception ex) { StatusLine.Text = "Could not start the call: " + ex.Message; }
        }

        private void OnPhotosClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            new MediaWindow(_account, _room) { Owner = this }.Show();
        }

        private async void OnPinsClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            var pins = _room.Pinned ?? new List<Message>();
            if (pins.Count == 0) { StatusLine.Text = "Nothing is pinned yet."; return; }
            var picked = ChoiceWindow.Pick(this, "Pins", "Unpin", pins.Select(p => MessageAuthor(p) + ": " + Truncate(p.Body, 60)).ToList(), false);
            if (picked == null || picked.Count == 0) return;
            try { _room.Pinned = await _account.Session.Api.TogglePinAsync(pins[picked[0]].Id).ConfigureAwait(true); UpdatePinsLink(); Render(); }
            catch (Exception ex) { StatusLine.Text = "Could not unpin: " + ex.Message; }
        }

        private void UpdatePinsLink()
        {
            var n = _room.Pinned == null ? 0 : _room.Pinned.Count;
            PinsLink.Text = n > 0 ? "Pins (" + n + ")" : "Pins";
        }

        private async void OnSearchClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            var ask = Prompt.Show(this, "Search this conversation", null, new Prompt.Item("Find", ""));
            if (ask == null || string.IsNullOrWhiteSpace(ask[0])) return;
            try
            {
                var hits = (await _account.Session.Api.SearchAsync(ask[0].Trim()).ConfigureAwait(true))
                    .Where(h => h.Message != null && (h.Room == null ? h.Message.RoomId == _room.Id : h.Room.Id == _room.Id)).ToList();
                if (hits.Count == 0) { StatusLine.Text = "No matches."; return; }
                ChoiceWindow.Pick(this, "Search results", "Close", hits.Select(h => MessageAuthor(h.Message) + ": " + Truncate(_account.Session.Readable(_room.Id, h.Message.Body), 70)).ToList(), false);
            }
            catch (Exception ex) { StatusLine.Text = "Search failed: " + ex.Message; }
        }

        private async void OnInviteClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            try
            {
                var code = await _account.Session.Api.CreateInviteAsync().ConfigureAwait(true);
                Prompt.Show(this, "Invite someone", null, new Prompt.Item("Invite code", code, false, true));
            }
            catch (Exception ex) { StatusLine.Text = "Could not make an invite: " + ex.Message; }
        }

        // ------------------------------------------------------------------ the composer

        private async void OnSendClick(object sender, MouseButtonEventArgs e) { e.Handled = true; await SendAsync(); Composer.Focus(); }

        private void OnReplyCancel(object sender, MouseButtonEventArgs e) { e.Handled = true; CancelReplyEdit(); }

        private void OnWinkClick(object sender, MouseButtonEventArgs e) { e.Handled = true; InsertEmoticon(";)"); }

        private void OnFontClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            var menu = new ContextMenu { PlacementTarget = sender as UIElement, Placement = System.Windows.Controls.Primitives.PlacementMode.Top };
            foreach (var size in new[] { Tuple.Create("Small", 11.0), Tuple.Create("Normal", 12.0), Tuple.Create("Large", 14.0) })
            {
                var item = new MenuItem { Header = size.Item1, IsCheckable = true, IsChecked = Math.Abs(_textSize - size.Item2) < 0.1 };
                var value = size.Item2;
                item.Click += (s, a) => { _textSize = value; Render(); };
                menu.Items.Add(item);
            }
            menu.IsOpen = true;
        }

        // ------------------------------------------------------------------ bubbles

        private string SenderName(Message message)
        {
            var user = message.User ?? (message.UserId == _selfId ? _account.Me : null);
            if (user != null) return Displayable(string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName);
            var member = (_room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m != null && m.Id == message.UserId);
            return member == null ? "System" : Displayable(string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
        }

        private static readonly Regex Mention = new Regex(@"@[\w.\-]+", RegexOptions.Compiled);

        private void AppendBubble(Message message, bool includeName)
        {
            if (message.IsSystemText)
            {
                AddSystemLine(message.Body);
                return;
            }
            var mine = message.UserId == _selfId;
            if ((includeName || !_room.IsDirect) && LocalSettings.Current.SaysLines)
            {
                TranscriptDoc.Blocks.Add(new Paragraph(new Run(mine ? "You say:" : SenderName(message) + " says:"))
                {
                    FontSize = 11,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x55, 0x6B, 0x7D)),
                    TextAlignment = mine ? TextAlignment.Right : TextAlignment.Left,
                    Margin = new Thickness(14, 6, 14, 1),
                    Tag = message,
                });
            }
            if (!string.IsNullOrEmpty(message.Body) || (message.ReplyTo != null && !message.ReplyTo.Deleted))
                TranscriptDoc.Blocks.Add(new BlockUIContainer(BuildBubble(message, mine)) { Margin = new Thickness(14, 1, 14, 1), Tag = message });
            AppendLinkCard(message, mine);
            AppendAttachmentBlocks(message, 14);
        }

        private static readonly Regex Link = new Regex(@"https?://[^\s<>""]+", RegexOptions.Compiled | RegexOptions.IgnoreCase);

        /// <summary>A page card under a message that holds a link. Never asked for in encrypted rooms: the server would see the link.</summary>
        private void AppendLinkCard(Message message, bool mine)
        {
            if (_room.Encrypted || string.IsNullOrEmpty(message.Body)) return;
            var found = Link.Match(message.Body);
            if (!found.Success) return;
            var url = found.Value.TrimEnd('.', ',', ')', ';');
            var title = new TextBlock { FontWeight = FontWeights.SemiBold, FontSize = 12, Foreground = new SolidColorBrush(Color.FromRgb(0x00, 0x66, 0xCC)), TextTrimming = TextTrimming.CharacterEllipsis };
            var site = new TextBlock { FontSize = 10.5, Foreground = new SolidColorBrush(Color.FromRgb(0x6D, 0x6D, 0x6D)) };
            var about = new TextBlock { FontSize = 11.5, TextWrapping = TextWrapping.Wrap, MaxHeight = 32, Foreground = new SolidColorBrush(Color.FromRgb(0x44, 0x44, 0x44)) };
            var stack = new StackPanel(); stack.Children.Add(site); stack.Children.Add(title); stack.Children.Add(about);
            var card = new Border
            {
                Visibility = Visibility.Collapsed, Child = stack, MaxWidth = 340, Padding = new Thickness(10, 6, 10, 6), Cursor = Cursors.Hand,
                Background = Brushes.White, BorderBrush = new SolidColorBrush(Color.FromRgb(0xCF, 0xE3, 0xEF)), BorderThickness = new Thickness(3, 1, 1, 1), CornerRadius = new CornerRadius(6),
                HorizontalAlignment = mine ? HorizontalAlignment.Right : HorizontalAlignment.Left, Tag = message,
            };
            card.MouseLeftButtonUp += (s, e) => { try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); } catch (Exception) { } };
            TranscriptDoc.Blocks.Add(new BlockUIContainer(card) { Margin = new Thickness(14, 1, 14, 1), Tag = message });
            _ = FillLinkCardAsync(url, card, title, site, about);
        }

        private async Task FillLinkCardAsync(string url, Border card, TextBlock title, TextBlock site, TextBlock about)
        {
            try
            {
                var preview = await _account.Session.Api.GetLinkPreviewAsync(url).ConfigureAwait(true);
                if (preview == null || string.IsNullOrWhiteSpace(preview.Title)) return;
                title.Text = preview.Title; site.Text = preview.SiteName ?? new Uri(url).Host; about.Text = preview.Description ?? string.Empty;
                about.Visibility = string.IsNullOrEmpty(about.Text) ? Visibility.Collapsed : Visibility.Visible;
                card.Visibility = Visibility.Visible;
            }
            catch (Exception) { }
        }

        private Border BuildBubble(Message message, bool mine)
        {
            var skin = Skin;
            var ink = mine ? SkinPack.C(skin.MineText, "#06324A") : SkinPack.C(skin.TheirsText, "#333333");
            var stack = new StackPanel();
            if (message.Forwarded)
                stack.Children.Add(new TextBlock { Text = "Forwarded", FontSize = 11, Foreground = new SolidColorBrush(Color.FromRgb(0x52, 0x68, 0x7A)), Margin = new Thickness(0, 0, 0, 2) });
            if (message.ReplyTo != null && !message.ReplyTo.Deleted)
            {
                stack.Children.Add(new Border
                {
                    BorderBrush = new SolidColorBrush(Color.FromRgb(0x49, 0xA9, 0xD6)), BorderThickness = new Thickness(3, 0, 0, 0), Padding = new Thickness(7, 0, 0, 0), Margin = new Thickness(0, 0, 0, 3),
                    Child = new TextBlock { Text = ReplyAuthor(message.ReplyTo) + ": " + Truncate(message.ReplyTo.Body, 70), FontSize = 12, Foreground = new SolidColorBrush(Color.FromRgb(0x52, 0x68, 0x7A)), TextTrimming = TextTrimming.CharacterEllipsis },
                });
            }

            var text = new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = _textSize, Foreground = new SolidColorBrush(ink) };
            var myHandle = _account.Me == null ? null : "@" + _account.Me.Username;
            foreach (var segment in EmoticonTable.Parse(message.Body ?? string.Empty))
            {
                if (!segment.IsEmoticon)
                {
                    var last = 0;
                    foreach (Match m in Mention.Matches(segment.Text))
                    {
                        if (m.Index > last) text.Inlines.Add(new Run(segment.Text.Substring(last, m.Index - last)));
                        var self = myHandle != null && string.Equals(m.Value, myHandle, StringComparison.OrdinalIgnoreCase);
                        text.Inlines.Add(new Run(self ? "@You" : m.Value) { FontWeight = FontWeights.SemiBold, Foreground = new SolidColorBrush(Color.FromRgb(0x00, 0x66, 0xCC)) });
                        last = m.Index + m.Length;
                    }
                    if (last < segment.Text.Length) text.Inlines.Add(new Run(segment.Text.Substring(last)));
                    continue;
                }
                var image = EmoticonPicker.Image(segment.Emoticon);
                if (image == null) { text.Inlines.Add(new Run(segment.Emoticon)); continue; }
                text.Inlines.Add(new InlineUIContainer(new Image { Source = image, Width = 20, Height = 20, Margin = new Thickness(1, 0, 1, 0) }) { BaselineAlignment = BaselineAlignment.Center });
            }
            if (message.IsEdited)
                text.Inlines.Add(new Run("  edited") { FontSize = 10, Foreground = new SolidColorBrush(Color.FromArgb(0xB0, ink.R, ink.G, ink.B)) });
            stack.Children.Add(text);

            if (message.Reactions != null && message.Reactions.Count > 0)
            {
                var chips = new WrapPanel { Margin = new Thickness(0, 3, 0, 0) };
                foreach (var group in message.Reactions.GroupBy(r => r.Emoji))
                {
                    var emoji = group.Key;
                    var chip = new Border
                    {
                        Background = new SolidColorBrush(Color.FromRgb(0xEA, 0xF5, 0xFB)), BorderBrush = new SolidColorBrush(Color.FromRgb(0xCF, 0xE3, 0xEF)), BorderThickness = new Thickness(1),
                        CornerRadius = new CornerRadius(9), Padding = new Thickness(6, 0, 6, 0), Margin = new Thickness(0, 0, 4, 0), Cursor = Cursors.Hand,
                        Child = new TextBlock { Text = emoji + " " + group.Count(), FontSize = 11, Foreground = new SolidColorBrush(Color.FromRgb(0x35, 0x5A, 0x88)) },
                    };
                    chip.MouseLeftButtonDown += async (s, a) =>
                    {
                        try { await _account.Session.Api.ToggleReactionAsync(message.Id, emoji).ConfigureAwait(true); } catch (Exception) { }
                    };
                    chips.Children.Add(chip);
                }
                stack.Children.Add(chips);
            }

            if (mine)
            {
                var read = (_room.Reads ?? new List<ReadState>()).Any(r => r.UserId != _selfId && r.LastReadAt >= message.CreatedAt);
                stack.Children.Add(new TextBlock
                {
                    Text = DateTimeOffset.FromUnixTimeMilliseconds(message.CreatedAt).LocalDateTime.ToString("h:mm") + (read ? " ✓✓" : " ✓"),
                    FontSize = 10.5, Opacity = 0.7, HorizontalAlignment = HorizontalAlignment.Right, Foreground = new SolidColorBrush(ink),
                });
            }

            Brush back;
            Brush edge;
            if (mine)
            {
                back = new LinearGradientBrush(SkinPack.C(skin.MineFrom, "#A6E0F7"), SkinPack.C(skin.MineTo, "#5DB6DF"), 90);
                edge = new SolidColorBrush(SkinPack.C(skin.MineEdge, "#4DA6D0"));
            }
            else
            {
                back = new SolidColorBrush(SkinPack.C(skin.TheirsBack, "#FFFFFF"));
                edge = new SolidColorBrush(SkinPack.C(skin.TheirsEdge, "#CFE3EF"));
            }
            var plain = !LocalSettings.Current.Bubbles;
            return new Border
            {
                Child = stack, Background = plain ? Brushes.Transparent : back, BorderBrush = edge, BorderThickness = plain ? new Thickness(0) : new Thickness(1),
                CornerRadius = plain ? new CornerRadius(0) : mine ? new CornerRadius(18, 18, 5, 18) : new CornerRadius(18, 18, 18, 5),
                Padding = new Thickness(13, 7, 13, 7), MaxWidth = 340,
                HorizontalAlignment = mine ? HorizontalAlignment.Right : HorizontalAlignment.Left, Tag = message,
            };
        }

        // ------------------------------------------------------------------ the message menu

        private MenuItem _reactMenu, _pinItem, _forwardItem;

        private void SetupTranscriptMenu()
        {
            var menu = new ContextMenu();
            var reply = new MenuItem { Header = "Reply" };
            reply.Click += (s, e) => BeginReply(_menuMessage);
            _reactMenu = new MenuItem { Header = "React" };
            foreach (var emoji in new[] { "\U0001F44D", "❤️", "\U0001F602", "\U0001F62E", "\U0001F622", "\U0001F64F" })
            {
                var chosen = emoji;
                var item = new MenuItem { Header = emoji };
                item.Click += async (s, e) =>
                {
                    try { if (_menuMessage != null) await _account.Session.Api.ToggleReactionAsync(_menuMessage.Id, chosen).ConfigureAwait(true); } catch (Exception) { }
                };
                _reactMenu.Items.Add(item);
            }
            _pinItem = new MenuItem { Header = "Pin" };
            _pinItem.Click += async (s, e) =>
            {
                if (_menuMessage == null) return;
                try { _room.Pinned = await _account.Session.Api.TogglePinAsync(_menuMessage.Id).ConfigureAwait(true); UpdatePinsLink(); Render(); } catch (Exception ex) { StatusLine.Text = "Could not pin: " + ex.Message; }
            };
            _forwardItem = new MenuItem { Header = "Forward..." };
            _forwardItem.Click += async (s, e) => await ForwardAsync(_menuMessage);
            var edit = new MenuItem { Header = "Edit" };
            edit.Click += (s, e) => BeginEdit(_menuMessage);
            var delete = new MenuItem { Header = "Delete" };
            delete.Click += async (s, e) => await DeleteMessageAsync(_menuMessage);
            var copy = new MenuItem { Header = "Copy" };
            copy.Click += (s, e) => CopyMessage();
            foreach (var item in new object[] { reply, _reactMenu, _pinItem, _forwardItem, new Separator(), edit, delete, new Separator(), copy }) menu.Items.Add(item);
            TranscriptBox.ContextMenu = menu;
            TranscriptBox.ContextMenuOpening += OnTranscriptMenuOpening;
        }

        private void OnTranscriptMenuOpening(object sender, ContextMenuEventArgs e)
        {
            _menuMessage = null;
            DependencyObject d = e.OriginalSource as DependencyObject;
            while (d != null && _menuMessage == null)
            {
                var fe = d as FrameworkElement;
                var fce = d as FrameworkContentElement;
                var tag = fe != null ? fe.Tag : fce != null ? fce.Tag : null;
                _menuMessage = tag as Message;
                if (_menuMessage != null) break;
                d = fe != null ? (VisualTreeHelper.GetParent(d) ?? fe.Parent) : fce != null ? fce.Parent : VisualTreeHelper.GetParent(d);
            }
            if (_menuMessage == null)
            {
                var pointer = TranscriptBox.GetPositionFromPoint(Mouse.GetPosition(TranscriptBox), true);
                if (pointer != null && pointer.Paragraph != null) _menuMessage = pointer.Paragraph.Tag as Message;
            }
            if (_menuMessage == null) { e.Handled = true; return; }

            var own = _menuMessage.UserId == _selfId && !_menuMessage.IsSystemText;
            var menu = TranscriptBox.ContextMenu;
            var visible = _menuMessage.IsSystemText ? Visibility.Collapsed : Visibility.Visible;
            ((MenuItem)menu.Items[0]).Visibility = visible;
            _reactMenu.Visibility = visible;
            _forwardItem.Visibility = visible;
            _pinItem.Visibility = visible;
            var pinned = _room.Pinned != null && _room.Pinned.Any(p => p.Id == _menuMessage.Id);
            _pinItem.Header = pinned ? "Unpin" : "Pin";
            ((MenuItem)menu.Items[5]).Visibility = own ? Visibility.Visible : Visibility.Collapsed;
            ((MenuItem)menu.Items[6]).Visibility = own ? Visibility.Visible : Visibility.Collapsed;
        }

        private async Task ForwardAsync(Message message)
        {
            if (message == null) return;
            try
            {
                var rooms = (await _account.Session.Api.GetRoomsAsync().ConfigureAwait(true)).Where(r => !r.Archived).ToList();
                var picked = ChoiceWindow.Pick(this, "Forward to", "Forward", rooms.Select(r => Displayable(r.Title(_selfId))).ToList(), false);
                if (picked == null || picked.Count == 0) return;
                await _account.Session.Api.ForwardMessageAsync(message.Id, rooms[picked[0]].Id).ConfigureAwait(true);
            }
            catch (Exception ex) { StatusLine.Text = "Could not forward: " + ex.Message; }
        }

        // ------------------------------------------------------------------ the » menu: mute, notify, block, archive

        private void OnPeerMenuClick(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;
            var menu = new ContextMenu { PlacementTarget = sender as UIElement, Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom };

            var mute = new MenuItem { Header = "Mute this chat" };
            foreach (var option in new[] { Tuple.Create("Off", -1L), Tuple.Create("1 hour", 3600000L), Tuple.Create("8 hours", 28800000L), Tuple.Create("a week", 604800000L), Tuple.Create("until I turn it off", 0L) })
            {
                var span = option.Item2;
                var item = new MenuItem { Header = option.Item1 };
                item.Click += async (s, a) =>
                {
                    try
                    {
                        var until = span < 0 ? (long?)null : span == 0 ? 0L : DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() + span;
                        var updated = await _account.Session.Api.SetRoomMutedAsync(_room.Id, until).ConfigureAwait(true);
                        _room.MutedUntil = updated == null ? until : updated.MutedUntil;
                    }
                    catch (Exception ex) { StatusLine.Text = "Could not change mute: " + ex.Message; }
                };
                mute.Items.Add(item);
            }
            menu.Items.Add(mute);

            var notify = new MenuItem { Header = "Notify me" };
            foreach (var option in new[] { Tuple.Create("All", "all"), Tuple.Create("Only when someone names me", "mentions"), Tuple.Create("Nothing", "none") })
            {
                var level = option.Item2;
                var item = new MenuItem { Header = option.Item1, IsCheckable = true, IsChecked = _room.EffectiveNotifyLevel == level };
                item.Click += async (s, a) =>
                {
                    try { await _account.Session.Api.SetRoomNotifyLevelAsync(_room.Id, level).ConfigureAwait(true); _room.NotifyLevel = level; }
                    catch (Exception ex) { StatusLine.Text = "Could not change notifications: " + ex.Message; }
                };
                notify.Items.Add(item);
            }
            menu.Items.Add(notify);

            if (_room.IsDirect)
            {
                var block = new MenuItem { Header = "Block contact" };
                block.Click += async (s, a) =>
                {
                    try { var peer = PeerMember(); if (peer != null) await _account.Session.Api.BlockAsync(peer.Id).ConfigureAwait(true); } catch (Exception) { }
                };
                menu.Items.Add(block);
            }
            var archive = new MenuItem { Header = "Archive this chat" };
            archive.Click += async (s, a) =>
            {
                try { await _account.Session.Api.ArchiveRoomAsync(_room.Id, true).ConfigureAwait(true); Close(); } catch (Exception ex) { StatusLine.Text = "Could not archive: " + ex.Message; }
            };
            menu.Items.Add(archive);
            menu.IsOpen = true;
        }

        // ------------------------------------------------------------------ the group pane

        private bool IsMaker { get { return _room.CreatedBy == _selfId; } }

        private FrameworkElement BuildGroupPane()
        {
            var column = new StackPanel { Margin = new Thickness(8, 8, 6, 6) };
            var scroll = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = column };
            var members = (_room.Members ?? new List<RoomMember>()).Where(m => m != null)
                .OrderBy(m => m.Id == _selfId ? 1 : 0).ThenBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase).ToList();

            if (_room.Encrypted)
                column.Children.Add(new TextBlock { Text = "\U0001F512 End-to-end encrypted", FontSize = 11, Foreground = new SolidColorBrush(Color.FromRgb(0x35, 0x5A, 0x88)), Margin = new Thickness(0, 0, 0, 8) });
            foreach (var member in members)
            {
                var m = member;
                var self = m.Id == _selfId;
                var status = m.Status ?? PresenceStatus.Offline;
                var rim = status == PresenceStatus.Online ? Color.FromRgb(0x4C, 0xC0, 0x4C) : status == PresenceStatus.Busy ? Color.FromRgb(0xD3, 0x33, 0x33)
                    : status == PresenceStatus.Away ? Color.FromRgb(0xE9, 0xA3, 0x1A) : Color.FromRgb(0xC5, 0xCC, 0xD2);
                var avatar = new Image { Stretch = Stretch.UniformToFill, Width = 24, Height = 24 };
                var tile = new Border
                {
                    Width = 30, Height = 30, BorderThickness = new Thickness(2), BorderBrush = new SolidColorBrush(rim), CornerRadius = new CornerRadius(6),
                    Background = new SolidColorBrush(Color.FromRgb(0x6C, 0x8E, 0xBF)), Child = avatar, ClipToBounds = true, VerticalAlignment = VerticalAlignment.Top, Margin = new Thickness(0, 0, 7, 0),
                };
                if (!string.IsNullOrEmpty(m.Avatar)) _ = LoadSmallAvatarAsync(avatar, m.Avatar);
                var name = (self ? "You" : Displayable(string.IsNullOrWhiteSpace(m.DisplayName) ? m.Username : m.DisplayName)) + (m.Id == _room.CreatedBy ? " · maker" : "");
                var text = new StackPanel();
                text.Children.Add(new TextBlock { Text = name, FontSize = 11.5, Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 92 });
                text.Children.Add(new TextBlock { Text = status == PresenceStatus.Online ? "Available" : status == PresenceStatus.Busy ? "Busy" : status == PresenceStatus.Away ? "Away" : "Offline", FontSize = 10.5, Foreground = new SolidColorBrush(Color.FromRgb(0x6D, 0x6D, 0x6D)) });
                var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 7), Background = Brushes.Transparent };
                row.Children.Add(tile);
                row.Children.Add(text);
                if (IsMaker && !self)
                {
                    var rowMenu = new ContextMenu();
                    var make = new MenuItem { Header = "Make maker" };
                    make.Click += async (s, a) => await RunRoomAsync(() => _account.Session.Api.SetRoomOwnerAsync(_room.Id, m.Id));
                    var remove = new MenuItem { Header = "Remove" };
                    remove.Click += async (s, a) => await RunRoomAsync(() => _account.Session.Api.RemoveMemberAsync(_room.Id, m.Id));
                    rowMenu.Items.Add(make); rowMenu.Items.Add(remove);
                    row.ContextMenu = rowMenu;
                }
                column.Children.Add(row);
            }

            column.Children.Add(PaneLink("+ Add people", false, async () => await AddPeopleAsync()));
            column.Children.Add(PaneLink("✎ Rename · topic", false, async () => await RenameAsync()));
            column.Children.Add(PaneLink("Group picture...", false, async () => await GroupPictureAsync()));
            column.Children.Add(PaneLink("Archive", false, async () => { try { await _account.Session.Api.ArchiveRoomAsync(_room.Id, true).ConfigureAwait(true); Close(); } catch (Exception ex) { StatusLine.Text = ex.Message; } }));
            column.Children.Add(PaneLink("Leave group", true, async () =>
            {
                if (!MessageDialog.Confirm(this, "Leave " + _peerName + "?", null, "Leave", "Cancel")) return;
                try { await _account.Session.Api.LeaveRoomAsync(_room.Id).ConfigureAwait(true); Close(); } catch (Exception ex) { StatusLine.Text = ex.Message; }
            }));
            return scroll;
        }

        private static TextBlock PaneLink(string text, bool danger, Func<Task> click)
        {
            var link = new TextBlock { Text = text, FontSize = 12, Margin = new Thickness(0, 4, 0, 4), Cursor = Cursors.Hand,
                Foreground = new SolidColorBrush(danger ? Color.FromRgb(0xC0, 0x35, 0x35) : Color.FromRgb(0x00, 0x5A, 0xB5)) };
            link.MouseLeftButtonDown += async (s, e) => { e.Handled = true; await click(); };
            return link;
        }

        private async Task RunRoomAsync(Func<Task<Room>> action)
        {
            try
            {
                var updated = await action().ConfigureAwait(true);
                if (updated != null) { _room.Members = updated.Members ?? _room.Members; _room.CreatedBy = updated.CreatedBy ?? _room.CreatedBy; _room.Name = updated.Name ?? _room.Name; _room.Topic = updated.Topic; _room.Avatar = updated.Avatar; }
                RebuildMemberPanel();
            }
            catch (Exception ex) { StatusLine.Text = "Could not change the group: " + ex.Message; }
        }

        private async Task AddPeopleAsync()
        {
            try
            {
                var api = _account.Session.Api;
                var list = await api.GetContactsAsync().ConfigureAwait(true);
                var users = (await api.GetUsersAsync().ConfigureAwait(true)).ToDictionary(u => u.Id);
                var inRoom = new HashSet<string>((_room.Members ?? new List<RoomMember>()).Select(m => m.Id));
                var candidates = (list.Contacts ?? new List<string>()).Where(id => !inRoom.Contains(id) && users.ContainsKey(id)).Select(id => users[id]).ToList();
                if (candidates.Count == 0) { StatusLine.Text = "Everyone in your contacts is already here."; return; }
                var picked = ChoiceWindow.Pick(this, "Add people", "Add", candidates.Select(u => Displayable(string.IsNullOrWhiteSpace(u.DisplayName) ? u.Username : u.DisplayName)).ToList(), true);
                if (picked == null || picked.Count == 0) return;
                var added = await api.AddMembersAsync(_room.Id, picked.Select(i => candidates[i].Id)).ConfigureAwait(true);
                if (added != null && added.Room != null) { _room.Members = added.Room.Members; RebuildMemberPanel(); }
            }
            catch (Exception ex) { StatusLine.Text = "Could not add people: " + ex.Message; }
        }

        private async Task RenameAsync()
        {
            var ask = Prompt.Show(this, "Rename group", null, new Prompt.Item("Name", _room.Name ?? ""), new Prompt.Item("Topic (optional)", _room.Topic ?? ""));
            if (ask == null || string.IsNullOrWhiteSpace(ask[0])) return;
            await RunRoomAsync(() => _account.Session.Api.UpdateRoomAsync(_room.Id, ask[0].Trim(), ask[1]));
            _peerName = Displayable(_room.Name); Title = _peerName;
        }

        private async Task GroupPictureAsync()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog { Title = "Group picture", Filter = "Pictures (*.png;*.jpg;*.jpeg;*.gif)|*.png;*.jpg;*.jpeg;*.gif" };
            if (dialog.ShowDialog(this) != true) return;
            try
            {
                using (var stream = System.IO.File.OpenRead(dialog.FileName))
                    await RunRoomAsync(() => _account.Session.Api.UploadRoomAvatarAsync(_room.Id, stream, System.IO.Path.GetFileName(dialog.FileName), MimeFor(dialog.FileName)));
            }
            catch (Exception ex) { StatusLine.Text = "Could not change the picture: " + ex.Message; }
        }
    }

    /// <summary>A plain list to pick from, in the board's palette.</summary>
    internal static class ChoiceWindow
    {
        public static List<int> Pick(Window owner, string title, string button, IList<string> labels, bool multiple)
        {
            var list = new ListBox { SelectionMode = multiple ? SelectionMode.Multiple : SelectionMode.Single, Margin = new Thickness(0, 0, 0, 10), BorderBrush = new SolidColorBrush(Color.FromRgb(0x8F, 0xB6, 0xCC)) };
            foreach (var label in labels) list.Items.Add(label);
            var ok = new Button { Content = button, Width = 80, Height = 24, IsDefault = true, Margin = new Thickness(0, 0, 8, 0) };
            var cancel = new Button { Content = "Cancel", Width = 72, Height = 24, IsCancel = true };
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
            buttons.Children.Add(ok); buttons.Children.Add(cancel);
            var panel = new DockPanel { Margin = new Thickness(14) };
            DockPanel.SetDock(buttons, Dock.Bottom);
            panel.Children.Add(buttons);
            panel.Children.Add(list);
            var window = new Window
            {
                Title = title, Owner = owner, Width = 380, Height = 360, WindowStartupLocation = WindowStartupLocation.CenterOwner, Content = panel,
                Background = new SolidColorBrush(Color.FromRgb(0xEE, 0xF6, 0xFB)), FontFamily = new FontFamily("Segoe UI"), FontSize = 12, ShowInTaskbar = false,
            };
            ok.Click += (s, e) => window.DialogResult = true;
            if (window.ShowDialog() != true) return null;
            return list.SelectedIndices().ToList();
        }

        private static IEnumerable<int> SelectedIndices(this ListBox list)
        {
            foreach (var item in list.SelectedItems) yield return list.Items.IndexOf(item);
        }
    }

    /// <summary>The Photos entry of the strip: every picture shared in the room.</summary>
    internal sealed class MediaWindow : Window
    {
        public MediaWindow(HearthAccount account, Room room)
        {
            Title = "Photos"; Width = 520; Height = 460; WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Background = new SolidColorBrush(Color.FromRgb(0xEE, 0xF6, 0xFB));
            var wrap = new WrapPanel { Margin = new Thickness(10) };
            Content = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, Content = wrap };
            Loaded += async (s, e) =>
            {
                try
                {
                    var items = await account.Session.Api.GetMediaAsync(room.Id).ConfigureAwait(true);
                    foreach (var item in items.Where(i => i.IsImage))
                    {
                        var image = new Image { Width = 112, Height = 112, Stretch = Stretch.UniformToFill, Margin = new Thickness(0) };
                        wrap.Children.Add(new Border { Margin = new Thickness(4), BorderThickness = new Thickness(2), BorderBrush = new SolidColorBrush(Color.FromRgb(0xCF, 0xE3, 0xEF)), CornerRadius = new CornerRadius(6), ClipToBounds = true, Child = image });
                        var captured = item;
                        try
                        {
                            var bytes = await account.Session.DownloadAttachmentAsync(room.Id, captured).ConfigureAwait(true);
                            if (bytes == null || bytes.Length == 0) continue;
                            var bitmap = new BitmapImage();
                            bitmap.BeginInit(); bitmap.CacheOption = BitmapCacheOption.OnLoad; bitmap.DecodePixelWidth = 224; bitmap.StreamSource = new System.IO.MemoryStream(bytes); bitmap.EndInit(); bitmap.Freeze();
                            image.Source = bitmap;
                        }
                        catch (Exception) { }
                    }
                }
                catch (Exception) { }
            };
        }
    }
}
