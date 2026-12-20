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
using Avalonia.VisualTree;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One conversation, as the DesktopA board draws it: the blue word strip, the sky band with the
    /// peer's framed tile (1:1) or the member column (groups), a bubble transcript with "says:" lines,
    /// reply quotes, reactions and read-by lines, and the composer with its word toolbar.
    /// </summary>
    public partial class ConversationWindow : Window
    {
        private static readonly string[] QuickReactions = { "👍", "❤️", "😂", "😮", "😢", "🙏" };

        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _peerName;
        private readonly string _selfId;
        private MessageStore _store;
        private readonly HashSet<string> _shown = new HashSet<string>(StringComparer.Ordinal);
        private readonly List<Border> _bubbles = new List<Border>();
        private CancellationTokenSource _typingDelay;
        private bool _closing;
        private string _lastSender;
        private Message _replyTo;
        private Message _editing;
        private string _typingText;
        private bool _typingSent;
        private readonly DispatcherTimer _typingTimer;
        private string _nudgeOnOpenFrom;
        private bool _opened;
        private FramedTile _peerTile;
        private Control _readLine;
        private string _filter = string.Empty;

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

            if (!room.IsDirect)
            {
                Width = 528;
                Height = 560;
                BandCanvas.IsVisible = false;
                MemberPanel.IsVisible = true;
                InviteHit.IsVisible = true;
                Composer.Watermark = "Type a message";
            }
            else
            {
                _peerTile = new FramedTile(88);
                PeerTileHost.Child = _peerTile;
                _peerTile.SetName(_peerName);
            }

            Title = _peerName + " - Conversation";
            PeerName.Text = _peerName;
            LockLine.IsVisible = room.Encrypted;
            UpdatePeerStatus();
            UpdatePins();

            Opened += async (s, e) =>
            {
                _opened = true;
                Composer.Focus();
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
            Activated += (s, e) => MarkRead();
            Closing += OnClosingWindow;
            Deactivated += (s, e) => { EmoticonPopup.IsOpen = false; StickerPopup.IsOpen = false; };

            Composer.TextChanged += OnComposerChanged;
            Composer.AddHandler(KeyDownEvent, OnComposerKeyDown, RoutingStrategies.Tunnel);
            SendButton.Click += async (s, e) => await SendAsync();
            ReplyClose.Click += (s, e) => CancelReplyEdit();

            CallHit.Click += (s, e) => OnCallClick(CallHit);
            SharedHit.Click += (s, e) => ShowShared();
            PinsHit.Click += (s, e) => ShowPinsMenu();
            SearchHit.Click += (s, e) => ToggleSearch(true);
            SearchClose.Click += (s, e) => ToggleSearch(false);
            SearchBox.TextChanged += (s, e) => { _filter = (SearchBox.Text ?? string.Empty).Trim(); Render(); };
            SearchBox.KeyDown += (s, e) => { if (e.Key == Key.Escape) ToggleSearch(false); };
            InviteHit.Click += async (s, e) => await AddPeopleAsync();
            PeerMenuHit.Click += (s, e) => OnPeerMenuClick(PeerMenuHit);
            PeerTileHost.PointerReleased += (s, e) => OnPeerMenuClick(PeerTileHost);
            PinnedLine.PointerReleased += (s, e) => ShowPinsMenu();
            EmoticonHit.Click += (s, e) => OnStickerClick(EmoticonHit);
            NudgeHit.Click += (s, e) => OnNudgeClick(NudgeHit);
            AttachHit.Click += (s, e) => OnAttachClick(AttachHit);
            TranscriptScroll.SizeChanged += (s, e) => FitBubbles();
            KeyDown += (s, e) =>
            {
                if (e.Key == Key.F && (e.KeyModifiers & KeyModifiers.Control) != 0) { ToggleSearch(true); e.Handled = true; }
            };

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
            HearthResources.Changed += OnLookChanged;
        }

        public Room Room { get { return _room; } }

        private TranslateTransform Shift { get { return (TranslateTransform)Root.RenderTransform; } }

        /// <summary>Set from --attach: sends that file once the room is open.</summary>
        public string AttachOnOpen { get; set; }

        /// <summary>Raised when Call is used; the shell opens the call window.</summary>
        public event Action<Room, string> StartedCall;

        /// <summary>Opened because of a nudge: shake and print the line once the transcript is up.</summary>
        public void ShowNudgeOnOpen(string userId)
        {
            if (_opened && _store != null) OnNudged(_room.Id, userId);
            else _nudgeOnOpenFrom = userId;
        }

        private void OnLookChanged()
        {
            if (_closing) return;
            Render();
            if (!_room.IsDirect) RebuildMemberPanel();
        }

        private async Task OpenAsync()
        {
            try
            {
                _store = await _account.Session.OpenRoomAsync(_room.Id);
                Subscribe();
                Render();
                if (!_room.IsDirect) RebuildMemberPanel();
                MarkRead();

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

        private void MarkRead()
        {
            if (_store == null || _account == null) return;
            try { _ = _account.Session.Api.MarkReadAsync(_room.Id); } catch (Exception) { }
        }

        private async Task LoadAvatarsAsync()
        {
            var peer = PeerMember();
            if (_peerTile != null && peer != null && !string.IsNullOrEmpty(peer.Avatar))
            {
                try { _peerTile.SetPicture(await AvatarCache.GetAsync(_account.Session.Api, peer.Avatar)); }
                catch (Exception ex) { Log.Write("avatar: " + ex.Message); }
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
            session.RoomChanged += OnRoomChangedAny;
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
            session.RoomChanged -= OnRoomChangedAny;
            HearthResources.Changed -= OnLookChanged;
        }

        // Session events arrive on the socket thread.
        private void OnMessageAddedAny(Message m) { Dispatcher.UIThread.Post(() => OnMessageAdded(m)); }
        private void OnMessageUpdatedAny(Message m) { Dispatcher.UIThread.Post(() => { if (m != null && m.RoomId == _room.Id) Render(); }); }
        private void OnMessageRemovedAny(string roomId, string id) { Dispatcher.UIThread.Post(() => { if (roomId == _room.Id) Render(); }); }
        private void OnTypingChangedAny(string roomId, string userId, bool typing) { Dispatcher.UIThread.Post(() => OnTypingChanged(roomId, userId, typing)); }
        private void OnConnectionChangedAny(RealtimeState state) { Dispatcher.UIThread.Post(() => OnConnectionChanged(state)); }
        private void OnNudgedAny(string roomId, string userId) { Dispatcher.UIThread.Post(() => OnNudged(roomId, userId)); }
        private void OnRoomChangedAny(Room room)
        {
            if (room == null || room.Id != _room.Id) return;
            Dispatcher.UIThread.Post(() =>
            {
                if (room.Members != null) _room.Members = room.Members;
                if (room.Name != null) _room.Name = room.Name;
                _room.Pinned = room.Pinned;
                _room.Reads = room.Reads;
                _room.CreatedBy = room.CreatedBy ?? _room.CreatedBy;
                if (!_room.IsDirect && !string.IsNullOrWhiteSpace(room.Name)) Title = MainWindow.Displayable(room.Name) + " - Conversation";
                UpdatePins();
                if (!_room.IsDirect) RebuildMemberPanel();
                UpdateReadLine();
            });
        }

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

        // ---------------------------------------------------------------- strip, menus

        private void OnPeerMenuClick(Control anchor)
        {
            var menu = new ContextMenu { Placement = PlacementMode.Bottom };
            if (_room.IsDirect)
            {
                var block = new MenuItem { Header = "Block" };
                block.Classes.Add("danger");
                block.Click += async (s, e) =>
                {
                    var peer = PeerMember();
                    if (peer == null) return;
                    if (!await Dialogs.ConfirmAsync(this, "Block " + _peerName + "?", null, "Block", true)) return;
                    try { await _account.Session.Api.BlockAsync(peer.Id); }
                    catch (Exception ex) { StatusLine.Text = "Could not block: " + ex.Message; }
                };
                menu.Items.Add(Item(_room.IsMuted(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()) ? "Unmute" : "Mute", async () => await ToggleMuteAsync()));
                menu.Items.Add(Item("Archive", async () => await ArchiveAsync()));
                menu.Items.Add(new Separator());
                menu.Items.Add(block);
            }
            else
            {
                foreach (var item in GroupActions()) menu.Items.Add(item);
            }
            menu.Open(anchor);
        }

        private static MenuItem Item(string header, Action action)
        {
            var item = new MenuItem { Header = header };
            item.Click += (s, e) => action();
            return item;
        }

        private IEnumerable<Control> GroupActions()
        {
            yield return Item(_room.IsMuted(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()) ? "Unmute" : "Mute", async () => await ToggleMuteAsync());
            yield return Item("Archive", async () => await ArchiveAsync());
            var leave = Item("Leave group", async () => await LeaveAsync());
            leave.Classes.Add("danger");
            yield return new Separator();
            yield return leave;
        }

        private async Task ToggleMuteAsync()
        {
            try
            {
                var muted = _room.IsMuted(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());
                var updated = await _account.Session.Api.SetRoomMutedAsync(_room.Id, muted ? (long?)null : 0);
                if (updated != null) _room.MutedUntil = updated.MutedUntil;
            }
            catch (Exception ex) { StatusLine.Text = "Could not change: " + ex.Message; }
        }

        private async Task ArchiveAsync()
        {
            try
            {
                await _account.Session.Api.ArchiveRoomAsync(_room.Id, true);
                Close();
            }
            catch (Exception ex) { StatusLine.Text = "Could not archive: " + ex.Message; }
        }

        private async Task LeaveAsync()
        {
            if (!await Dialogs.ConfirmAsync(this, "Leave " + _peerName + "?", null, "Leave", true)) return;
            try
            {
                await _account.Session.Api.LeaveRoomAsync(_room.Id);
                Close();
            }
            catch (Exception ex) { StatusLine.Text = "Could not leave: " + ex.Message; }
        }

        private async Task RenameAsync()
        {
            var name = await Dialogs.AskTextAsync(this, "Rename group", _room.Name, "Group name");
            if (name == null) return;
            var topic = await Dialogs.AskTextAsync(this, "Topic", _room.Topic, "Topic");
            try
            {
                var updated = await _account.Session.Api.UpdateRoomAsync(_room.Id, name.Trim(), topic == null ? null : topic.Trim());
                if (updated != null) OnRoomChangedAny(updated);
            }
            catch (Exception ex) { StatusLine.Text = "Could not rename: " + ex.Message; }
        }

        private async Task AddPeopleAsync()
        {
            try
            {
                var api = _account.Session.Api;
                var list = await api.GetContactsAsync();
                var users = await api.GetUsersAsync();
                var inRoom = new HashSet<string>((_room.Members ?? new List<RoomMember>()).Where(m => m != null).Select(m => m.Id));
                var ids = new HashSet<string>(list.Contacts ?? new List<string>());
                var candidates = users.Where(u => u != null && ids.Contains(u.Id) && !inRoom.Contains(u.Id))
                    .OrderBy(u => u.DisplayName ?? u.Username, StringComparer.CurrentCultureIgnoreCase).ToList();
                var picked = await Dialogs.PickAsync(this, "Add people", candidates, u => MainWindow.Displayable(string.IsNullOrWhiteSpace(u.DisplayName) ? u.Username : u.DisplayName), true, "Add");
                if (picked.Count == 0) return;
                var added = await api.AddMembersAsync(_room.Id, picked.Select(u => u.Id));
                if (added != null && added.Room != null) OnRoomChangedAny(added.Room);
            }
            catch (Exception ex) { StatusLine.Text = "Could not add people: " + ex.Message; }
        }

        private async Task ChangeGroupPictureAsync()
        {
            var path = await PickFileAsync("Group picture", true);
            if (path == null) return;
            try
            {
                using (var stream = File.OpenRead(path))
                    await _account.Session.Api.UploadRoomAvatarAsync(_room.Id, stream, Path.GetFileName(path), MimeFor(path));
            }
            catch (Exception ex) { StatusLine.Text = "Could not change the picture: " + ex.Message; }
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
            return files[0].TryGetLocalPath();
        }

        private RoomMember PeerMember()
        {
            return (_room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m != null && m.Id != _selfId);
        }

        // ---------------------------------------------------------------- pins, search, shared

        private void UpdatePins()
        {
            var pins = _room.Pinned ?? new List<Message>();
            PinsHit.Content = pins.Count > 0 ? "Pins (" + pins.Count + ")" : "Pins";
            var last = pins.LastOrDefault();
            PinnedLine.IsVisible = last != null;
            if (last != null) PinnedText.Text = "Pinned: \u201C" + Truncate(last.Body ?? "Attachment", 60) + "\u201D ▾";
        }

        private void ShowPinsMenu()
        {
            var pins = _room.Pinned ?? new List<Message>();
            var menu = new ContextMenu { Placement = PlacementMode.Bottom };
            if (pins.Count == 0) menu.Items.Add(new MenuItem { Header = "No pinned messages", IsEnabled = false });
            foreach (var pin in pins)
            {
                var p = pin;
                var item = new MenuItem { Header = MessageAuthor(p) + ": " + Truncate(p.Body ?? "Attachment", 50) };
                var sub = new MenuItem { Header = "Unpin" };
                sub.Click += async (s, e) => await TogglePinAsync(p);
                item.Items.Add(sub);
                menu.Items.Add(item);
            }
            menu.Open(PinsHit);
        }

        private async Task TogglePinAsync(Message message)
        {
            try
            {
                var pins = await _account.Session.Api.TogglePinAsync(message.Id);
                _room.Pinned = pins;
                UpdatePins();
            }
            catch (Exception ex) { StatusLine.Text = "Could not pin: " + ex.Message; }
        }

        private void ToggleSearch(bool open)
        {
            SearchBar.IsVisible = open;
            if (open) { SearchBox.Focus(); return; }
            if (SearchBox.Text != string.Empty) SearchBox.Text = string.Empty;
            Composer.Focus();
        }

        private void ShowShared()
        {
            var window = new SharedMediaWindow(_account, _room, _peerName, SaveAndOpenAsync);
            window.Show(this);
        }

        // ---------------------------------------------------------------- group member column

        private void RebuildMemberPanel()
        {
            MemberStack.Children.Clear();
            var members = (_room.Members ?? new List<RoomMember>())
                .Where(m => m != null)
                .OrderBy(m => m.Id == _selfId ? 1 : 0)
                .ThenBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase)
                .ToList();

            foreach (var member in members)
            {
                var tile = new FramedTile(34);
                var name = member.Id == _selfId ? "You" : MainWindow.Displayable(string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
                tile.SetName(name);
                tile.SetStatus(member.Status ?? PresenceStatus.Offline);
                if (!string.IsNullOrEmpty(member.Avatar)) _ = LoadTileAsync(tile, member.Avatar);
                var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(9, 0, 0, 0) };
                text.Children.Add(HearthParts.Text(name + (member.Id == _room.CreatedBy ? " · maker" : string.Empty), 12.5));
                text.Children.Add(HearthParts.Text(StatusWord(member.Status), 11.5, "TextSoft"));
                var row = new DockPanel { Margin = new Thickness(0, 0, 0, 6) };
                DockPanel.SetDock(tile, Dock.Left);
                row.Children.Add(tile);
                row.Children.Add(text);
                MemberStack.Children.Add(row);
            }

            var links = new StackPanel { Margin = new Thickness(0, 6, 0, 0), Spacing = 0 };
            links.Children.Add(Link("+ Add people", async () => await AddPeopleAsync()));
            links.Children.Add(Link("Rename · topic", async () => await RenameAsync()));
            links.Children.Add(Link("Group picture...", async () => await ChangeGroupPictureAsync()));
            links.Children.Add(Link("Archive", async () => await ArchiveAsync()));
            links.Children.Add(Link("Leave group", async () => await LeaveAsync(), true));
            MemberStack.Children.Add(links);
        }

        private static Button Link(string text, Action action, bool danger = false)
        {
            var b = HearthParts.Word(text, action, danger);
            if (!danger) b.Classes.Add("link");
            b.HorizontalAlignment = HorizontalAlignment.Left;
            b.Padding = new Thickness(2, 4);
            return b;
        }

        private async Task LoadTileAsync(FramedTile tile, string path)
        {
            try { tile.SetPicture(await AvatarCache.GetAsync(_account.Session.Api, path)); }
            catch (Exception ex) { Log.Write("member avatar " + path + ": " + ex.Message); }
        }

        private static string StatusWord(string status)
        {
            if (status == PresenceStatus.Online) return "Available";
            if (status == PresenceStatus.Busy) return "Busy";
            if (status == PresenceStatus.Away) return "Away";
            return "Offline";
        }

        // ---------------------------------------------------------------- transcript

        private void Render()
        {
            Transcript.Children.Clear();
            _bubbles.Clear();
            _shown.Clear();
            _lastSender = null;
            _readLine = null;
            if (_store == null) return;

            foreach (var message in _store.Messages)
            {
                if (message.RoomId != _room.Id) continue;
                if (_filter.Length > 0 && (message.Body ?? string.Empty).IndexOf(_filter, StringComparison.CurrentCultureIgnoreCase) < 0) continue;
                _shown.Add(message.Id);
                AppendMessage(message);
            }
            UpdateReadLine();
            ScrollToEnd();
        }

        private string SenderName(Message message)
        {
            if (message.UserId == _selfId) return "You";
            if (message.User != null)
                return MainWindow.Displayable(string.IsNullOrWhiteSpace(message.User.DisplayName) ? message.User.Username : message.User.DisplayName);
            return MemberName(message.UserId);
        }

        private void AppendMessage(Message message)
        {
            if (message.IsSystemText && message.UserId == null)
            {
                AddSystemLine(message.Body ?? string.Empty, false);
                _lastSender = null;
                return;
            }
            var own = message.UserId == _selfId;
            var showName = message.UserId != _lastSender && (HearthResources.Says || !_room.IsDirect);
            _lastSender = message.UserId;

            if (showName)
            {
                var says = new TextBlock
                {
                    Text = own ? "You say:" : SenderName(message) + " says:",
                    FontSize = 11.5,
                    Margin = new Thickness(4, 6, 4, 1),
                    HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left,
                }.Res(TextBlock.ForegroundProperty, "Who");
                Transcript.Children.Add(says);
            }

            var column = new StackPanel { Spacing = 2, HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left };
            var hasText = !string.IsNullOrEmpty(message.Body);
            if (hasText || (message.ReplyTo != null && !message.ReplyTo.Deleted) || message.Forwarded)
                column.Children.Add(BuildBubble(message, own, hasText));
            AppendAttachments(column, message, own);
            if (message.Reactions != null && message.Reactions.Count > 0) column.Children.Add(BuildReactions(message, own));
            Add(column, message);
        }

        private Border BuildBubble(Message message, bool own, bool hasText)
        {
            var content = new StackPanel { Spacing = 3 };
            if (message.Forwarded)
                content.Children.Add(new TextBlock { Text = "Forwarded", FontSize = 11, FontStyle = FontStyle.Italic }.Res(TextBlock.ForegroundProperty, own ? "OutText" : "TextSoft"));
            if (message.ReplyTo != null && !message.ReplyTo.Deleted)
            {
                var quote = new Border { BorderThickness = new Thickness(3, 0, 0, 0), Padding = new Thickness(7, 0, 0, 0), Margin = new Thickness(0, 0, 0, 2) };
                quote.Res(Border.BorderBrushProperty, "ReplyBar");
                quote.Child = new TextBlock { Text = ReplyAuthor(message.ReplyTo) + ": " + Truncate(message.ReplyTo.Body, 70), FontSize = 12, TextTrimming = TextTrimming.CharacterEllipsis }
                    .Res(TextBlock.ForegroundProperty, own ? "OutText" : "ReplyText");
                content.Children.Add(quote);
            }
            if (hasText) content.Children.Add(BuildBody(message, own));

            var bubble = new Border
            {
                Padding = new Thickness(13, 7, 13, 8),
                BorderThickness = new Thickness(1),
                CornerRadius = own ? new CornerRadius(18, 18, 5, 18) : new CornerRadius(18, 18, 18, 5),
                Child = content,
                HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left,
            };
            bubble.Res(Border.BackgroundProperty, own ? "Out" : "BubbleIn");
            bubble.Res(Border.BorderBrushProperty, own ? "OutLine" : "InLine");
            if (!own) bubble.BoxShadow = BoxShadows.Parse("0 1 2 0 #1F2F93C4");
            _bubbles.Add(bubble);
            FitBubble(bubble);
            return bubble;
        }

        private void FitBubbles() { foreach (var b in _bubbles) FitBubble(b); }

        private void FitBubble(Border bubble)
        {
            var width = TranscriptScroll.Bounds.Width;
            bubble.MaxWidth = width > 0 ? Math.Max(160, (width - 24) * 0.78) : 360;
        }

        private Control BuildBody(Message message, bool own)
        {
            var text = new SelectableTextBlock
            {
                FontSize = 13,
                TextWrapping = TextWrapping.Wrap,
                Inlines = new InlineCollection(),
            }.Res(TextBlock.ForegroundProperty, own ? "OutText" : "Text");

            foreach (var segment in EmoticonTable.Parse(message.Body ?? string.Empty))
            {
                if (!segment.IsEmoticon)
                {
                    AppendText(text.Inlines, segment.Text, own);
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
                var edited = new Run("  edited") { FontSize = 10.5 };
                edited.Bind(TextElement.ForegroundProperty, text.GetResourceObservable(own ? "H.OutText" : "H.TextFaint"));
                text.Inlines.Add(edited);
            }
            return text;
        }

        /// <summary>Web addresses are clickable; "@name" mentions of me stand out.</summary>
        private void AppendText(InlineCollection inlines, string text, bool own)
        {
            var index = 0;
            while (index < text.Length)
            {
                var start = IndexOfLink(text, index);
                if (start < 0)
                {
                    AppendMentions(inlines, text.Substring(index));
                    return;
                }
                if (start > index) AppendMentions(inlines, text.Substring(index, start - index));
                var end = start;
                while (end < text.Length && !char.IsWhiteSpace(text[end])) end++;
                var url = text.Substring(start, end - start).TrimEnd('.', ',', ')', '!', '?');
                end = start + url.Length;

                var link = new TextBlock
                {
                    Text = url,
                    FontSize = 13,
                    TextDecorations = TextDecorations.Underline,
                    Cursor = new Cursor(StandardCursorType.Hand),
                }.Res(TextBlock.ForegroundProperty, own ? "OutText" : "Link");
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

        private void AppendMentions(InlineCollection inlines, string text)
        {
            var me = _account.Me;
            var handles = new List<string>();
            if (me != null)
            {
                if (!string.IsNullOrEmpty(me.Username)) handles.Add("@" + me.Username);
                if (!string.IsNullOrEmpty(me.DisplayName)) handles.Add("@" + me.DisplayName);
            }
            handles.Add("@You");
            var i = 0;
            while (i < text.Length)
            {
                var hit = -1;
                string handle = null;
                foreach (var h in handles)
                {
                    var at = text.IndexOf(h, i, StringComparison.OrdinalIgnoreCase);
                    if (at >= 0 && (hit < 0 || at < hit)) { hit = at; handle = h; }
                }
                if (hit < 0) { inlines.Add(new Run(text.Substring(i))); return; }
                if (hit > i) inlines.Add(new Run(text.Substring(i, hit - i)));
                var run = new Run(text.Substring(hit, handle.Length)) { FontWeight = FontWeight.SemiBold };
                run.Bind(TextElement.ForegroundProperty, Transcript.GetResourceObservable("H.Link"));
                inlines.Add(run);
                i = hit + handle.Length;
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

        private Control BuildReactions(Message message, bool own)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left, Margin = new Thickness(6, 0, 6, 0) };
            foreach (var group in message.Reactions.Where(r => r != null && !string.IsNullOrEmpty(r.Emoji)).GroupBy(r => r.Emoji))
            {
                var mine = group.Any(r => r.UserId == _selfId);
                var chip = new Border
                {
                    CornerRadius = new CornerRadius(9),
                    BorderThickness = new Thickness(1),
                    Padding = new Thickness(6, 0, 7, 1),
                    Cursor = new Cursor(StandardCursorType.Hand),
                    Child = new TextBlock { Text = group.Key + " " + group.Count(), FontSize = 11.5 }.Res(TextBlock.ForegroundProperty, "Section"),
                };
                chip.Res(Border.BackgroundProperty, mine ? "NavOn" : "Wall");
                chip.Res(Border.BorderBrushProperty, mine ? "SelLine" : "Line");
                var emoji = group.Key;
                chip.PointerReleased += async (s, e) => { e.Handled = true; await ReactAsync(message, emoji); };
                row.Children.Add(chip);
            }
            return row;
        }

        private async Task ReactAsync(Message message, string emoji)
        {
            try
            {
                var updated = await _account.Session.Api.ToggleReactionAsync(message.Id, emoji);
                if (updated != null) { _store?.AddOrUpdate(updated); Render(); }
            }
            catch (Exception ex) { StatusLine.Text = "Could not react: " + ex.Message; }
        }

        /// <summary>"Read by mira" under my last message others have read.</summary>
        private void UpdateReadLine()
        {
            if (_readLine != null) { Transcript.Children.Remove(_readLine); _readLine = null; }
            if (_store == null || _room.Reads == null) return;
            var last = _store.Messages.LastOrDefault(m => m.RoomId == _room.Id && m.UserId == _selfId);
            if (last == null) return;
            var readers = _room.Reads.Where(r => r != null && r.UserId != _selfId && r.LastReadAt >= last.CreatedAt)
                .Select(r => MemberName(r.UserId)).ToList();
            if (readers.Count == 0) return;
            var text = _room.IsDirect ? "Read" : "Read by " + string.Join(", ", readers);
            _readLine = new TextBlock { Text = text, FontSize = 11, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 0, 4, 0) }.Res(TextBlock.ForegroundProperty, "TextFaint");
            Transcript.Children.Add(_readLine);
        }

        /// <summary>Every block carries its message for the message menu.</summary>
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
            if (_readLine != null) Transcript.Children.Remove(_readLine);
            Transcript.Children.Add(block);
            if (_readLine != null) Transcript.Children.Add(_readLine);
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
            if (_filter.Length == 0 && _shown.Add(message.Id))
            {
                AppendMessage(message);
            }
            if (message.UserId != _selfId)
            {
                if (_typingText != null)
                {
                    _typingText = null;
                    _typingTimer.Stop();
                    UpdateHint();
                }
                if (IsActive) MarkRead();
            }
            ScrollToEnd();
        }

        // ---------------------------------------------------------------- nudges and calls

        private void OnNudged(string roomId, string userId)
        {
            if (roomId != _room.Id) return;
            Sounds.Play("nudge.wma");
            Shake();
            if (userId != _selfId) AddSystemLine(MemberName(userId) + " has just sent you a nudge!", true);
        }

        private async void OnNudgeClick(Control anchor)
        {
            try
            {
                await _account.Session.Realtime.SendNudgeAsync(_room.Id);
                Sounds.Play("nudge.wma");
                Shake();
                AddSystemLine("You have just sent a nudge.", true);
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Nudge not sent: " + ex.Message;
            }
        }

        /// <summary>The conversation shakes on a nudge.</summary>
        private void Shake()
        {
            if (MainWindow.SharedSettings != null && !MainWindow.SharedSettings.ShakeOnNudge) return;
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

        /// <summary>The nudge rule line: centred words over a thin rule.</summary>
        private void AddSystemLine(string text, bool rule)
        {
            var line = new Border
            {
                Margin = new Thickness(30, 6, 30, 4),
                Padding = new Thickness(0, 6, 0, 0),
                BorderThickness = new Thickness(0, rule ? 1 : 0, 0, 0),
                Child = new SelectableTextBlock { Text = text, FontSize = 12, TextAlignment = TextAlignment.Center, TextWrapping = TextWrapping.Wrap }
                    .Res(TextBlock.ForegroundProperty, "Typing"),
            };
            line.Res(Border.BorderBrushProperty, "SysLine");
            Add(line, null);
            _lastSender = null;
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

        internal static string MimeFor(string path)
        {
            switch (Path.GetExtension(path).ToLowerInvariant())
            {
                case ".png": return "image/png";
                case ".jpg":
                case ".jpeg": return "image/jpeg";
                case ".gif": return "image/gif";
                case ".webp": return "image/webp";
                case ".mp4": return "video/mp4";
                case ".webm": return "video/webm";
                case ".mp3": return "audio/mpeg";
                case ".ogg": return "audio/ogg";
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
                    var message = await _account.Session.SendFileAsync(_room.Id, stream, name, MimeFor(path));
                    StatusLine.Text = string.Empty;
                }
            }
            catch (Exception ex)
            {
                StatusLine.Text = "Could not send " + name + ": " + ex.Message;
            }
        }

        private void AppendAttachments(StackPanel column, Message message, bool own)
        {
            if (message.Attachments == null) return;
            foreach (var attachment in message.Attachments)
            {
                if (attachment == null) continue;
                if (attachment.IsImage && StickerService.StickerIdFromFileName(attachment.Filename) != null)
                {
                    // A server sticker: no frame, a fixed size, and it plays.
                    var sticker = new AnimatedPicture { Width = 132, Height = 132, HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left };
                    column.Children.Add(sticker);
                    _ = LoadStickerAsync(attachment, sticker);
                }
                else if (attachment.IsImage)
                {
                    var image = new Image { Stretch = Stretch.UniformToFill };
                    RenderOptions.SetBitmapInterpolationMode(image, BitmapInterpolationMode.HighQuality);
                    var frame = new Border
                    {
                        CornerRadius = new CornerRadius(12),
                        ClipToBounds = true,
                        BorderThickness = new Thickness(1),
                        Child = image,
                        Cursor = new Cursor(StandardCursorType.Hand),
                        HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left,
                        Width = 220,
                        Height = 150,
                    };
                    frame.Res(Border.BorderBrushProperty, own ? "OutLine" : "InLine");
                    frame.Res(Border.BackgroundProperty, "Wall");
                    var captured = attachment;
                    frame.PointerReleased += (s, e) =>
                    {
                        if (e.InitialPressMouseButton == MouseButton.Left) _ = SaveAndOpenAsync(captured);
                    };
                    column.Children.Add(frame);
                    _ = LoadAttachmentImageAsync(attachment, image, frame);
                }
                else
                {
                    var card = new Border
                    {
                        CornerRadius = new CornerRadius(12),
                        BorderThickness = new Thickness(1),
                        Padding = new Thickness(11, 7),
                        Cursor = new Cursor(StandardCursorType.Hand),
                        HorizontalAlignment = own ? HorizontalAlignment.Right : HorizontalAlignment.Left,
                    };
                    card.Res(Border.BackgroundProperty, own ? "Out" : "BubbleIn");
                    card.Res(Border.BorderBrushProperty, own ? "OutLine" : "InLine");
                    var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    line.Children.Add(HearthParts.Glyph("M14,2H6A2,2 0 0,0 4,4V20A2,2 0 0,0 6,22H18A2,2 0 0,0 20,20V8L14,2M18,20H6V4H13V9H18V20Z", 18, own ? "OutText" : "Section"));
                    var words = new StackPanel();
                    words.Children.Add(HearthParts.Text(attachment.Filename, 12.5, own ? "OutText" : "Text", true));
                    words.Children.Add(HearthParts.Text(FormatSize(attachment.Size), 11, own ? "OutText" : "TextSoft"));
                    line.Children.Add(words);
                    card.Child = line;
                    var captured = attachment;
                    card.PointerReleased += (s, e) =>
                    {
                        if (e.InitialPressMouseButton == MouseButton.Left) _ = SaveAndOpenAsync(captured);
                    };
                    column.Children.Add(card);
                }
            }
        }

        /// <summary>Saves an attachment to ~/Downloads and opens it with the desktop's default app.</summary>
        private async Task SaveAndOpenAsync(Attachment attachment)
        {
            try
            {
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, attachment);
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

        private async Task LoadAttachmentImageAsync(Attachment attachment, Image target, Border frame)
        {
            try
            {
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, attachment);
                if (bytes == null || bytes.Length == 0) return;
                Bitmap image;
                using (var stream = new MemoryStream(bytes)) image = new Bitmap(stream);
                target.Source = image;
                var scale = Math.Min(1.0, Math.Min(240.0 / image.PixelSize.Width, 200.0 / image.PixelSize.Height));
                frame.Width = Math.Max(40, image.PixelSize.Width * scale);
                frame.Height = Math.Max(40, image.PixelSize.Height * scale);
                ScrollToEnd();
            }
            catch (Exception)
            {
                frame.IsVisible = false;
            }
        }

        internal static string FormatSize(long bytes)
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

        // ---------------------------------------------------------------- the emoji drawer: Emoji, GIFs, Stickers

        private void OnStickerClick(Control anchor)
        {
            if (StickerPopup.IsOpen)
            {
                StickerPopup.IsOpen = false;
                return;
            }
            var stickers = StickerService.For(_account.Session.Api);
            var emoji = EmoticonPicker.Grid(code => InsertEmoticon(code));
            StickerPopup.Child = new StickerPicker(stickers, s => _ = SendStickerAsync(stickers, s), g => _ = SendGifAsync(stickers, g), emoji);
            StickerPopup.PlacementTarget = anchor;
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

        /// <summary>Pasting a picture or copied files sends them.</summary>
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
                    StatusLine.Text = "Sending picture...";
                    using (var stream = new MemoryStream(data))
                    {
                        await _account.Session.SendFileAsync(_room.Id, stream,
                            format.Contains("jpeg") ? "clipboard.jpg" : "clipboard.png",
                            format.Contains("jpeg") ? "image/jpeg" : "image/png");
                        StatusLine.Text = string.Empty;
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
            if (!await Dialogs.ConfirmAsync(this, "Delete this message?", null, "Delete", true)) return;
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

        private async Task ForwardAsync(Message message)
        {
            try
            {
                var rooms = _account.Session.VisibleRooms.Where(r => r != null && r.Id != _room.Id).ToList();
                var picked = await Dialogs.PickAsync(this, "Forward to", rooms, r => MainWindow.Displayable(r.Title(_selfId)), false, "Forward");
                if (picked.Count == 0) return;
                await _account.Session.Api.ForwardMessageAsync(message.Id, picked[0].Id);
                StatusLine.Text = "Forwarded";
            }
            catch (Exception ex) { StatusLine.Text = "Could not forward: " + ex.Message; }
        }

        /// <summary>Reply · React · Pin · Forward · Edit · Delete · Copy (DesktopA board).</summary>
        private void ShowMessageMenu(Control block, Message message)
        {
            var own = message.UserId == _selfId && !message.IsSystemText;
            var menu = new ContextMenu();

            if (!message.IsSystemText)
            {
                menu.Items.Add(Item("Reply", () => BeginReply(message)));
                var react = new MenuItem { Header = "React" };
                foreach (var emoji in QuickReactions)
                {
                    var e1 = emoji;
                    react.Items.Add(Item(emoji, async () => await ReactAsync(message, e1)));
                }
                menu.Items.Add(react);
                var pinned = (_room.Pinned ?? new List<Message>()).Any(p => p != null && p.Id == message.Id);
                menu.Items.Add(Item(pinned ? "Unpin" : "Pin", async () => await TogglePinAsync(message)));
                menu.Items.Add(Item("Forward...", async () => await ForwardAsync(message)));
            }
            if (own && !string.IsNullOrEmpty(message.Body)) menu.Items.Add(Item("Edit", () => BeginEdit(message)));
            menu.Items.Add(Item("Copy", async () =>
            {
                var selected = FindSelection(block);
                var text = string.IsNullOrEmpty(selected) ? (message.Body ?? string.Empty) : selected;
                if (text.Length > 0 && Clipboard != null) await Clipboard.SetTextAsync(text);
            }));
            if (own)
            {
                menu.Items.Add(new Separator());
                var delete = Item("Delete", async () => await DeleteMessageAsync(message));
                delete.Classes.Add("danger");
                menu.Items.Add(delete);
            }
            menu.Open(block);
        }

        private static string FindSelection(Control block)
        {
            foreach (var selectable in block.GetVisualDescendants().OfType<SelectableTextBlock>())
                if (!string.IsNullOrEmpty(selectable.SelectedText)) return selectable.SelectedText;
            return null;
        }

        // ---------------------------------------------------------------- typing

        private async void OnComposerChanged(object sender, TextChangedEventArgs e)
        {
            if (_typingDelay != null)
            {
                _typingDelay.Cancel();
                _typingDelay = null;
            }

            var typing = !string.IsNullOrEmpty(Composer.Text)
                && (MainWindow.SharedSettings == null || MainWindow.SharedSettings.SendTyping);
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
            _typingText = typing ? who + " is writing..." : null;
            _typingTimer.Stop();
            if (typing) _typingTimer.Start();
            UpdateHint();
        }

        private void UpdateHint()
        {
            ReplyBar.IsVisible = _editing != null || _replyTo != null;
            if (_editing != null) ReplyText.Text = "Editing";
            else if (_replyTo != null) ReplyText.Text = "Replying to " + MessageAuthor(_replyTo) + ": " + Truncate(_replyTo.Body ?? string.Empty, 50);

            TypingLine.Text = _typingText ?? string.Empty;
            TypingLine.IsVisible = !string.IsNullOrEmpty(_typingText);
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
                : (state == RealtimeState.Closed ? "Disconnected" : "Reconnecting...");
        }

        private void OnClosingWindow(object sender, WindowClosingEventArgs e)
        {
            if (_closing) return;
            _closing = true;
            if (_account == null) return;
            Unsubscribe();
            EmoticonPopup.IsOpen = false;
            StickerPopup.IsOpen = false;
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
            if (!_room.IsDirect || peer == null)
            {
                PeerStatus.Text = _room.Members == null ? string.Empty : _room.Members.Count + " members";
                return;
            }
            PeerStatus.Text = "(" + StatusWord(peer.Status ?? PresenceStatus.Offline) + ")";
            PeerMessage.Text = MainWindow.Displayable(peer.StatusMessage ?? string.Empty);
            PeerMessage.IsVisible = !string.IsNullOrEmpty(PeerMessage.Text);
            if (_peerTile != null) _peerTile.SetStatus(peer.Status ?? PresenceStatus.Offline);
        }
    }
}
