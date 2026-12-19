using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;
using SkiaSharp;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One conversation, laid out like the Windows build: header band with the
    /// peer's picture, "says:" transcript with bullets and emoticons, composer and
    /// toolbar, my picture bottom-left.
    /// </summary>
    public partial class ConversationWindow : Window
    {
        private static readonly IBrush SenderBrush = new SolidColorBrush(Color.FromRgb(0x55, 0x6B, 0x7D));
        private static readonly IBrush BodyBrush = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33));
        private static readonly IBrush QuoteBrush = new SolidColorBrush(Color.FromRgb(0x6D, 0x6D, 0x6D));
        private static readonly IBrush SystemBrush = new SolidColorBrush(Color.FromRgb(0x8A, 0x8A, 0x8A));
        private static readonly IBrush FileBrush = new SolidColorBrush(Color.FromRgb(0x00, 0x66, 0xCC));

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
        private SKBitmap _rightSource;
        private SKBitmap _compactSource;
        private int _bandWidth = -1;
        private Message _replyTo;
        private Message _editing;
        private string _typingText;
        private bool _typingSent;
        private readonly DispatcherTimer _typingTimer;
        private string _nudgeOnOpenFrom;
        private bool _opened;

        public ConversationWindow() : this(null, null, null) { }

        public ConversationWindow(HearthAccount account, Room room, string peerName)
        {
            InitializeComponent();
            _account = account;
            _room = room;
            _typingTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(6) };
            _typingTimer.Tick += (s, e) =>
            {
                _typingTimer.Stop();
                _typingText = null;
                UpdateHint();
            };
            if (account == null || room == null) return;

            _peerName = string.IsNullOrWhiteSpace(peerName) ? "Conversation" : MainWindow.Displayable(peerName);
            _selfId = account.Me == null ? null : account.Me.Id;

            // Group chats open in the larger window, without the sky band.
            if (!room.IsDirect)
            {
                Width = 512;
                Height = 480;
                BandCanvas.IsVisible = false;
                SetBandHeight(0);
                MemberPanel.IsVisible = true;
                _senderIndent = 214;
                _bulletIndent = 212;
                TypingLine.Margin = new Thickness(_bulletIndent, 0, 8, 4);
            }

            Title = _peerName;
            PeerName.Text = _peerName;
            UpdatePeerStatus();

            Opened += async (s, e) =>
            {
                _opened = true;
                Composer.Focus();
                LoadBandSources();
                BandCanvas.SizeChanged += (sender, args) => UpdateBandArt();
                PeerName.LayoutUpdated += (sender, args) => PositionStatus();
                if (room.IsDirect)
                {
                    ApplyLayout();
                    UpdateBandArt();
                }

                var avatars = LoadAvatarsAsync();
                await OpenAsync();
                await avatars;

                if (_nudgeOnOpenFrom != null)
                {
                    var from = _nudgeOnOpenFrom;
                    _nudgeOnOpenFrom = null;
                    OnNudged(_room.Id, from);
                }
            };
            Closing += OnClosingWindow;
            Deactivated += (s, e) => { EmoticonPopup.IsOpen = false; StickerPopup.IsOpen = false; };

            Composer.TextChanged += OnComposerChanged;
            Composer.AddHandler(KeyDownEvent, OnComposerKeyDown, RoutingStrategies.Tunnel);

            Click(CallHit, OnCallClick);
            Click(EmoticonHit, OnEmoticonClick);
            Click(StickerHit, OnStickerClick);
            Click(NudgeHit, OnNudgeClick);
            Click(AttachHit, OnAttachClick);
            Click(PeerMenuHit, OnPeerMenuClick);
            Click(MyChevronHit, OnMyPictureMenuClick);

            AddHandler(DragDrop.DragOverEvent, (s, e) =>
            {
                e.DragEffects = e.Data.Contains(DataFormats.Files) ? DragDropEffects.Copy : DragDropEffects.None;
            });
            AddHandler(DragDrop.DropEvent, async (s, e) =>
            {
                var files = e.Data.GetFiles();
                if (files == null) return;
                foreach (var file in files)
                {
                    var path = file.TryGetLocalPath();
                    if (path != null && File.Exists(path)) await SendFileAsync(path);
                }
            });
        }

        public Room Room { get { return _room; } }

        private TranslateTransform Shift { get { return (TranslateTransform)Root.RenderTransform; } }

        /// <summary>Set from --attach: sends that file once the room is open.</summary>
        public string AttachOnOpen { get; set; }

        /// <summary>Raised when the Call strip entry is used; the shell opens the call window.</summary>
        public event Action<Room, string> StartedCall;

        /// <summary>Opened because of a nudge: shake and print the line once the transcript is up.</summary>
        public void ShowNudgeOnOpen(string userId)
        {
            if (_opened && _store != null) OnNudged(_room.Id, userId);
            else _nudgeOnOpenFrom = userId;
        }

        private static void Click(Control control, Action<Control> action)
        {
            control.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton != MouseButton.Left) return;
                e.Handled = true;
                action(control);
            };
        }

        private void SetBandHeight(double height)
        {
            var root = (Grid)Root;
            root.RowDefinitions[1].Height = new GridLength(height);
        }

        private async Task OpenAsync()
        {
            try
            {
                _store = await _account.Session.OpenRoomAsync(_room.Id);
                Subscribe();
                Render();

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
                Log.Write("open conversation: " + ex);
            }
        }

        private async Task LoadAvatarsAsync()
        {
            var peer = PeerMember();
            await SetAvatarAsync(BandAvatar, peer == null ? null : peer.Avatar);
            await SetAvatarAsync(MyAvatar, _account.Me == null ? null : _account.Me.Avatar);
        }

        private async Task SetAvatarAsync(Image target, string path)
        {
            if (target == null || string.IsNullOrEmpty(path)) return;
            try
            {
                var bitmap = await AvatarCache.GetAsync(_account.Session.Api, path);
                if (bitmap != null) target.Source = bitmap;
            }
            catch (Exception ex)
            {
                Log.Write("avatar " + path + ": " + ex.Message);
            }
        }

        private void Subscribe()
        {
            var session = _account.Session;
            session.MessageAdded += OnMessageAddedAny;
            session.MessageUpdated += OnMessageUpdatedAny;
            session.MessageRemoved += OnMessageRemovedAny;
            session.TypingChanged += OnTypingChangedAny;
            session.ConnectionChanged += OnConnectionChangedAny;
            session.Nudged += OnNudgedAny;
        }

        private void Unsubscribe()
        {
            var session = _account.Session;
            session.MessageAdded -= OnMessageAddedAny;
            session.MessageUpdated -= OnMessageUpdatedAny;
            session.MessageRemoved -= OnMessageRemovedAny;
            session.TypingChanged -= OnTypingChangedAny;
            session.ConnectionChanged -= OnConnectionChangedAny;
            session.Nudged -= OnNudgedAny;
        }

        // Session events arrive on the socket thread.
        private void OnMessageAddedAny(Message m) { Dispatcher.UIThread.Post(() => OnMessageAdded(m)); }
        private void OnMessageUpdatedAny(Message m) { Dispatcher.UIThread.Post(() => { if (m != null && m.RoomId == _room.Id) Render(); }); }
        private void OnMessageRemovedAny(string roomId, string id) { Dispatcher.UIThread.Post(() => { if (roomId == _room.Id) Render(); }); }
        private void OnTypingChangedAny(string roomId, string userId, bool typing) { Dispatcher.UIThread.Post(() => OnTypingChanged(roomId, userId, typing)); }
        private void OnConnectionChangedAny(RealtimeState state) { Dispatcher.UIThread.Post(() => OnConnectionChanged(state)); }
        private void OnNudgedAny(string roomId, string userId) { Dispatcher.UIThread.Post(() => OnNudged(roomId, userId)); }

        /// <summary>Presence pushed from the contact list keeps the band's "(Available)" current.</summary>
        public void ApplyPresence(HearthUser user)
        {
            if (user == null || _room.Members == null) return;
            var member = _room.Members.FirstOrDefault(m => m != null && m.Id == user.Id);
            if (member == null) return;
            member.Status = user.Status;
            if (user.StatusMessage != null) member.StatusMessage = user.StatusMessage;
            UpdatePeerStatus();
            if (!_room.IsDirect) RebuildMemberPanel();
        }

        // ---------------------------------------------------------------- menus

        private void OnPeerMenuClick(Control anchor)
        {
            var menu = new ContextMenu { Placement = PlacementMode.Bottom };
            var block = new MenuItem { Header = "Block contact" };
            block.Click += async (s, e) =>
            {
                try
                {
                    var peer = PeerMember();
                    if (peer != null) await _account.Session.Api.BlockAsync(peer.Id);
                }
                catch (Exception ex) { StatusLine.Text = "Could not block: " + ex.Message; }
            };
            menu.Items.Add(block);
            menu.Items.Add(BuildSizeMenu(_peerSmall, small =>
            {
                _peerSmall = small;
                ApplyPeerSize();
                ApplyLayout();
            }));
            var hide = new MenuItem { Header = _picturesHidden ? "Show display pictures" : "Hide display pictures" };
            hide.Click += (s, e) => SetPicturesHidden(!_picturesHidden);
            menu.Items.Add(hide);
            menu.Open(anchor);
        }

        private void OnMyPictureMenuClick(Control anchor)
        {
            var menu = new ContextMenu { Placement = PlacementMode.Bottom };
            var change = new MenuItem { Header = "Change display picture..." };
            change.Click += async (s, e) => await ChangeMyPictureAsync();
            menu.Items.Add(change);
            menu.Items.Add(BuildSizeMenu(_mySmall, small =>
            {
                _mySmall = small;
                ApplyMySize();
            }));
            var hide = new MenuItem { Header = _picturesHidden ? "Show display pictures" : "Hide display pictures" };
            hide.Click += (s, e) => SetPicturesHidden(!_picturesHidden);
            menu.Items.Add(hide);
            menu.Open(anchor);
        }

        private static MenuItem BuildSizeMenu(bool currentlySmall, Action<bool> apply)
        {
            var size = new MenuItem { Header = "Size" };
            var medium = new MenuItem { Header = "Medium", ToggleType = MenuItemToggleType.Radio, IsChecked = !currentlySmall };
            var small = new MenuItem { Header = "Small", ToggleType = MenuItemToggleType.Radio, IsChecked = currentlySmall };
            medium.Click += (s, e) => apply(false);
            small.Click += (s, e) => apply(true);
            size.Items.Add(medium);
            size.Items.Add(small);
            return size;
        }

        private async Task<string> PickFileAsync(string title, bool picturesOnly)
        {
            var filters = new List<FilePickerFileType>();
            if (picturesOnly)
            {
                filters.Add(new FilePickerFileType("Pictures") { Patterns = new[] { "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp" } });
            }
            filters.Add(FilePickerFileTypes.All);
            var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
            {
                Title = title,
                AllowMultiple = false,
                FileTypeFilter = filters,
            });
            if (files == null || files.Count == 0) return null;
            var local = files[0].TryGetLocalPath();
