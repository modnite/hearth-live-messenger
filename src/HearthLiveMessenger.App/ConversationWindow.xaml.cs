using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using HearthLiveMessenger.App.Rendering;
using System.Windows.Media;
using HearthLiveMessenger.Core;
using HearthLiveMessenger.App.Infrastructure;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One conversation. The client opens a separate window per chat; the layout
    /// follows the measured IM window regions (header band, transcript, composer),
    /// with the chrome art pass still to come.
    /// </summary>
    public partial class ConversationWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _peerName;
        private readonly string _selfId;
        private MessageStore _store;
        private readonly HashSet<string> _shown = new HashSet<string>(StringComparer.Ordinal);
        private CancellationTokenSource _typingDelay;
        private bool _closing;
        private bool _picturesHidden;
        private bool _peerSmall;
        private bool _mySmall;
        private int _senderIndent = 182;
        private int _bulletIndent = 199;
        private string _lastSender;
        private System.Drawing.Bitmap _rightSource;
        private System.Drawing.Bitmap _compactSource;
        private int _bandWidth = -1;
        private const double DocInset = 14;
        private Message _menuMessage;
        private Message _replyTo;
        private Message _editing;
        private string _typingText;
        private readonly System.Windows.Threading.DispatcherTimer _typingTimer;

        public ConversationWindow(HearthAccount account, Room room, string peerName)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (room == null) throw new ArgumentNullException("room");

            InitializeComponent();

            // Every status and error goes through StatusLine.Text; style the note to
            // match whatever was written there.
            System.ComponentModel.DependencyPropertyDescriptor
                .FromProperty(TextBlock.TextProperty, typeof(TextBlock))
                .AddValueChanged(StatusLine, (s, e) => UpdateStatusNote());

            _typingTimer = new System.Windows.Threading.DispatcherTimer
            {
                Interval = TimeSpan.FromSeconds(6),
            };
            _typingTimer.Tick += (s, e) =>
            {
                _typingTimer.Stop();
                _typingText = null;
                UpdateHint();
            };
            SetupTranscriptMenu();

            _account = account;
            _room = room;
            _peerName = string.IsNullOrWhiteSpace(peerName) ? "Conversation" : Displayable(peerName);
            _selfId = account.Me == null ? null : account.Me.Id;

            // The client opens group chats in the larger window and keeps the sky
            // band for one-to-one chats only.
            if (!room.IsDirect)
            {
                Width = 528;
                Height = 519;
                BandCanvas.Visibility = Visibility.Collapsed;
                BandRow.Height = new GridLength(0);
                MemberPanel.Visibility = Visibility.Visible;
                _senderIndent = 200;
                _bulletIndent = 212;
            }

            Title = _peerName;
            PeerName.Text = _peerName;
            UpdatePeerStatus();

            Loaded += async (s, e) =>
            {
                Activate();
                Composer.Focus();
                LoadBandSources();
                BandCanvas.SizeChanged += (sender, args) => UpdateBandArt();
                PeerName.SizeChanged += (sender, args) => PositionStatus();

                if (room.IsDirect)
                {
                    ApplyLayout();
                    UpdateBandArt();
                }

                // Harness hook: shows the typing line without a second client.
                var previewTyping = Environment.GetEnvironmentVariable("HLM_PREVIEW_TYPING");
                if (!string.IsNullOrEmpty(previewTyping))
                {
                    _typingText = previewTyping;
                    _typingTimer.Stop();
                    _typingTimer.Start();
                    UpdateHint();
                }
                var avatars = LoadAvatarsAsync();
                await OpenAsync();
                await avatars;
            };
            Closing += OnClosing;
            System.Windows.DataObject.AddPastingHandler(Composer, OnComposerPasting);
            Composer.PreviewKeyDown += OnComposerPreviewKeyDown;
            Deactivated += (s, e) => { CloseEmoticonPicker(); CloseStickerPicker(); };
            // Esc closes the open emoticon picker first, as in the client (then cancels a reply/edit).
            PreviewKeyDown += (s, e) =>
            {
                if (e.Key != System.Windows.Input.Key.Escape) return;
                if (_emoticonPopup == null || !_emoticonPopup.IsOpen) return;
                _emoticonPopup.IsOpen = false;
                e.Handled = true;
            };
            PreviewKeyDown += (s, e) =>
            {
                if (e.Key != System.Windows.Input.Key.Escape || _stickerPopup == null || !_stickerPopup.IsOpen) return;
                _stickerPopup.IsOpen = false;
                e.Handled = true;
            };
            PreviewMouseDown += (s, e) =>
            {
                if (_stickerPopup == null || !_stickerPopup.IsOpen) return;
                if (ReferenceEquals(e.OriginalSource, StickerHit)) return;
                _stickerPopup.IsOpen = false;
            };
            PreviewMouseDown += (s, e) =>
            {
                if (_emoticonPopup == null || !_emoticonPopup.IsOpen) return;
                if (ReferenceEquals(e.OriginalSource, _emoticonAnchor)) return;
                _emoticonPopup.IsOpen = false;
            };

            Composer.TextChanged += OnComposerChanged;
            Composer.KeyDown += OnComposerKeyDown;
            Composer.Focus();
        }

        public Room Room { get { return _room; } }

        private async Task OpenAsync()
        {
            try
            {
                _store = await _account.Session.OpenRoomAsync(_room.Id);
                Subscribe();
                Render();
                ScrollToEnd();

                if (!string.IsNullOrEmpty(AttachOnOpen))
                {
                    var path = AttachOnOpen;
                    AttachOnOpen = null;
                    await SendFileAsync(path);
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not open this conversation: " + ex.Message;
                try
                {
                    System.IO.File.AppendAllText(
                        System.IO.Path.Combine(System.IO.Path.GetTempPath(), "hlm-errors.log"),
                        DateTime.Now.ToString("s") + " open conversation: " + ex + Environment.NewLine);
                }
                catch (Exception) { }
            }
        }

        /// <summary>Display pictures come from the server as /api/avatars files.</summary>
        private async Task LoadAvatarsAsync()
        {
            var peer = PeerMember();
            await SetAvatarAsync(BandAvatar, peer == null ? null : peer.Avatar);
            await SetAvatarAsync(MyAvatar, _account.Me == null ? null : _account.Me.Avatar);
        }

        private async Task SetAvatarAsync(System.Windows.Controls.Image target, string path)
        {
            if (target == null || string.IsNullOrEmpty(path)) return;
            try
            {
                var bitmap = await AvatarCache.GetAsync(_account.Session.Api, path).ConfigureAwait(true);
                if (bitmap != null) target.Source = bitmap;
            }
            catch (Exception ex)
            {
                Log("avatar " + path + ": " + ex.Message);
            }
        }

        private void Subscribe()
        {
            var session = _account.Session;
            session.MessageAdded += OnMessageAdded;
            session.MessageUpdated += OnMessageUpdated;
            session.MessageRemoved += OnMessageRemoved;
            session.TypingChanged += OnTypingChanged;
            session.ConnectionChanged += OnConnectionChanged;
            session.Nudged += OnNudged;
        }

        private void Unsubscribe()
        {
            var session = _account.Session;
            session.MessageAdded -= OnMessageAdded;
            session.MessageUpdated -= OnMessageUpdated;
            session.MessageRemoved -= OnMessageRemoved;
            session.TypingChanged -= OnTypingChanged;
            session.ConnectionChanged -= OnConnectionChanged;
            session.Nudged -= OnNudged;
        }

        // ---------------------------------------------------------------- transcript

        private void OnPeerMenuClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            var menu = new ContextMenu { PlacementTarget = sender as UIElement,
                Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom };

            var block = new MenuItem { Header = "Block contact" };
            block.Click += async (s, args) =>
            {
                try
                {
                    var peer = PeerMember();
                    if (peer != null) await _account.Session.Api.BlockAsync(peer.Id).ConfigureAwait(true);
                }
                catch (Exception) { }
            };
            menu.Items.Add(block);

            menu.Items.Add(BuildSizeMenu(_peerSmall, small =>
            {
                _peerSmall = small;
                ApplyLayout();
                ApplyPeerSize();
            }));

            var hide = new MenuItem { Header = _picturesHidden ? "Show display pictures" : "Hide display pictures" };
            hide.Click += (s, args) => SetPicturesHidden(!_picturesHidden);
            menu.Items.Add(hide);
            menu.IsOpen = true;
        }

        private void OnMyPictureMenuClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            var menu = new ContextMenu { PlacementTarget = sender as UIElement,
                Placement = System.Windows.Controls.Primitives.PlacementMode.Bottom };

            var change = new MenuItem { Header = "Change display picture..." };
            change.Click += async (s, args) => await ChangeMyPictureAsync();
            menu.Items.Add(change);

            menu.Items.Add(BuildSizeMenu(_mySmall, small =>
            {
                _mySmall = small;
                ApplyMySize();
            }));

            var hide = new MenuItem { Header = _picturesHidden ? "Show display pictures" : "Hide display pictures" };
            hide.Click += (s, args) => SetPicturesHidden(!_picturesHidden);
            menu.Items.Add(hide);
            menu.IsOpen = true;
        }

        /// <summary>The client's "Size" submenu: Medium and Small, with a tick.</summary>
        private static MenuItem BuildSizeMenu(bool currentlySmall, Action<bool> apply)
        {
            var size = new MenuItem { Header = "Size" };
            var medium = new MenuItem { Header = "Medium", IsCheckable = true, IsChecked = !currentlySmall };
            var small = new MenuItem { Header = "Small", IsCheckable = true, IsChecked = currentlySmall };
            medium.Click += (s, args) => apply(false);
            small.Click += (s, args) => apply(true);
            size.Items.Add(medium);
            size.Items.Add(small);
            return size;
        }

        private async Task ChangeMyPictureAsync()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Change display picture",
                Filter = "Pictures (*.png;*.jpg;*.jpeg;*.gif)|*.png;*.jpg;*.jpeg;*.gif|All files (*.*)|*.*",
            };
            if (dialog.ShowDialog(this) != true) return;

            try
            {
                var name = System.IO.Path.GetFileName(dialog.FileName);
                using (var stream = System.IO.File.OpenRead(dialog.FileName))
                {
                    var user = await _account.Session.Api
                        .UploadAvatarAsync(stream, name, MimeFor(dialog.FileName))
                        .ConfigureAwait(true);
                    if (user != null)
                    {
                        await SetAvatarAsync(MyAvatar, user.Avatar);
                    }
                }
            }
            catch (Exception ex)
            {
                Log("change picture: " + ex.Message);
                StatusLine.Text = "Could not change the picture: " + ex.Message;
            }
        }

        private RoomMember PeerMember()
        {
            var me = _account.Me;
            return (_room.Members ?? new List<RoomMember>())
                .FirstOrDefault(m => m != null && (me == null || m.Id != me.Id));
        }

        // ---------------------------------------------------------------- band

        private void LoadBandSources()
        {
            if (!_room.IsDirect || _rightSource != null) return;
            _rightSource = ArtScaling.Load("Assets/im-band-right.png");
            _compactSource = ArtScaling.Load("Assets/im-band-compact.png");
        }

        /// <summary>
        /// The installed client scales only the artwork right of the picture,
        /// so the left plate stays 1:1 and the right plate is filtered to the
        /// window width. Text is rasterised onto that same bitmap, which keeps
        /// ClearType identical to the client over a stretched backdrop.
        /// </summary>
        private void UpdateBandArt()
        {
            if (!_room.IsDirect) return;

            var width = (int)Math.Round(BandCanvas.ActualWidth);
            if (width <= 0 || width == _bandWidth) return;
            _bandWidth = width;

            if (_picturesHidden)
            {
                var compact = ArtScaling.ScaleWidth(_compactSource, width);
                if (compact == null) return;
                CompactImage.Source = compact;

                PeerName.BackdropSource = compact;
                PeerName.BackdropOriginX = 28;
                PeerName.BackdropOriginY = 21;
                PeerStatus.BackdropSource = compact;
                PeerStatus.BackdropOriginY = 25;
                PeerMessage.BackdropSource = compact;
                PositionStatus();
                return;
            }

            // One background plate spans the band; the picture frame and
            // chevron are transparent overlays, so there is no seam at all.
            var right = ArtScaling.ScaleWidth(_rightSource, width);
            if (right == null) return;
            BandImage.Source = right;

            PeerName.BackdropSource = right;
            PeerName.BackdropOriginX = NameLeft;
            PeerName.BackdropOriginY = 21;
            PeerStatus.BackdropSource = right;
            PeerStatus.BackdropOriginY = 25;
            PeerMessage.BackdropSource = right;
            PositionStatus();
        }

        private int NameLeft
        {
            get { return _picturesHidden ? 28 : (_peerSmall ? 110 : 182); }
        }

        private int InputLeft
        {
            get
            {
                if (_picturesHidden) return 26;
                // The composer starts beside the widest of the two pictures.
                return (_peerSmall && _mySmall) ? 110 : 178;
            }
        }

        /// <summary>The client prints the presence right after the name, in brackets.</summary>
        private void PositionStatus()
        {
            if (!_room.IsDirect) return;
            var left = NameLeft + (PeerName.ActualWidth > 0 ? (int)Math.Ceiling(PeerName.ActualWidth) : 0) + 6;
            PeerStatus.Margin = new Thickness(left, 25, 0, 0);
            PeerStatus.BackdropOriginX = left;
            PeerStatus.BackdropOriginY = 25;

            // Personal message on the line under the name; the compact plate has room for one line only.
            PeerMessage.Visibility = _picturesHidden || string.IsNullOrEmpty(PeerMessage.Text)
                ? Visibility.Collapsed : Visibility.Visible;
            PeerMessage.Margin = new Thickness(NameLeft + 1, 44, 0, 0);
            PeerMessage.BackdropOriginX = NameLeft + 1;
            PeerMessage.BackdropOriginY = 44;
        }

        /// <summary>Everything that shifts when the picture size or visibility changes.</summary>
        private void ApplyLayout()
        {
            if (!_room.IsDirect) return;

            var left = InputLeft;
            var inputOffset = left - 178; // 0 at Medium, -68 at Small, -152 hidden

            PeerName.Margin = new Thickness(NameLeft, 21, 0, 0);
            PositionStatus();

            ComposerRing.Margin = new Thickness(left, 4, 18, 0);
            ToolbarImage.Margin = new Thickness(left - 1, 31, 0, 0);
            ToolbarBack.Margin = new Thickness(left + 274, 31, 18, 0);
            ComposerShadow.Margin = new Thickness(left, 0, 18, 0);

            ComposerNotchFill.Points = new System.Windows.Media.PointCollection
            {
                new Point(178 + inputOffset, 310), new Point(178 + inputOffset, 323),
                new Point(189 + inputOffset, 323)
            };
            ComposerNotchLine.X1 = 178 + inputOffset;
            ComposerNotchLine.X2 = 189 + inputOffset;

            Canvas.SetLeft(EmoticonHit, 180 + inputOffset);
            // The client order is smiley, wink, voice, nudge, A|B, picture, pen, A.
            Canvas.SetLeft(StickerHit, 224 + inputOffset);
            Canvas.SetLeft(NudgeHit, 250 + inputOffset);
            Canvas.SetLeft(AttachHit, 370 + inputOffset);

            _senderIndent = _picturesHidden ? 29 : (_peerSmall ? 110 : 182);
            _bulletIndent = _picturesHidden ? 36 : (_peerSmall ? 127 : 199);
            TypingLine.Margin = new Thickness(_bulletIndent, 0, 8, 6);

            _bandWidth = -1;
            if (_store != null) Render();
        }

        private void ApplyPeerSize()
        {
            if (!_room.IsDirect) return;
            var small = _peerSmall;
            PeerFrameLarge.Visibility = small ? Visibility.Collapsed : Visibility.Visible;
            PeerFrameSmall.Visibility = small ? Visibility.Visible : Visibility.Collapsed;

            if (small)
            {
                BandAvatar.Width = 42;
                BandAvatar.Height = 44;
                BandAvatar.Margin = new Thickness(43, 27, 0, 0);
            }
            else
            {
                BandAvatar.Width = 94;
                BandAvatar.Height = 94;
                BandAvatar.Margin = new Thickness(47, 29, 0, 0);
            }

            UpdateBandArt();
        }

        private void ApplyMySize()
        {
            if (_mySmall)
            {
                MyTileHost.Width = 80;
                MyTileHost.Height = 70;
                MyTileHost.Margin = new Thickness(22, 0, 0, 4);
                MyAvatar.Width = 42;
                MyAvatar.Height = 44;
                MyAvatar.Margin = new Thickness(18, 15, 0, 0);
                MyFrame.Width = 80;
                MyFrame.Height = 70;
                MyFrame.Source = Rendering.AppImages.Load("Assets/im-my-tile-small.png");
                Canvas.SetBottom(MyChevron, 40);
                Canvas.SetBottom(MyChevronHit, 40);
            }
            else
            {
                MyTileHost.Width = 146;
                MyTileHost.Height = 132;
                MyTileHost.Margin = new Thickness(22, 0, 0, 1);
                MyAvatar.Width = 94;
                MyAvatar.Height = 94;
                MyAvatar.Margin = new Thickness(25, 17, 0, 0);
                MyFrame.Width = 146;
                MyFrame.Height = 132;
                MyFrame.Source = Rendering.AppImages.Load("Assets/im-my-tile.png");
                Canvas.SetBottom(MyChevron, 99);
                Canvas.SetBottom(MyChevronHit, 99);
            }
            ApplyLayout();
        }

        private void SetPicturesHidden(bool hidden)
        {
            _picturesHidden = hidden;
            var visible = hidden ? Visibility.Collapsed : Visibility.Visible;

            BandRow.Height = new GridLength(hidden ? 79 : 135);
            CompactImage.Visibility = hidden ? Visibility.Visible : Visibility.Collapsed;
            BandImage.Visibility = visible;
            BandAvatar.Visibility = visible;
            PeerChevronSmall.Visibility = visible;
            MyTileHost.Visibility = visible;

            if (hidden)
            {
                PeerFrameLarge.Visibility = Visibility.Collapsed;
                PeerFrameSmall.Visibility = Visibility.Collapsed;
            }
            else
            {
                ApplyPeerSize();
            }

            ApplyLayout();
            if (!hidden) LoadBandSources();
            UpdateBandArt();
            Render();
        }

        private static void Log(string text)
        {
            try
            {
                System.IO.File.AppendAllText(
                    System.IO.Path.Combine(System.IO.Path.GetTempPath(), "hlm-errors.log"),
                    DateTime.Now.ToString("s") + " " + text + Environment.NewLine);
            }
            catch (Exception) { }
        }

        private void Render()
        {
            TranscriptDoc.Blocks.Clear();
            _shown.Clear();
            if (_store == null) return;

            if (!_room.IsDirect)
            {
                RebuildMemberPanel();
                foreach (var message in _store.Messages)
                {
                    if (message.RoomId != _room.Id) continue;
                    _shown.Add(message.Id);
                    AppendGroupMessage(message);
                }
                ScrollToEnd();
                return;
            }

            string currentSender = null;
            foreach (var message in _store.Messages)
            {
                if (message.RoomId != _room.Id) continue;
                var includeName = message.UserId != currentSender;
                currentSender = message.UserId;
                _shown.Add(message.Id);
                AppendDirectMessage(message, includeName);
            }
            _lastSender = currentSender;
            ScrollToEnd();
        }
        /// <summary>The client's group header: a small picture, name and status per member.</summary>
        private FrameworkElement BuildMemberList()
        {
            var members = (_room.Members ?? new List<RoomMember>())
                .Where(m => m != null && m.Id != _selfId)
                .OrderBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase)
                .ToList();

            var canvas = new Canvas
            {
                Width = 190,
                Height = members.Count * 40 + 8,
                Margin = new Thickness(0, 6, 0, 4),
                HorizontalAlignment = HorizontalAlignment.Left,
            };
            var tileSource = Rendering.AppImages.Load("Assets/im-avatar-small.png");

            for (var i = 0; i < members.Count; i++)
            {
                var y = i * 40;

                var tile = new Image { Source = tileSource, Width = 28, Height = 28, Stretch = Stretch.Uniform };
                Canvas.SetLeft(tile, 18);
                Canvas.SetTop(tile, y);
                canvas.Children.Add(tile);

                // A real picture covers the baked silhouette inside the frame.
                var avatar = new Image
                {
                    Width = 20,
                    Height = 20,
                    Stretch = Stretch.UniformToFill,
                    ClipToBounds = true,
                    Visibility = Visibility.Collapsed,
                };
                Canvas.SetLeft(avatar, 22);
                Canvas.SetTop(avatar, y + 4);
                canvas.Children.Add(avatar);
                if (!string.IsNullOrEmpty(members[i].Avatar))
                {
                    _ = LoadSmallAvatarAsync(avatar, members[i].Avatar);
                }

                // Long addresses must not run into the transcript; the client
                // truncates them with an ellipsis inside the member column.
                var name = new TextBlock
                {
                    Text = Displayable(string.IsNullOrWhiteSpace(members[i].DisplayName)
                        ? members[i].Username
                        : members[i].DisplayName),
                    FontSize = 11,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                    Width = 124,
                    TextTrimming = TextTrimming.CharacterEllipsis,
                    TextWrapping = TextWrapping.NoWrap,
                };
                Canvas.SetLeft(name, 52);
                Canvas.SetTop(name, y + 2);
                canvas.Children.Add(name);

                var status = new Rendering.GdiText
                {
                    Text = StatusText(members[i].Status),
                    FontSize = 10,
                    Foreground = Color.FromRgb(0x6D, 0x6D, 0x6D),
                    Background = Colors.White,
                };
                Canvas.SetLeft(status, 52);
                Canvas.SetTop(status, y + 18);
                canvas.Children.Add(status);
            }

            return canvas;
        }

        private async Task LoadSmallAvatarAsync(System.Windows.Controls.Image target, string path)
        {
            try
            {
                var bitmap = await AvatarCache.GetAsync(_account.Session.Api, path).ConfigureAwait(true);
                if (bitmap == null) return;
                target.Source = bitmap;
                target.Visibility = Visibility.Visible;
            }
            catch (Exception ex)
            {
                Log("member avatar " + path + ": " + ex.Message);
            }
        }

        private static string StatusText(string status)
        {
            if (status == PresenceStatus.Online) return "(Available)";
            if (status == PresenceStatus.Busy) return "(Busy)";
            if (status == PresenceStatus.Away) return "(Away)";
            return "(Offline)";
        }

        private void RebuildMemberPanel()
        {
            if (MemberPanel == null) return;
            MemberPanel.Child = BuildMemberList();
        }

        private void AppendDirectMessage(Message message, bool includeSenderName)
        {
            if (includeSenderName) TranscriptDoc.Blocks.Add(BuildSenderBlock(message));
            if (message.ReplyTo != null && !message.ReplyTo.Deleted)
                TranscriptDoc.Blocks.Add(BuildQuoteBlock(message));
            if (!string.IsNullOrEmpty(message.Body))
                TranscriptDoc.Blocks.Add(BuildBodyBlock(message, _bulletIndent));
            AppendAttachmentBlocks(message, _bulletIndent);
        }

        private void AppendGroupMessage(Message message)
        {
            var sender = message.User != null
                ? (string.IsNullOrWhiteSpace(message.User.DisplayName)
                    ? message.User.Username
                    : message.User.DisplayName)
                : "System";
            // Messenger labels your own lines with your name too, in groups as in one-to-one chats.
            TranscriptDoc.Blocks.Add(new Paragraph(new Run(Displayable(sender) + " says:"))
            {
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(0x55, 0x6B, 0x7D)),
                Margin = new Thickness(_senderIndent, 2, 8, 1),
                Tag = message,
            });

            if (message.ReplyTo != null && !message.ReplyTo.Deleted)
                TranscriptDoc.Blocks.Add(BuildQuoteBlock(message));

            if (!string.IsNullOrEmpty(message.Body))
                TranscriptDoc.Blocks.Add(BuildBodyBlock(message, _bulletIndent));
            AppendAttachmentBlocks(message, _bulletIndent);
        }

        private Paragraph BuildSenderBlock(Message message)
        {
            // Both sides are labelled: "b says:" for mine, "c says:" for the peer.
            var sender = message.User != null
                ? (string.IsNullOrWhiteSpace(message.User.DisplayName)
                    ? message.User.Username
                    : message.User.DisplayName)
                : (message.UserId == _selfId && _account.Me != null
                    ? (string.IsNullOrWhiteSpace(_account.Me.DisplayName)
                        ? _account.Me.Username
                        : _account.Me.DisplayName)
                    : "System");

            return new Paragraph(new Run(Displayable(sender) + " says:"))
            {
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(0x55, 0x6B, 0x7D)),
                Margin = new Thickness(_senderIndent - DocInset, 4, 8, 1),
                Tag = message,
            };
        }

        /// <summary>The quoted line above a reply.</summary>
        private Paragraph BuildQuoteBlock(Message message)
        {
            var who = ReplyAuthor(message.ReplyTo);
            var quote = Truncate(message.ReplyTo.Body, 70);
            return new Paragraph(new Run("\u21b3 " + who + ": " + quote))
            {
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(0x6D, 0x6D, 0x6D)),
                Margin = new Thickness(_bulletIndent - DocInset, 0, 8, 1),
                Tag = message,
            };
        }

        /// <summary>Bullet and body. The paragraph hangs so wrapped lines align
        /// after the bullet (the client's 19 px text column).</summary>
        private Paragraph BuildBodyBlock(Message message, double left)
        {
            var paragraph = new Paragraph
            {
                FontSize = 12,
                Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                Margin = new Thickness(left - DocInset + 19, 0, 8, 2),
                TextIndent = -19,
                Tag = message,
            };

            paragraph.Inlines.Add(new Run("\u2022"));
            paragraph.Inlines.Add(new InlineUIContainer(new Border { Width = 14, Height = 1 })
            {
                BaselineAlignment = BaselineAlignment.Baseline,
            });

            foreach (var segment in EmoticonTable.Parse(message.Body ?? string.Empty))
            {
                if (!segment.IsEmoticon)
                {
                    paragraph.Inlines.Add(new Run(segment.Text));
                    continue;
                }

                var image = EmoticonPicker.Image(segment.Emoticon);
                if (image == null)
                {
                    paragraph.Inlines.Add(new Run(segment.Emoticon));
                    continue;
                }

                paragraph.Inlines.Add(new InlineUIContainer(new Image
                {
                    Source = image,
                    Width = 20,
                    Height = 20,
                    Margin = new Thickness(1, 0, 1, 0),
                })
                {
                    BaselineAlignment = BaselineAlignment.Center,
                });
            }

            if (message.IsEdited)
            {
                paragraph.Inlines.Add(new Run("  (edited)")
                {
                    FontSize = 10,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x8A, 0x8A, 0x8A)),
                });
            }

            return paragraph;
        }

        private string ReplyAuthor(ReplyRef reply)
        {
            if (reply == null) return "Message";
            if (reply.UserId == _selfId) return "You";
            var member = (_room.Members ?? new List<RoomMember>())
                .FirstOrDefault(m => m != null && m.Id == reply.UserId);
            if (member == null) return "Message";
            return Displayable(string.IsNullOrWhiteSpace(member.DisplayName)
                ? member.Username
                : member.DisplayName);
        }

        private static string Truncate(string text, int max)
        {
            if (string.IsNullOrEmpty(text)) return string.Empty;
            text = text.Replace("\r", " ").Replace("\n", " ");
            return text.Length <= max ? text : text.Substring(0, max - 1) + "\u2026";
        }
        private void OnMessageAdded(Message message)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<Message>(OnMessageAdded), message);
                return;
            }
            if (message == null || message.RoomId != _room.Id) return;
            if (_shown.Add(message.Id))
            {
                if (_room.IsDirect)
                {
                    var includeName = message.UserId != _lastSender;
                    _lastSender = message.UserId;
                    AppendDirectMessage(message, includeName);
                }
                else
                {
                    AppendGroupMessage(message);
                }
            }
            ScrollToEnd();
        }

        private void OnMessageUpdated(Message message)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<Message>(OnMessageUpdated), message);
                return;
            }
            if (message == null || message.RoomId != _room.Id) return;
            Render();
        }

        private void OnMessageRemoved(string roomId, string messageId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string, string>(OnMessageRemoved), roomId, messageId);
                return;
            }
            if (roomId == _room.Id) Render();
        }

        private void OnNudged(string roomId, string userId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string, string>(OnNudged), roomId, userId);
                return;
            }
            if (roomId != _room.Id) return;

            Sounds.Play("nudge.wma");
            Shake();
            if (userId != _selfId) AddSystemLine(MemberName(userId) + " has just sent you a nudge!");
        }

        private async void OnNudgeClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            try
            {
                await _account.Session.Realtime.SendNudgeAsync(_room.Id);
                Sounds.Play("nudge.wma");
                Shake();
                AddSystemLine("You have just sent a nudge.");
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Nudge not sent: " + ex.Message;
            }
        }

        /// <summary>The client shakes the conversation window on a nudge.</summary>
        private void Shake()
        {
            if (!LocalSettings.Current.ShakeOnNudge) return;
            var animation = new System.Windows.Media.Animation.DoubleAnimationUsingKeyFrames();
            var xs = new double[] { 0, -14, 14, -10, 10, -6, 6, -3, 3, 0 };
            for (var i = 0; i < xs.Length; i++)
            {
                animation.KeyFrames.Add(new System.Windows.Media.Animation.LinearDoubleKeyFrame(
                    xs[i], System.Windows.Media.Animation.KeyTime.FromTimeSpan(
                        TimeSpan.FromMilliseconds(i * 45))));
            }
            RootShift.BeginAnimation(System.Windows.Media.TranslateTransform.XProperty, animation);
        }

        private void AddSystemLine(string text)
        {
            TranscriptDoc.Blocks.Add(new Paragraph(new Run(text))
            {
                FontSize = 11,
                FontStyle = FontStyles.Italic,
                Foreground = new SolidColorBrush(Color.FromRgb(0x8A, 0x8A, 0x8A)),
                Margin = new Thickness(_bulletIndent - DocInset, 2, 8, 2),
            });
            ScrollToEnd();
        }

        private async void OnCallClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            try
            {
                await _account.Session.Realtime.CallStartAsync(_room.Id).ConfigureAwait(true);
                StartedCall?.Invoke(_room, _peerName);
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not start the call: " + ex.Message;
            }
        }

        /// <summary>Raised when the Call strip entry is used; the shell opens the call window.</summary>
        public event Action<Room, string> StartedCall;

        // ---------------------------------------------------------------- attachments

        private static string MimeFor(string path)
        {
            switch (System.IO.Path.GetExtension(path).ToLowerInvariant())
            {
                case ".png": return "image/png";
                case ".jpg":
                case ".jpeg": return "image/jpeg";
                case ".gif": return "image/gif";
                case ".webp": return "image/webp";
                case ".pdf": return "application/pdf";
                case ".txt": return "text/plain";
                case ".zip": return "application/zip";
                default: return "application/octet-stream";
            }
        }

        /// <summary>Set from --attach: sends that file once the room is open.</summary>
        public string AttachOnOpen { get; set; }

        private async void OnAttachClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;

            var dialog = new Microsoft.Win32.OpenFileDialog
            {
                Title = "Send a file",
                Filter = "All files (*.*)|*.*|Images|*.png;*.jpg;*.jpeg;*.gif;*.webp",
            };
            if (dialog.ShowDialog(this) != true) return;

            await SendFileAsync(dialog.FileName);
        }

        private async Task SendFileAsync(string path)
        {
            var name = System.IO.Path.GetFileName(path);
            StatusLine.Text = "Sending " + name + "...";
            try
            {
                using (var stream = System.IO.File.OpenRead(path))
                {
                    var message = await _account.Session.SendFileAsync(
                        _room.Id, stream, name, MimeFor(path)).ConfigureAwait(true);
                    if (message != null) StatusLine.Text = string.Empty;
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not send " + name + ": " + ex.Message;
            }
        }

        /// <summary>Attachment thumbnails and rows in the transcript document.</summary>
        private void AppendAttachmentBlocks(Message message, double left)
        {
            if (message.Attachments == null) return;

            foreach (var attachment in message.Attachments)
            {
                if (attachment == null) continue;

                if (attachment.IsImage && StickerService.StickerIdFromFileName(attachment.Filename) != null)
                {
                    // A server sticker: no frame, a fixed size, and it plays.
                    var sticker = new AnimatedPicture { Width = 140, Height = 140, HorizontalAlignment = HorizontalAlignment.Left };
                    TranscriptDoc.Blocks.Add(new BlockUIContainer(sticker)
                    {
                        Margin = new Thickness(left - DocInset, 2, 8, 2),
                        Tag = message,
                    });
                    _ = LoadStickerAsync(attachment, sticker);
                }
                else if (attachment.IsImage)
                {
                    var image = new Image
                    {
                        MaxWidth = 240,
                        MaxHeight = 200,
                        Stretch = Stretch.Uniform,
                        HorizontalAlignment = HorizontalAlignment.Left,
                    };
                    TranscriptDoc.Blocks.Add(new BlockUIContainer(image)
                    {
                        Margin = new Thickness(left - DocInset, 2, 8, 2),
                        Tag = message,
                    });
                    _ = LoadAttachmentImageAsync(attachment, image);
                }
                else
                {
                    TranscriptDoc.Blocks.Add(new Paragraph(new Run(
                        attachment.Filename + "   (" + FormatSize(attachment.Size) + ")"))
                    {
                        FontSize = 12,
                        Foreground = new SolidColorBrush(Color.FromRgb(0x00, 0x66, 0xCC)),
                        Margin = new Thickness(left - DocInset, 1, 8, 1),
                        Tag = message,
                    });
                }
            }
        }

        private async Task LoadAttachmentImageAsync(Attachment attachment, Image target)
        {
            try
            {
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, attachment)
                    .ConfigureAwait(true);
                if (bytes == null || bytes.Length == 0) return;

                var image = new System.Windows.Media.Imaging.BitmapImage();
                image.BeginInit();
                image.CacheOption = System.Windows.Media.Imaging.BitmapCacheOption.OnLoad;
                image.StreamSource = new System.IO.MemoryStream(bytes);
                image.EndInit();
                image.Freeze();
                target.Source = image;

                // Keep small clipboard images at their natural size; fit larger
                // photos inside the 240x200 box.
                var scale = Math.Min(1.0, Math.Min(240.0 / image.PixelWidth, 200.0 / image.PixelHeight));
                target.Width = Math.Max(1, image.PixelWidth * scale);
                target.Height = Math.Max(1, image.PixelHeight * scale);

                // The block grows once the bytes land; keep the newest message
                // in view (the attachment upload arrives image-first).
                ScrollToEnd();
            }
            catch (Exception)
            {
                target.Visibility = Visibility.Collapsed;
            }
        }

        private static string FormatSize(long bytes)
        {
            if (bytes < 1024) return bytes + " B";
            if (bytes < 1024 * 1024) return (bytes / 1024.0).ToString("0.0") + " KB";
            return (bytes / (1024.0 * 1024.0)).ToString("0.0") + " MB";
        }

        private async Task LoadStickerAsync(Attachment attachment, AnimatedPicture target)
        {
            try
            {
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, attachment).ConfigureAwait(true);
                if (!await target.SetBytesAsync(bytes).ConfigureAwait(true)) target.Visibility = Visibility.Collapsed;
                else ScrollToEnd();
            }
            catch (Exception)
            {
                target.Visibility = Visibility.Collapsed;
            }
        }

        // ---------------------------------------------------------------- stickers and GIFs

        private System.Windows.Controls.Primitives.Popup _stickerPopup;

        private void OnStickerClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            if (_stickerPopup != null && _stickerPopup.IsOpen)
            {
                _stickerPopup.IsOpen = false;
                return;
            }
            CloseEmoticonPicker();
            var stickers = StickerService.For(_account.Session.Api);
            _stickerPopup = StickerPicker.Show(StickerHit, stickers, s => _ = SendStickerAsync(stickers, s), g => _ = SendGifAsync(stickers, g));
        }

        private void CloseStickerPicker()
        {
            // The picker's own search box takes the keyboard, which deactivates nothing; only leaving the window closes it.
            if (_stickerPopup != null && _stickerPopup.IsOpen && !_stickerPopup.IsKeyboardFocusWithin) _stickerPopup.IsOpen = false;
        }

        private async Task SendStickerAsync(StickerService stickers, Sticker sticker)
        {
            var reply = _replyTo;
            try
            {
                var sealedBytes = await stickers.SendAsync(_room.Id, sticker, reply == null ? null : reply.Id).ConfigureAwait(true);
                if (sealedBytes != null)
                {
                    // An encrypted chat: the sticker goes sealed, like any picture, under the same name.
                    using (var stream = new System.IO.MemoryStream(sealedBytes))
                        await _account.Session.SendFileAsync(_room.Id, stream, sticker.FileName, "image/webp").ConfigureAwait(true);
                    await stickers.UsedAsync(sticker.Id).ConfigureAwait(true);
                }
                _replyTo = null;
                UpdateHint();
                Sounds.Play("outgoing.wma");
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Sticker not sent: " + ex.Message;
            }
        }

        private async Task SendGifAsync(StickerService stickers, GifItem gif)
        {
            if (gif.Full == null) return;
            StatusLine.Text = "Sending...";
            try
            {
                var bytes = await stickers.PictureAsync(gif.Full.Url).ConfigureAwait(true);
                using (var stream = new System.IO.MemoryStream(bytes))
                    await _account.Session.SendFileAsync(_room.Id, stream, gif.FileName, gif.Full.Mime ?? "image/gif").ConfigureAwait(true);
                Sounds.Play("outgoing.wma");
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                StatusLine.Text = "GIF not sent: " + ex.Message;
            }
        }

        private System.Windows.Controls.Primitives.Popup _emoticonPopup;
        private UIElement _emoticonAnchor;

        private void OnEmoticonClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;

            // The same smiley/chevron toggles the picker closed.
            if (_emoticonPopup != null && _emoticonPopup.IsOpen)
            {
                _emoticonPopup.IsOpen = false;
                return;
            }

            _emoticonAnchor = (UIElement)sender;
            _emoticonPopup = EmoticonPicker.Show(this, _emoticonAnchor, InsertEmoticon);
        }

        private void InsertEmoticon(string code)
        {
            if (string.IsNullOrEmpty(code)) return;
            var position = Composer.CaretIndex;
            Composer.Text = Composer.Text.Insert(position, code);
            Composer.CaretIndex = position + code.Length;
            Composer.Focus();
        }

        private void CloseEmoticonPicker()
        {
            if (_emoticonPopup != null && _emoticonPopup.IsOpen) _emoticonPopup.IsOpen = false;
        }

        private void ScrollToEnd()
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                TranscriptBox.ScrollToVerticalOffset(TranscriptBox.ExtentHeight);
            }));
        }

        // ---------------------------------------------------------------- sending

        private async void OnComposerPreviewKeyDown(object sender, System.Windows.Input.KeyEventArgs e)
        {
            if (e.Key != System.Windows.Input.Key.V ||
                (System.Windows.Input.Keyboard.Modifiers & System.Windows.Input.ModifierKeys.Control) == 0)
                return;

            if (!Clipboard.ContainsImage()) return;

            e.Handled = true;
            var image = Clipboard.GetImage();
            if (image != null) await SendClipboardImageAsync(image);
        }

        private async void OnComposerPasting(object sender, DataObjectPastingEventArgs e)
        {
            try
            {
                if (Clipboard.ContainsImage())
                {
                    e.CancelCommand();
                    var image = Clipboard.GetImage();
                    if (image != null) await SendClipboardImageAsync(image);
                    return;
                }

                if (e.DataObject.GetDataPresent(DataFormats.FileDrop))
                {
                    var files = e.DataObject.GetData(DataFormats.FileDrop) as string[];
                    if (files != null && files.Length > 0)
                    {
                        e.CancelCommand();
                        foreach (var file in files) await SendFileAsync(file);
                    }
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not paste: " + ex.Message;
            }
        }

        private async Task SendClipboardImageAsync(System.Windows.Media.Imaging.BitmapSource image)
        {
            try
            {
                var encoder = new System.Windows.Media.Imaging.PngBitmapEncoder();
                encoder.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(image));
                using (var stream = new System.IO.MemoryStream())
                {
                    encoder.Save(stream);
                    stream.Position = 0;
                    StatusLine.Text = "Sending image...";
                    Log("clipboard image " + image.PixelWidth + "x" + image.PixelHeight);
                    var message = await _account.Session.SendFileAsync(
                        _room.Id, stream, "clipboard.png", "image/png").ConfigureAwait(true);
                    if (message != null) StatusLine.Text = string.Empty;
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not send the image: " + ex.Message;
            }
        }

        private string MemberName(string userId)
        {
            if (string.IsNullOrEmpty(userId)) return "Someone";
            if (userId == _selfId)
            {
                var me = _account.Me;
                return me == null ? "You"
                    : Displayable(string.IsNullOrWhiteSpace(me.DisplayName) ? me.Username : me.DisplayName);
            }

            var member = (_room.Members ?? new List<RoomMember>())
                .FirstOrDefault(m => m != null && m.Id == userId);
            if (member != null)
            {
                return Displayable(string.IsNullOrWhiteSpace(member.DisplayName)
                    ? member.Username
                    : member.DisplayName);
            }
            return _room.IsDirect ? _peerName : "Someone";
        }

        private async void OnComposerKeyDown(object sender, System.Windows.Input.KeyEventArgs e)
        {
            if (e.Key == System.Windows.Input.Key.Enter)
            {
                e.Handled = true;
                await SendAsync();
            }
            else if (e.Key == System.Windows.Input.Key.Escape)
            {
                e.Handled = true;
                CancelReplyEdit();
            }
        }

        private async Task SendAsync()
        {
            var text = (Composer.Text ?? string.Empty).Trim();
            if (text.Length == 0) return;

            if (_editing != null)
            {
                await SaveEditAsync(text);
                return;
            }

            var reply = _replyTo;
            Composer.Clear();
            try
            {
                await _account.Session.SendMessageAsync(_room.Id, text,
                    reply == null ? null : reply.Id);
                _replyTo = null;
                UpdateHint();
                Sounds.Play("outgoing.wma");
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                _replyTo = reply;
                StatusLine.Text = "Message not sent: " + ex.Message;
                if (Composer.Text.Length == 0) Composer.Text = text;
                UpdateHint();
            }
        }

        private async Task SaveEditAsync(string text)
        {
            var editing = _editing;
            if (editing == null) return;

            try
            {
                var updated = await _account.Session.Api.EditMessageAsync(editing.Id, text)
                    .ConfigureAwait(true);
                if (updated != null) _store.AddOrUpdate(updated);
                _editing = null;
                Composer.Clear();
                UpdateHint();
                Render();
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Message not edited: " + ex.Message;
            }
        }

        private void BeginReply(Message message)
        {
            _editing = null;
            _replyTo = message;
            UpdateHint();
            Composer.Focus();
        }

        private void BeginEdit(Message message)
        {
            _replyTo = null;
            _editing = message;
            Composer.Text = message.Body ?? string.Empty;
            Composer.CaretIndex = Composer.Text.Length;
            UpdateHint();
            Composer.Focus();
        }

        private void CancelReplyEdit()
        {
            var wasEditing = _editing != null;
            _editing = null;
            _replyTo = null;
            if (wasEditing) Composer.Clear();
            UpdateHint();
        }

        private async Task DeleteMessageAsync(Message message)
        {
            if (message == null) return;
            if (!MessageDialog.Confirm(this, "Delete this message?",
                    "It will be removed for everyone in this conversation.", "Delete", "Cancel"))
                return;

            try
            {
                await _account.Session.Api.DeleteMessageAsync(message.Id).ConfigureAwait(true);
                if (_store != null) _store.Remove(message.Id);
                Render();
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not delete the message: " + ex.Message;
            }
        }

        private void CopyMessage()
        {
            if (_menuMessage == null) return;
            if (!TranscriptBox.Selection.IsEmpty)
            {
                System.Windows.Input.ApplicationCommands.Copy.Execute(null, TranscriptBox);
                return;
            }
            var text = _menuMessage.Body ?? string.Empty;
            if (text.Length > 0) Clipboard.SetText(text);
        }

        private void SetupTranscriptMenu()
        {
            var menu = new ContextMenu();
            var reply = new MenuItem { Header = "Reply" };
            reply.Click += (s, e) => BeginReply(_menuMessage);
            var edit = new MenuItem { Header = "Edit" };
            edit.Click += (s, e) => BeginEdit(_menuMessage);
            var delete = new MenuItem { Header = "Delete" };
            delete.Click += async (s, e) => await DeleteMessageAsync(_menuMessage);
            var copy = new MenuItem { Header = "Copy" };
            copy.Click += (s, e) => CopyMessage();
            menu.Items.Add(reply);
            menu.Items.Add(edit);
            menu.Items.Add(delete);
            menu.Items.Add(new Separator());
            menu.Items.Add(copy);
            TranscriptBox.ContextMenu = menu;
            TranscriptBox.ContextMenuOpening += OnTranscriptMenuOpening;
        }

        private void OnTranscriptMenuOpening(object sender, ContextMenuEventArgs e)
        {
            _menuMessage = null;
            var pointer = TranscriptBox.GetPositionFromPoint(
                System.Windows.Input.Mouse.GetPosition(TranscriptBox), true);
            if (pointer != null && pointer.Paragraph != null)
                _menuMessage = pointer.Paragraph.Tag as Message;

            if (_menuMessage == null)
            {
                e.Handled = true;
                return;
            }

            var own = _menuMessage.UserId == _selfId && !_menuMessage.IsSystemText;
            var menu = TranscriptBox.ContextMenu;
            if (menu == null || menu.Items.Count < 5) return;
            ((MenuItem)menu.Items[0]).Visibility = _menuMessage.IsSystemText ? Visibility.Collapsed : Visibility.Visible;
            ((MenuItem)menu.Items[1]).Visibility = own ? Visibility.Visible : Visibility.Collapsed;
            ((MenuItem)menu.Items[2]).Visibility = own ? Visibility.Visible : Visibility.Collapsed;
        }

        // ---------------------------------------------------------------- typing

        private async void OnComposerChanged(object sender, TextChangedEventArgs e)
        {
            if (_typingDelay != null)
            {
                _typingDelay.Cancel();
                _typingDelay = null;
            }

            var typing = Composer.Text.Length > 0;
            if (!LocalSettings.Current.SendTyping) return;
            try
            {
                await _account.Session.Realtime.SetTypingAsync(_room.Id, typing);
            }
            catch (Exception)
            {
                // The socket may be reconnecting; typing is best effort.
            }

            if (!typing) return;

            _typingDelay = new CancellationTokenSource();
            var token = _typingDelay.Token;
            try
            {
                await Task.Delay(3000, token);
                await _account.Session.Realtime.SetTypingAsync(_room.Id, false);
            }
            catch (OperationCanceledException)
            {
            }
            catch (Exception)
            {
            }
        }

        private void OnTypingChanged(string roomId, string userId, bool typing)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string, string, bool>(OnTypingChanged), roomId, userId, typing);
                return;
            }
            if (roomId != _room.Id || userId == _selfId) return;

            // Typing stops are best effort on the socket; a stuck "is writing"
            // line must clear itself after a few seconds.
            var who = _room.IsDirect ? _peerName : MemberName(userId);
            _typingText = typing ? who + " is writing a message..." : null;
            if (typing)
            {
                _typingTimer.Stop();
                _typingTimer.Start();
            }
            else
            {
                _typingTimer.Stop();
            }
            UpdateHint();
        }

        /// <summary>Reply/edit state, then the peer typing line, in one hint strip.</summary>
        private void UpdateHint()
        {
            string hint = null;
            if (_editing != null)
            {
                hint = "Editing message \u2014 Enter saves, Esc cancels";
            }
            else if (_replyTo != null)
            {
                hint = "Replying to " + MessageAuthor(_replyTo) + ": " +
                       Truncate(ReplyText(_replyTo), 40) + "   (Esc cancels)";
            }
            else if (!string.IsNullOrEmpty(_typingText))
            {
                hint = _typingText;
            }

            TypingLine.Text = hint ?? string.Empty;
            var show = hint != null;
            TranscriptBox.Padding = new Thickness(0, 4, 0, show ? 18 : 0);
            if (show) ScrollToEnd();
        }

        private static string ReplyText(Message message)
        {
            return message == null ? string.Empty : (message.Body ?? string.Empty);
        }

        private string MessageAuthor(Message message)
        {
            if (message == null) return "Message";
            if (message.UserId == _selfId) return "You";
            if (message.User != null)
            {
                return Displayable(string.IsNullOrWhiteSpace(message.User.DisplayName)
                    ? message.User.Username
                    : message.User.DisplayName);
            }
            return ReplyAuthor(new ReplyRef { UserId = message.UserId });
        }

        private System.Windows.Threading.DispatcherTimer _statusTimer;

        private static readonly string[] FailureMarks =
        {
            "Could not", "not sent", "not edited", "Disconnected"
        };

        private void UpdateStatusNote()
        {
            var text = StatusLine.Text ?? string.Empty;
            _statusTimer?.Stop();
            if (text.Length == 0)
            {
                StatusPill.Visibility = Visibility.Collapsed;
                return;
            }

            var failed = FailureMarks.Any(m => text.IndexOf(m, StringComparison.OrdinalIgnoreCase) >= 0);
            StatusPill.Background = new SolidColorBrush(failed
                ? Color.FromRgb(0xFF, 0xFF, 0xC6)
                : Color.FromRgb(0xEA, 0xF4, 0xFA));
            StatusPill.BorderBrush = new SolidColorBrush(failed
                ? Color.FromRgb(0xE3, 0xD5, 0x8C)
                : Color.FromRgb(0x9A, 0xC3, 0xDE));
            StatusIcon.Visibility = failed ? Visibility.Visible : Visibility.Collapsed;
            StatusPill.Visibility = Visibility.Visible;

            // Failures fade from view on their own; a connection drop stays until it heals.
            if (failed && text.IndexOf("Disconnected", StringComparison.OrdinalIgnoreCase) < 0)
            {
                _statusTimer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(10) };
                _statusTimer.Tick += (s, e) =>
                {
                    _statusTimer.Stop();
                    if (StatusLine.Text == text) StatusLine.Text = string.Empty;
                };
                _statusTimer.Start();
            }
        }

        private void OnConnectionChanged(RealtimeState state)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<RealtimeState>(OnConnectionChanged), state);
                return;
            }
            StatusLine.Text = state == RealtimeState.Open
                ? string.Empty
                : (state == RealtimeState.Closed ? "Disconnected." : "Reconnecting...");
        }

        private void OnClosing(object sender, System.ComponentModel.CancelEventArgs e)
        {
            if (_closing) return;
            _closing = true;
            Unsubscribe();
            CloseEmoticonPicker();
            _typingDelay?.Cancel();
            try { _account.Session.CloseRoom(_room.Id); } catch (Exception) { }
        }

        /// <summary>The client's text path has no colour emoji; drop them instead of boxes.</summary>
        private static string Displayable(string text)
        {
            if (string.IsNullOrEmpty(text)) return text;
            var builder = new System.Text.StringBuilder(text.Length);
            for (var i = 0; i < text.Length; i++)
            {
                var c = text[i];
                if (char.IsHighSurrogate(c) && i + 1 < text.Length && char.IsLowSurrogate(text[i + 1])) { i++; continue; }
                builder.Append(c);
            }
            return builder.ToString().TrimEnd();
        }

        private void UpdatePeerStatus()
        {
            var peer = _room.Members == null
                ? null
                : _room.Members.FirstOrDefault(m => m.Id != _selfId);
            if (peer == null)
            {
                PeerStatus.Text = _room.Members == null ? string.Empty
                    : _room.Members.Count + " members";
                return;
            }

            PeerMessage.Text = string.IsNullOrWhiteSpace(peer.StatusMessage) ? string.Empty : peer.StatusMessage.Trim();
            var status = peer.Status ?? PresenceStatus.Offline;
            PeerStatus.Text = status == PresenceStatus.Online ? "(Available)"
                : status == PresenceStatus.Busy ? "(Busy)"
                : status == PresenceStatus.Away ? "(Away)"
                : "(Offline)";
            PositionStatus();
        }
    }
}