#if ANDROID
            // Android's picker hands back content:// documents, which have no local path, so the
            // file was silently dropped (round 15: "nothing appeared after the picker"). Copy it
            // into the app's cache under its own name and send that.
            if (local == null)
            {
                try
                {
                    var name = string.Join("_", (files[0].Name ?? "file").Split(Path.GetInvalidFileNameChars()));
                    if (string.IsNullOrWhiteSpace(name)) name = "file";
                    var dir = Path.Combine(Path.GetTempPath(), "picked", Guid.NewGuid().ToString("N").Substring(0, 8));
                    Directory.CreateDirectory(dir);
                    local = Path.Combine(dir, name);
                    await using (var source = await files[0].OpenReadAsync())
                    await using (var target = File.Create(local))
                        await source.CopyToAsync(target);
                    Mobile.Diag.Write("picked " + files[0].Path + " -> " + local + " (" + new FileInfo(local).Length + " bytes)");
                }
                catch (Exception ex)
                {
                    Mobile.Diag.Write("picked file copy failed: " + ex);
                    local = null;
                }
            }
#endif
            return local;
        }

        private async Task ChangeMyPictureAsync()
        {
            var path = await PickFileAsync("Change display picture", true);
            if (path == null) return;
            try
            {
                using (var stream = File.OpenRead(path))
                {
                    var user = await _account.Session.Api.UploadAvatarAsync(stream, Path.GetFileName(path), MimeFor(path));
                    if (user != null) await SetAvatarAsync(MyAvatar, user.Avatar);
                }
            }
            catch (Exception ex)
            {
                Log.Write("change picture: " + ex.Message);
                StatusLine.Text = "Could not change the picture: " + ex.Message;
            }
        }

        private RoomMember PeerMember()
        {
            return (_room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m != null && m.Id != _selfId);
        }

        // ---------------------------------------------------------------- band

        private void LoadBandSources()
        {
            if (!_room.IsDirect || _rightSource != null) return;
            _rightSource = ArtScaling.Load("Assets/im-band-right.png");
            _compactSource = ArtScaling.Load("Assets/im-band-compact.png");
        }

        /// <summary>Only the sky plate scales with the window; picture and name stay 1:1.</summary>
        private void UpdateBandArt()
        {
            if (!_room.IsDirect) return;
            var width = (int)Math.Round(BandCanvas.Bounds.Width);
            if (width <= 0 || width == _bandWidth) return;
            _bandWidth = width;

            // The vector sky stretches cleanly on its own (Stretch="Fill" in the XAML);
            // only the PNG needs resampling to the new width.
            if (AppImages.HasSvg("Assets/im-band-right.png"))
            {
                PositionStatus();
                return;
            }

            if (_picturesHidden)
            {
                var compact = ArtScaling.ScaleWidth(_compactSource, width);
                if (compact != null) CompactImage.Source = compact;
            }
            else
            {
                var right = ArtScaling.ScaleWidth(_rightSource, width);
                if (right != null) BandImage.Source = right;
            }
            PositionStatus();
        }

        private int NameLeft { get { return _picturesHidden ? 28 : (_peerSmall ? 110 : 182); } }

        private int InputLeft
        {
            get
            {
                if (_picturesHidden) return 26;
                return (_peerSmall && _mySmall) ? 110 : 178;
            }
        }

        private double _lastPeerWidth = -1;

        private void PositionStatus()
        {
            if (!_room.IsDirect) return;
            var width = PeerName.Bounds.Width;
            if (Math.Abs(width - _lastPeerWidth) < 0.5) return;
            _lastPeerWidth = width;
            var left = NameLeft + (width > 0 ? (int)Math.Ceiling(width) : 0) + 6;
            PeerStatus.Margin = new Thickness(left, 25, 0, 0);
        }

        private void ApplyLayout()
        {
            if (!_room.IsDirect) return;
            var left = InputLeft;
            var inputOffset = left - 178;

            PeerName.Margin = new Thickness(NameLeft, 21, 0, 0);
            PeerMessage.Margin = new Thickness(NameLeft, _picturesHidden ? 42 : 45, 0, 0);
            _lastPeerWidth = -1;
            PositionStatus();

            ComposerRing.Margin = new Thickness(left, 4, 18, 0);
            ToolbarImage.Margin = new Thickness(left - 1, 31, 0, 0);
            ToolbarBack.Margin = new Thickness(left + 274, 31, 18, 0);
            ComposerShadow.Margin = new Thickness(left, 0, 18, 0);

            Canvas.SetLeft(EmoticonHit, 180 + inputOffset);
            Canvas.SetLeft(StickerHit, 224 + inputOffset);
            Canvas.SetLeft(NudgeHit, 250 + inputOffset);
            Canvas.SetLeft(AttachHit, 370 + inputOffset);

            _senderIndent = _picturesHidden ? 29 : (_peerSmall ? 110 : 182);
            _bulletIndent = _picturesHidden ? 36 : (_peerSmall ? 127 : 199);
            TypingLine.Margin = new Thickness(_bulletIndent, 0, 8, 6);

            _bandWidth = -1;
            UpdateBandArt();
            OnLayoutApplied();
            if (_store != null) Render();
        }

        /// <summary>The phone moves the composer to suit a narrow screen (ConversationWindow.Phone.cs).</summary>
        partial void OnLayoutApplied();

        /// <summary>The phone shows a group's members in the band (ConversationWindow.Phone.cs).</summary>
        partial void OnGroupMembersShown();

        private void ApplyPeerSize()
        {
            if (!_room.IsDirect) return;
            PeerFrameLarge.IsVisible = !_peerSmall;
            PeerFrameSmall.IsVisible = _peerSmall;
            if (_peerSmall)
            {
                // fills the hole of im-peer-frame-small (frame at 37,20; picture 7,6 inside it, 46 square)
                BandAvatarClip.Width = 46;
                BandAvatarClip.Height = 46;
                BandAvatarClip.Margin = new Thickness(44, 26, 0, 0);
            }
            else
            {
                BandAvatarClip.Width = 94;
                BandAvatarClip.Height = 94;
                BandAvatarClip.Margin = new Thickness(47, 29, 0, 0);
            }
            _bandWidth = -1;
            UpdateBandArt();
        }

        private void ApplyMySize()
        {
            if (_mySmall)
            {
                MyTileHost.Width = 80;
                MyTileHost.Height = 70;
                MyTileHost.Margin = new Thickness(22, 0, 0, 4);
                // fills the hole of im-my-tile-small (picture 19,14 inside the tile, 46 square)
                MyAvatarClip.Width = 46;
                MyAvatarClip.Height = 46;
                MyAvatarClip.Margin = new Thickness(19, 14, 0, 0);
                MyFrame.Width = 80;
                MyFrame.Height = 70;
                MyFrame.Source = AppImages.Load("Assets/im-my-tile-small.png");
                MyChrome.Margin = new Thickness(8, 0, 0, 40);
            }
            else
            {
                MyTileHost.Width = 146;
                MyTileHost.Height = 132;
                MyTileHost.Margin = new Thickness(22, 0, 0, 1);
                MyAvatarClip.Width = 94;
                MyAvatarClip.Height = 94;
                MyAvatarClip.Margin = new Thickness(25, 17, 0, 0);
                MyFrame.Width = 146;
                MyFrame.Height = 132;
                MyFrame.Source = AppImages.Load("Assets/im-my-tile.png");
                MyChrome.Margin = new Thickness(8, 0, 0, 99);
            }
            ApplyLayout();
        }

        private void SetPicturesHidden(bool hidden)
        {
            _picturesHidden = hidden;
            SetBandHeight(hidden ? 79 : 135);
            CompactImage.IsVisible = hidden;
            BandImage.IsVisible = !hidden;
            BandAvatarClip.IsVisible = !hidden;
            PeerChevronSmall.IsVisible = !hidden;
            MyTileHost.IsVisible = !hidden;
            MyChrome.IsVisible = !hidden;

            if (hidden)
            {
                PeerFrameLarge.IsVisible = false;
                PeerFrameSmall.IsVisible = false;
            }
            else
            {
                ApplyPeerSize();
            }

            if (!hidden) LoadBandSources();
            ApplyLayout();
            Render();
        }

        // ---------------------------------------------------------------- transcript

        private void Render()
        {
            Transcript.Children.Clear();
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

        private Control BuildMemberList()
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
            var tileSource = AppImages.Load("Assets/im-avatar-small.png");

            for (var i = 0; i < members.Count; i++)
            {
                var y = i * 40;
                var tile = new Image { Source = tileSource, Width = 28, Height = 28, Stretch = Stretch.Uniform };
                RenderOptions.SetBitmapInterpolationMode(tile, BitmapInterpolationMode.HighQuality);
                Canvas.SetLeft(tile, 18);
                Canvas.SetTop(tile, y);
                canvas.Children.Add(tile);

                var avatar = new Image { Width = 20, Height = 20, Stretch = Stretch.UniformToFill, IsVisible = false };
                RenderOptions.SetBitmapInterpolationMode(avatar, BitmapInterpolationMode.HighQuality);
                Canvas.SetLeft(avatar, 22);
                Canvas.SetTop(avatar, y + 4);
                canvas.Children.Add(avatar);
                if (!string.IsNullOrEmpty(members[i].Avatar)) _ = LoadSmallAvatarAsync(avatar, members[i].Avatar);

                var name = new TextBlock
                {
                    Text = MainWindow.Displayable(string.IsNullOrWhiteSpace(members[i].DisplayName) ? members[i].Username : members[i].DisplayName),
                    FontSize = 11,
                    Foreground = BodyBrush,
                    Width = 124,
                    TextTrimming = TextTrimming.CharacterEllipsis,
                    TextWrapping = TextWrapping.NoWrap,
                };
                Canvas.SetLeft(name, 52);
                Canvas.SetTop(name, y + 1);
                canvas.Children.Add(name);

                var status = new WlmText { Text = StatusText(members[i].Status), FontSize = 10, Foreground = QuoteBrush };
                Canvas.SetLeft(status, 52);
                Canvas.SetTop(status, y + 18);
                canvas.Children.Add(status);
            }
            return canvas;
        }

        private async Task LoadSmallAvatarAsync(Image target, string path)
        {
            try
            {
                var bitmap = await AvatarCache.GetAsync(_account.Session.Api, path);
                if (bitmap == null) return;
                target.Source = bitmap;
                target.IsVisible = true;
            }
            catch (Exception ex)
            {
                Log.Write("member avatar " + path + ": " + ex.Message);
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
            MemberPanel.Child = BuildMemberList();
        }

        private void AppendDirectMessage(Message message, bool includeSenderName)
        {
            if (includeSenderName) Add(BuildSenderBlock(message), message);
            if (message.ReplyTo != null && !message.ReplyTo.Deleted) Add(BuildQuoteBlock(message), message);
            if (!string.IsNullOrEmpty(message.Body)) Add(BuildBodyBlock(message, _bulletIndent), message);
            AppendAttachmentBlocks(message, _bulletIndent);
        }

        private void AppendGroupMessage(Message message)
        {
            var sender = message.User != null
                ? (string.IsNullOrWhiteSpace(message.User.DisplayName) ? message.User.Username : message.User.DisplayName)
                : "System";
            var isSelf = message.UserId == _selfId;

            Add(new SelectableTextBlock
            {
                FocusAdorner = null,
                Text = isSelf ? "You say:" : MainWindow.Displayable(sender) + " says:",
                FontSize = 11,
                Foreground = SenderBrush,
                Margin = new Thickness(_senderIndent, 2, 8, 1),
            }, message);

            if (message.ReplyTo != null && !message.ReplyTo.Deleted) Add(BuildQuoteBlock(message), message);
            if (!string.IsNullOrEmpty(message.Body)) Add(BuildBodyBlock(message, _bulletIndent), message);
            AppendAttachmentBlocks(message, _bulletIndent);
        }

        /// <summary>Every block carries its message for the Reply/Edit/Delete/Copy menu.</summary>
        private void Add(Control block, Message message)
        {
            block.Tag = message;
            if (message != null)
            {
                block.ContextRequested += (s, e) =>
                {
                    e.Handled = true;
                    ShowMessageMenu(block, message);
                };
            }
            Transcript.Children.Add(block);
        }

        private Control BuildSenderBlock(Message message)
        {
            var sender = message.User != null
                ? (string.IsNullOrWhiteSpace(message.User.DisplayName) ? message.User.Username : message.User.DisplayName)
                : (message.UserId == _selfId && _account.Me != null
                    ? (string.IsNullOrWhiteSpace(_account.Me.DisplayName) ? _account.Me.Username : _account.Me.DisplayName)
                    : "System");

            return new TextBlock
            {
                Text = MainWindow.Displayable(sender) + " says:",
                FontSize = 11,
                Foreground = SenderBrush,
                Margin = new Thickness(_senderIndent, 4, 8, 1),
            };
        }

        private Control BuildQuoteBlock(Message message)
        {
            return new SelectableTextBlock
            {
                FocusAdorner = null,
                Text = "↳ " + ReplyAuthor(message.ReplyTo) + ": " + Truncate(message.ReplyTo.Body, 70),
                FontSize = 11,
                Foreground = QuoteBrush,
                Margin = new Thickness(_bulletIndent, 0, 8, 1),
                TextTrimming = TextTrimming.CharacterEllipsis,
            };
        }

        /// <summary>Bullet and body; wrapped lines hang in the 19 px text column after the bullet.</summary>
        private Control BuildBodyBlock(Message message, double left)
        {
            var grid = new Grid { Margin = new Thickness(left, 0, 8, 2) };
            grid.Children.Add(new TextBlock
            {
                Text = "•",
                FontSize = 12,
                Foreground = BodyBrush,
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Top,
            });

            var text = new SelectableTextBlock
            {
                FocusAdorner = null,
                FontSize = 12,
                Foreground = BodyBrush,
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(19, 0, 0, 0),
                Inlines = new InlineCollection(),
            };

            foreach (var segment in EmoticonTable.Parse(message.Body ?? string.Empty))
            {
                if (!segment.IsEmoticon)
                {
                    AppendTextWithLinks(text.Inlines, segment.Text);
                    continue;
                }
                var image = EmoticonPicker.Image(segment.Emoticon);
                if (image == null)
                {
                    text.Inlines.Add(new Run(segment.Emoticon));
                    continue;
                }
                var emoticon = new Image { Source = image, Width = 19, Height = 19, Margin = new Thickness(1, 0, 1, -4) };
                RenderOptions.SetBitmapInterpolationMode(emoticon, BitmapInterpolationMode.HighQuality);
                text.Inlines.Add(new InlineUIContainer(emoticon));
            }

            if (message.IsEdited)
            {
                text.Inlines.Add(new Run("  (edited)") { FontSize = 10, Foreground = SystemBrush });
            }

            grid.Children.Add(text);
            return grid;
        }

        /// <summary>Web addresses are clickable, as in the client.</summary>
        private static void AppendTextWithLinks(InlineCollection inlines, string text)
        {
            var index = 0;
            while (index < text.Length)
            {
                var start = IndexOfLink(text, index);
                if (start < 0)
                {
                    inlines.Add(new Run(text.Substring(index)));
                    return;
                }
                if (start > index) inlines.Add(new Run(text.Substring(index, start - index)));
                var end = start;
                while (end < text.Length && !char.IsWhiteSpace(text[end])) end++;
                var url = text.Substring(start, end - start).TrimEnd('.', ',', ')', '!', '?');
                end = start + url.Length;

                var link = new TextBlock
                {
                    Text = url,
                    FontSize = 12,
                    Foreground = FileBrush,
                    TextDecorations = TextDecorations.Underline,
                    Cursor = new Cursor(StandardCursorType.Hand),
                };
                link.PointerReleased += (s, e) =>
                {
                    if (e.InitialPressMouseButton != MouseButton.Left) return;
                    e.Handled = true;
                    MainWindow.Open(url);
                };
                inlines.Add(new InlineUIContainer(link) { BaselineAlignment = BaselineAlignment.TextBottom });
                index = end;
            }
        }

        private static int IndexOfLink(string text, int from)
        {
            var http = text.IndexOf("http://", from, StringComparison.OrdinalIgnoreCase);
            var https = text.IndexOf("https://", from, StringComparison.OrdinalIgnoreCase);
            if (http < 0) return https;
            if (https < 0) return http;
            return Math.Min(http, https);
        }

        private string ReplyAuthor(ReplyRef reply)
        {
            if (reply == null) return "Message";
            if (reply.UserId == _selfId) return "You";
            var member = (_room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m != null && m.Id == reply.UserId);
            if (member == null) return "Message";
            return MainWindow.Displayable(string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
        }

        private static string Truncate(string text, int max)
        {
            if (string.IsNullOrEmpty(text)) return string.Empty;
            text = text.Replace("\r", " ").Replace("\n", " ");
            return text.Length <= max ? text : text.Substring(0, max - 1) + "…";
        }

        private void OnMessageAdded(Message message)
        {
            if (message == null || message.RoomId != _room.Id || _store == null) return;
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
            // A message from the peer ends their typing line at once.
            if (message.UserId != _selfId && _typingText != null)
            {
                _typingText = null;
                _typingTimer.Stop();
                UpdateHint();
            }
            ScrollToEnd();
        }

        // ---------------------------------------------------------------- nudges and calls

        private void OnNudged(string roomId, string userId)
        {
            if (roomId != _room.Id) return;
            Sounds.Play("nudge.wma");
            Shake();
            if (userId != _selfId) AddSystemLine(MemberName(userId) + " has just sent you a nudge!");
        }

        private async void OnNudgeClick(Control anchor)
        {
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

        /// <summary>The client shakes the conversation on a nudge.</summary>
        private void Shake()
        {
            var xs = new double[] { 0, -14, 14, -10, 10, -6, 6, -3, 3, 0 };
            var started = DateTime.UtcNow;
            var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(15) };
            timer.Tick += (s, e) =>
            {
                var t = (DateTime.UtcNow - started).TotalMilliseconds / 45.0;
                var i = (int)Math.Floor(t);
                if (i >= xs.Length - 1)
                {
                    Shift.X = 0;
                    timer.Stop();
                    return;
                }
                var f = t - i;
                Shift.X = xs[i] + (xs[i + 1] - xs[i]) * f;
            };
            timer.Start();
        }

        private void AddSystemLine(string text)
        {
            Add(new SelectableTextBlock
            {
                FocusAdorner = null,
                Text = text,
                FontSize = 11,
                FontStyle = FontStyle.Italic,
                Foreground = SystemBrush,
                Margin = new Thickness(_bulletIndent, 2, 8, 2),
                TextWrapping = TextWrapping.Wrap,
            }, null);
            ScrollToEnd();
        }

        private async void OnCallClick(Control anchor)
        {
            try
            {
                StartedCall?.Invoke(_room, _peerName);
                await _account.Session.Realtime.CallStartAsync(_room.Id);
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not start the call: " + ex.Message;
            }
        }

        // ---------------------------------------------------------------- attachments

        private static string MimeFor(string path)
        {
            switch (Path.GetExtension(path).ToLowerInvariant())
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

        private async void OnAttachClick(Control anchor)
        {
            var path = await PickFileAsync("Send a file", false);
            if (path != null) await SendFileAsync(path);
        }

        private async Task SendFileAsync(string path)
        {
            var name = Path.GetFileName(path);
            StatusLine.Text = "Sending " + name + "...";
            try
            {
                using (var stream = File.OpenRead(path))
                {
                    var message = await _account.Session.Api.UploadAttachmentAsync(_room.Id, stream, name, MimeFor(path));
                    if (message != null) StatusLine.Text = string.Empty;
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not send " + name + ": " + ex.Message;
            }
        }

        private void AppendAttachmentBlocks(Message message, double left)
        {
            if (message.Attachments == null) return;
            foreach (var attachment in message.Attachments)
            {
                if (attachment == null) continue;
                if (attachment.IsImage && StickerService.StickerIdFromFileName(attachment.Filename) != null)
                {
                    // A server sticker: no frame, a fixed size, and it plays.
                    var sticker = new AnimatedPicture
                    {
                        Width = 140,
                        Height = 140,
                        HorizontalAlignment = HorizontalAlignment.Left,
                        Margin = new Thickness(left + 19, 2, 8, 2),
                    };
                    var stickerAttachment = attachment;
                    Add(sticker, message);
                    _ = LoadStickerAsync(stickerAttachment, sticker);
                }
                else if (attachment.IsImage)
                {
                    var image = new Image
                    {
                        MaxWidth = 240,
                        MaxHeight = 200,
                        Stretch = Stretch.Uniform,
                        HorizontalAlignment = HorizontalAlignment.Left,
                        Margin = new Thickness(left + 19, 2, 8, 2),
                        Cursor = new Cursor(StandardCursorType.Hand),
                    };
                    RenderOptions.SetBitmapInterpolationMode(image, BitmapInterpolationMode.HighQuality);
                    var captured = attachment;
                    image.PointerReleased += (s, e) =>
                    {
                        if (e.InitialPressMouseButton == MouseButton.Left) _ = SaveAndOpenAsync(captured);
                    };
                    Add(image, message);
                    _ = LoadAttachmentImageAsync(attachment, image);
                }
                else
                {
                    var row = new TextBlock
                    {
                        Text = attachment.Filename + "   (" + FormatSize(attachment.Size) + ")",
                        FontSize = 12,
                        Foreground = FileBrush,
                        TextDecorations = TextDecorations.Underline,
                        Margin = new Thickness(left + 19, 1, 8, 1),
                        Cursor = new Cursor(StandardCursorType.Hand),
                        HorizontalAlignment = HorizontalAlignment.Left,
                    };
                    var captured = attachment;
                    row.PointerReleased += (s, e) =>
                    {
                        if (e.InitialPressMouseButton == MouseButton.Left) _ = SaveAndOpenAsync(captured);
                    };
                    Add(row, message);
                }
            }
        }

        /// <summary>Saves an attachment to ~/Downloads and opens it with the desktop's default app.</summary>
        private async Task SaveAndOpenAsync(Attachment attachment)
        {
            try
            {
                var bytes = await _account.Session.Api.DownloadAttachmentAsync(attachment.Id);
                if (bytes == null) return;
                var folder = Environment.GetEnvironmentVariable("XDG_DOWNLOAD_DIR");
                if (string.IsNullOrEmpty(folder))
                    folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
                Directory.CreateDirectory(folder);
                var name = Path.GetFileName(string.IsNullOrWhiteSpace(attachment.Filename) ? attachment.Id : attachment.Filename);
                var path = Path.Combine(folder, name);
                var stem = Path.GetFileNameWithoutExtension(name);
                var ext = Path.GetExtension(name);
                for (var i = 1; File.Exists(path); i++) path = Path.Combine(folder, stem + " (" + i + ")" + ext);
                await File.WriteAllBytesAsync(path, bytes);
                StatusLine.Text = "Saved to " + path;
                MainWindow.Open(path);
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not save the file: " + ex.Message;
            }
        }

        private async Task LoadAttachmentImageAsync(Attachment attachment, Image target)
        {
            try
            {
                var bytes = await _account.Session.Api.DownloadAttachmentAsync(attachment.Id);
                if (bytes == null || bytes.Length == 0) return;
                Bitmap image;
                using (var stream = new MemoryStream(bytes)) image = new Bitmap(stream);
                target.Source = image;
                var scale = Math.Min(1.0, Math.Min(240.0 / image.PixelSize.Width, 200.0 / image.PixelSize.Height));
                target.Width = Math.Max(1, image.PixelSize.Width * scale);
                target.Height = Math.Max(1, image.PixelSize.Height * scale);
                ScrollToEnd();
            }
            catch (Exception)
            {
                target.IsVisible = false;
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
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, attachment);
                if (!await target.SetBytesAsync(bytes)) target.IsVisible = false;
                else ScrollToEnd();
            }
            catch (Exception)
            {
                target.IsVisible = false;
            }
        }

        // ---------------------------------------------------------------- stickers and GIFs

        private void OnStickerClick(Control anchor)
        {
            if (StickerPopup.IsOpen)
            {
                StickerPopup.IsOpen = false;
                return;
            }
            var stickers = StickerService.For(_account.Session.Api);
            StickerPopup.Child = new StickerPicker(stickers, s => _ = SendStickerAsync(stickers, s), g => _ = SendGifAsync(stickers, g));
            StickerPopup.PlacementTarget = StickerHit;
            StickerPopup.IsOpen = true;
        }

        private async Task SendStickerAsync(StickerService stickers, Sticker sticker)
        {
            StickerPopup.IsOpen = false;
            var reply = _replyTo;
            try
            {
                var sealedBytes = await stickers.SendAsync(_room.Id, sticker, reply == null ? null : reply.Id);
                if (sealedBytes != null)
                {
                    // An encrypted chat: the sticker goes sealed, like any picture, under the same name.
                    using (var stream = new MemoryStream(sealedBytes))
                        await _account.Session.SendFileAsync(_room.Id, stream, sticker.FileName, "image/webp");
                    await stickers.UsedAsync(sticker.Id);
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
            StickerPopup.IsOpen = false;
            if (gif.Full == null) return;
            StatusLine.Text = "Sending...";
            try
            {
                var bytes = await stickers.PictureAsync(gif.Full.Url);
                using (var stream = new MemoryStream(bytes))
                    await _account.Session.SendFileAsync(_room.Id, stream, gif.FileName, gif.Full.Mime ?? "image/gif");
                Sounds.Play("outgoing.wma");
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                StatusLine.Text = "GIF not sent: " + ex.Message;
            }
        }

        // ---------------------------------------------------------------- emoticons

        private void OnEmoticonClick(Control anchor)
        {
            if (EmoticonPopup.IsOpen)
            {
                EmoticonPopup.IsOpen = false;
                return;
            }
            EmoticonPopup.Child = EmoticonPicker.Build(code =>
            {
                EmoticonPopup.IsOpen = false;
                InsertEmoticon(code);
            });
            EmoticonPopup.PlacementTarget = EmoticonHit;
            EmoticonPopup.IsOpen = true;
        }

        private void InsertEmoticon(string code)
        {
            if (string.IsNullOrEmpty(code)) return;
            var text = Composer.Text ?? string.Empty;
            var position = Math.Min(Composer.CaretIndex, text.Length);
            Composer.Text = text.Insert(position, code);
            Composer.CaretIndex = position + code.Length;
            Composer.Focus();
        }

        private void ScrollToEnd()
        {
            Dispatcher.UIThread.Post(() => TranscriptScroll.ScrollToEnd(), DispatcherPriority.Background);
        }

        // ---------------------------------------------------------------- sending

        private async void OnComposerKeyDown(object sender, KeyEventArgs e)
        {
            if (e.Key == Key.Enter && (e.KeyModifiers & KeyModifiers.Shift) == 0)
            {
                e.Handled = true;
                await SendAsync();
            }
            else if (e.Key == Key.Escape)
            {
                e.Handled = true;
                CancelReplyEdit();
            }
            else if (e.Key == Key.Up && string.IsNullOrEmpty(Composer.Text) && _editing == null)
            {
                // Up in an empty composer edits my last message.
                var last = _store == null ? null : _store.Messages.LastOrDefault(m => m.RoomId == _room.Id && m.UserId == _selfId && !string.IsNullOrEmpty(m.Body));
                if (last != null)
                {
                    e.Handled = true;
                    BeginEdit(last);
                }
            }
            else if (e.Key == Key.V && (e.KeyModifiers & KeyModifiers.Control) != 0)
            {
                if (await TryPasteImageOrFilesAsync()) e.Handled = true;
            }
        }

        /// <summary>Pasting a picture or copied files sends them, as on Windows.</summary>
        private async Task<bool> TryPasteImageOrFilesAsync()
        {
            try
            {
                var clipboard = Clipboard;
                if (clipboard == null) return false;
                var formats = await clipboard.GetFormatsAsync();
                if (formats == null) return false;

                foreach (var format in new[] { "image/png", "PNG", "image/jpeg" })
                {
                    if (!formats.Contains(format)) continue;
                    var data = await clipboard.GetDataAsync(format) as byte[];
                    if (data == null || data.Length == 0) continue;
                    StatusLine.Text = "Sending image...";
                    using (var stream = new MemoryStream(data))
                    {
                        var message = await _account.Session.Api.UploadAttachmentAsync(_room.Id, stream,
                            format.Contains("jpeg") ? "clipboard.jpg" : "clipboard.png",
                            format.Contains("jpeg") ? "image/jpeg" : "image/png");
                        if (message != null) StatusLine.Text = string.Empty;
                    }
                    return true;
                }

                if (formats.Contains(DataFormats.Files))
                {
                    var files = await clipboard.GetDataAsync(DataFormats.Files) as IEnumerable<IStorageItem>;
                    var paths = files == null ? new List<string>() : files.Select(f => f.TryGetLocalPath()).Where(p => p != null && File.Exists(p)).ToList();
                    if (paths.Count > 0)
                    {
                        foreach (var path in paths) await SendFileAsync(path);
                        return true;
                    }
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not paste: " + ex.Message;
            }
            return false;
        }

        private string MemberName(string userId)
        {
            if (string.IsNullOrEmpty(userId)) return "Someone";
            if (userId == _selfId)
            {
                var me = _account.Me;
                return me == null ? "You" : MainWindow.Displayable(string.IsNullOrWhiteSpace(me.DisplayName) ? me.Username : me.DisplayName);
            }
            var member = (_room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m != null && m.Id == userId);
            if (member != null)
                return MainWindow.Displayable(string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
            return _room.IsDirect ? _peerName : "Someone";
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
            Composer.Text = string.Empty;
            try
            {
                await _account.Session.SendMessageAsync(_room.Id, text, reply == null ? null : reply.Id);
                _replyTo = null;
                UpdateHint();
                Sounds.Play("outgoing.wma");
                StatusLine.Text = string.Empty;
            }
            catch (Exception ex)
            {
                _replyTo = reply;
                StatusLine.Text = "Message not sent: " + ex.Message;
                if (string.IsNullOrEmpty(Composer.Text)) Composer.Text = text;
                UpdateHint();
            }
        }

        private async Task SaveEditAsync(string text)
        {
            var editing = _editing;
            if (editing == null) return;
            try
            {
                var updated = await _account.Session.Api.EditMessageAsync(editing.Id, text);
                if (updated != null) _store.AddOrUpdate(updated);
                _editing = null;
                Composer.Text = string.Empty;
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
            if (wasEditing) Composer.Text = string.Empty;
            UpdateHint();
        }

        private async Task DeleteMessageAsync(Message message)
        {
            if (message == null) return;
            if (!await Dialogs.ConfirmAsync(this, "Delete message", "Delete this message?")) return;
            try
            {
                await _account.Session.Api.DeleteMessageAsync(message.Id);
                _store?.Remove(message.Id);
                Render();
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not delete the message: " + ex.Message;
            }
        }

        private void ShowMessageMenu(Control block, Message message)
        {
            var own = message.UserId == _selfId && !message.IsSystemText;
            var menu = new ContextMenu();

            if (!message.IsSystemText)
            {
                var reply = new MenuItem { Header = "Reply" };
                reply.Click += (s, e) => BeginReply(message);
                menu.Items.Add(reply);
            }
            if (own)
            {
                var edit = new MenuItem { Header = "Edit" };
                edit.Click += (s, e) => BeginEdit(message);
                menu.Items.Add(edit);
                var delete = new MenuItem { Header = "Delete" };
                delete.Click += async (s, e) => await DeleteMessageAsync(message);
                menu.Items.Add(delete);
            }
            if (menu.Items.Count > 0) menu.Items.Add(new Separator());

            var copy = new MenuItem { Header = "Copy" };
            copy.Click += async (s, e) =>
            {
                var selected = FindSelection(block);
                var text = string.IsNullOrEmpty(selected) ? (message.Body ?? string.Empty) : selected;
                if (text.Length > 0 && Clipboard != null) await Clipboard.SetTextAsync(text);
            };
            menu.Items.Add(copy);
            menu.Open(block);
        }

        private static string FindSelection(Control block)
        {
            var selectable = block as SelectableTextBlock
                             ?? (block as Panel)?.Children.OfType<SelectableTextBlock>().FirstOrDefault();
            return selectable == null ? null : selectable.SelectedText;
        }

        // ---------------------------------------------------------------- typing

        private async void OnComposerChanged(object sender, TextChangedEventArgs e)
        {
            if (_typingDelay != null)
            {
                _typingDelay.Cancel();
                _typingDelay = null;
            }

            var typing = !string.IsNullOrEmpty(Composer.Text);
            // Only tell the server when the state flips, not on every key.
            if (typing != _typingSent)
            {
                _typingSent = typing;
                try { await _account.Session.Realtime.SetTypingAsync(_room.Id, typing); }
                catch (Exception) { }
            }
            if (!typing) return;

            _typingDelay = new CancellationTokenSource();
            var token = _typingDelay.Token;
            try
            {
                await Task.Delay(3000, token);
                _typingSent = false;
                await _account.Session.Realtime.SetTypingAsync(_room.Id, false);
            }
            catch (Exception)
            {
            }
        }

        private void OnTypingChanged(string roomId, string userId, bool typing)
        {
            if (roomId != _room.Id || userId == _selfId) return;
            var who = _room.IsDirect ? _peerName : MemberName(userId);
            _typingText = typing ? who + " is writing a message..." : null;
            _typingTimer.Stop();
            if (typing) _typingTimer.Start();
            UpdateHint();
        }

        private void UpdateHint()
        {
            string hint = null;
            if (_editing != null)
                hint = "Editing message — Enter saves, Esc cancels";
            else if (_replyTo != null)
                hint = "Replying to " + MessageAuthor(_replyTo) + ": " + Truncate(_replyTo.Body ?? string.Empty, 40) + "   (Esc cancels)";
            else if (!string.IsNullOrEmpty(_typingText))
                hint = _typingText;

            TypingLine.Text = hint ?? string.Empty;
            TypingLine.IsVisible = hint != null;
            Transcript.Margin = new Thickness(0, 4, 0, hint != null ? 18 : 0);
            if (hint != null) ScrollToEnd();
        }

        private string MessageAuthor(Message message)
        {
            if (message == null) return "Message";
            if (message.UserId == _selfId) return "You";
            if (message.User != null)
                return MainWindow.Displayable(string.IsNullOrWhiteSpace(message.User.DisplayName) ? message.User.Username : message.User.DisplayName);
            return ReplyAuthor(new ReplyRef { UserId = message.UserId });
        }

        private void OnConnectionChanged(RealtimeState state)
        {
            StatusLine.Text = state == RealtimeState.Open
                ? string.Empty
                : (state == RealtimeState.Closed ? "Disconnected." : "Reconnecting...");
        }

        private void OnClosingWindow(object sender, WindowClosingEventArgs e)
        {
            if (_closing) return;
            _closing = true;
            if (_account == null) return;
            Unsubscribe();
            EmoticonPopup.IsOpen = false;
            _typingDelay?.Cancel();
            if (_typingSent)
            {
                try { _ = _account.Session.Realtime.SetTypingAsync(_room.Id, false); } catch (Exception) { }
            }
            try { _account.Session.CloseRoom(_room.Id); } catch (Exception) { }
        }

        private void UpdatePeerStatus()
        {
            var peer = PeerMember();
            if (peer == null)
            {
                PeerStatus.Text = _room.Members == null ? string.Empty : _room.Members.Count + " members";
                OnGroupMembersShown();
                return;
            }
            PeerStatus.Text = StatusText(peer.Status ?? PresenceStatus.Offline);
            PeerMessage.Text = MainWindow.Displayable(peer.StatusMessage ?? string.Empty);
            _lastPeerWidth = -1;
            PositionStatus();
        }
    }
}
