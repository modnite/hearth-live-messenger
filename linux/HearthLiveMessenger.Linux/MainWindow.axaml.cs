using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.ContactList;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    public partial class MainWindow : Window
    {
        private bool _exiting;
        private bool _busy;
        private bool _settingChecks;
        private bool _signedIn;
        private CancellationTokenSource _signInCancellation;

        private ContactListPresenter _contacts;
        private readonly HashSet<string> _onlineSeen = new HashSet<string>(StringComparer.Ordinal);
        private readonly Dictionary<string, ConversationWindow> _conversations = new Dictionary<string, ConversationWindow>(StringComparer.Ordinal);
        private readonly Dictionary<string, CallWindow> _calls = new Dictionary<string, CallWindow>(StringComparer.Ordinal);
        private string _avatarPath;
        private DateTime _lastProfileRefresh = DateTime.MinValue;
        private ToastWindow _toast;
        private string _news1 = string.Empty;
        private string _news2 = string.Empty;
        private bool _newsVisible;
        private bool _newsDismissed;

        public MainWindow()
        {
            InitializeComponent();

            Opened += (s, e) => { if (!_signedIn) Username.Focus(); };

            Activated += async (s, e) =>
            {
                if ((DateTime.UtcNow - _lastProfileRefresh).TotalSeconds < 15) return;
                _lastProfileRefresh = DateTime.UtcNow;
                await RefreshProfileAsync();
            };

            _signInTile = new Hearth.FramedTile(64);
            _signInTile.SetName("H");
            var icon = new Avalonia.Media.Imaging.Bitmap(Avalonia.Platform.AssetLoader.Open(new Uri("avares://hearth-live-messenger/Assets/hearth/app-icon-256.png")));
            _signInTile.SetPicture(icon);
            _signInTile.SetStatus(PresenceStatus.Offline);
            SignInTileHost.Child = _signInTile;
            Username.TextChanged += (s, e) =>
            {
                var typed = !string.IsNullOrWhiteSpace(Username.Text);
                _signInTile.SetName(typed ? Username.Text : "H");
                _signInTile.SetPicture(typed ? null : icon);
            };
            _myTile = new Hearth.FramedTile(52);
            MyTileHost.Child = _myTile;
            Search.TextChanged += (s, e) => { _contacts?.SetFilter(Search.Text); };
            Search.KeyDown += (s, e) => { if (e.Key == Key.Escape) Search.Text = string.Empty; };

            RememberMe.IsCheckedChanged += (s, e) => SyncChecks(RememberMe);
            RememberPassword.IsCheckedChanged += (s, e) => SyncChecks(RememberPassword);
            SignInAutomatically.IsCheckedChanged += (s, e) => SyncChecks(SignInAutomatically);

            SignInButton.Click += OnSignInClick;
            SignUpLink.Click += (s, e) => Open(ServerPage("/"));
            SignInAsButton.Click += (s, e) => OnSignInAsClick();
            Click(ForgotLink, () => Open(ServerPage("/")));
            Click(PrivacyLink, () => Open(ServerPage("/")));
            Click(ServerStatusLink, () => Open(ServerPage("/api/health")));
            InfoBarClose.Click += (s, e) => { _newsDismissed = true; ShowInfoBar(false); };
            Click(StatusMenuHit, OnStatusMenuClick);
            Click(MyTileHost, () => ShowOptions());
            AddContactHit.Click += (s, e) => OnAddContactClick();
            NewGroupHit.Click += (s, e) => OnNewGroupClick();
            MainMenuButton.Click += (s, e) => OnMainMenuClick();
            Click(PersonalMessageHit, () => ShowOptions());
            Hearth.HearthResources.Changed += () => { if (_contacts != null) _ = LoadContactsAsync(); };
        }

        public bool TrayEnabled { get; set; } = true;
        public event Action HiddenToTray;
        public HearthAccount Account { get; set; }
        public bool IsSignedIn { get { return _signedIn; } }
        public string NewsOverride { get; set; }
        public string ToastPreview { get; set; }
        private LocalSettings _settingsRef;
        public LocalSettings Settings { get { return _settingsRef; } set { _settingsRef = value; SharedSettings = value; } }

        /// <summary>The signed-in settings, for windows that only need to read a switch.</summary>
        internal static LocalSettings SharedSettings { get; private set; }
        public bool OpenOptionsOnSignIn { get; set; }
        public string AttachPath { get; set; }

        private static void Click(Control control, Action action)
        {
            control.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton != MouseButton.Left) return;
                e.Handled = true;
                action();
            };
        }

        private Hearth.FramedTile _signInTile;
        private Hearth.FramedTile _myTile;
        private string _signInAs = PresenceStatus.Online;

        private void OnSignInAsClick()
        {
            var menu = new ContextMenu();
            foreach (var choice in new[] { PresenceStatus.Online, PresenceStatus.Busy, PresenceStatus.Away, PresenceStatus.Invisible })
            {
                var status = choice;
                var item = new MenuItem { Header = StatusWord(status) };
                item.Click += (s, e) =>
                {
                    _signInAs = status;
                    SignInAsText.Text = StatusWord(status);
                    Hearth.HearthParts.SetPresence(SignInAsSquare, status == PresenceStatus.Invisible ? PresenceStatus.Offline : status);
                };
                menu.Items.Add(item);
            }
            menu.Open(SignInAsButton);
        }

        private void OnMainMenuClick()
        {
            var menu = new ContextMenu();
            var options = new MenuItem { Header = "Options..." };
            options.Click += (s, e) => ShowOptions();
            var add = new MenuItem { Header = "Add a contact..." };
            add.Click += (s, e) => OnAddContactClick();
            var group = new MenuItem { Header = "New group..." };
            group.Click += (s, e) => OnNewGroupClick();
            var signOut = new MenuItem { Header = "Sign out" };
            signOut.Click += async (s, e) => await SignOutAndShowPanelAsync();
            var exit = new MenuItem { Header = "Exit" };
            exit.Click += (s, e) => { CloseForExit(); (Avalonia.Application.Current?.ApplicationLifetime as Avalonia.Controls.ApplicationLifetimes.IClassicDesktopStyleApplicationLifetime)?.Shutdown(); };
            menu.Items.Add(options);
            menu.Items.Add(add);
            menu.Items.Add(group);
            menu.Items.Add(new Separator());
            menu.Items.Add(signOut);
            menu.Items.Add(exit);
            menu.Open(MainMenuButton);
        }

        // ---------------------------------------------------------------- startup

        public void RestoreSavedSignIn()
        {
            if (Account == null) return;
            var settings = Account.Settings;
            if (settings.RememberUsername && !string.IsNullOrEmpty(settings.Username)) Username.Text = settings.Username;

            _settingChecks = true;
            try
            {
                RememberMe.IsChecked = settings.RememberUsername;
                RememberPassword.IsChecked = settings.RememberPassword;
                SignInAutomatically.IsChecked = settings.SignInAutomatically;
            }
            finally
            {
                _settingChecks = false;
            }
        }

        public async Task<bool> TryAutoSignInAsync()
        {
            if (Account == null) return false;
            if (!Account.Settings.SignInAutomatically || !Account.Settings.HasRememberedDevice) return false;

            SetBusy(true, "Signing in...");
            try
            {
                var result = await Account.TryAutoSignInAsync();
                switch (result.Status)
                {
                    case AutoSignInStatus.SignedIn:
                        ClearStatus();
                        ShowSignedIn(result.User);
                        return true;
                    case AutoSignInStatus.Expired:
                        RestoreSavedSignIn();
                        SetStatus("This device is no longer remembered, sign in again.", true);
                        return false;
                    case AutoSignInStatus.Failed:
                        SetStatus(Describe(result.Error), true);
                        return false;
                    default:
                        ClearStatus();
                        return false;
                }
            }
            catch (Exception ex)
            {
                SetStatus(Describe(ex), true);
                return false;
            }
            finally
            {
                SetBusy(false, null);
            }
        }

        // ---------------------------------------------------------------- sign-in

        private async void OnSignInClick(object sender, RoutedEventArgs e)
        {
            if (_busy || _signedIn) return;
            if (Account == null)
            {
                SetStatus("This build was started without a server.", true);
                return;
            }

            var username = (Username.Text ?? string.Empty).Trim();
            if (username.Length == 0)
            {
                SetStatus("Type your Hearth username.", true);
                Username.Focus();
                return;
            }

            var password = Password.Text ?? string.Empty;
            if (password.Length == 0)
            {
                SetStatus("Type your password.", true);
                Password.Focus();
                return;
            }

            await SignInWithPasswordAsync(username, password, null);
        }

        private async Task SignInWithPasswordAsync(string username, string password, string code)
        {
            var rememberUsername = RememberMe.IsChecked == true;
            var rememberPassword = RememberPassword.IsChecked == true;
            var automatic = SignInAutomatically.IsChecked == true;

            SetBusy(true, "Signing in...");
            _signInCancellation = new CancellationTokenSource();
            try
            {
                var user = await Account.SignInAsync(username, password, rememberUsername,
                    rememberPassword, automatic, code, _signInCancellation.Token);
                ClearStatus();
                Password.Text = string.Empty;
                ShowSignedIn(user);
            }
            catch (HearthException ex) when (ex.NeedsTwoFactor)
            {
                SetBusy(false, null);
                var entered = await CodePromptWindow.AskAsync(this, ex.Message);
                if (string.IsNullOrWhiteSpace(entered))
                {
                    SetStatus(ex.Message, true);
                    return;
                }
                await SignInWithPasswordAsync(username, password, entered.Trim());
            }
            catch (Exception ex)
            {
                SetStatus(Describe(ex), true);
            }
            finally
            {
                SetBusy(false, null);
                _signInCancellation?.Dispose();
                _signInCancellation = null;
            }
        }

        private void ShowSignedIn(HearthUser user)
        {
            _signedIn = true;
            ApplyProfileToHeader(user);
            UpdateSessionState();

            if (Account != null)
            {
                Account.Session.ConnectionChanged += OnConnectionChanged;
#if ANDROID
                Account.Session.Faulted += OnSessionFaulted;
#endif
                Account.Session.Ready += OnSessionReady;
                Account.Session.PresenceChanged += OnPresenceChanged;
                Account.Session.ContactsChanged += OnContactsChanged;
                Account.Session.MessageAdded += OnMessageForToast;
                Account.Session.IncomingCall += OnIncomingCall;
                Account.Session.CallStateChanged += OnCallStateChanged;
                Account.Session.CallEnded += OnCallEnded;
                Account.Session.Nudged += OnNudgedAnywhere;
                Account.Session.RoomChanged += OnRoomChanged;
                Account.Session.RoomRemoved += OnRoomRemoved;
            }

            _contacts = new ContactListPresenter(ContactRows, Account);
            _contacts.ContactActivated += OnContactActivated;
            _contacts.RoomActivated += OnRoomActivated;
            _contacts.ContactMenuRequested += OnContactMenuRequested;
            _contacts.RoomMenuRequested += OnRoomMenuRequested;
            _contacts.Settings = Settings;
            _contacts.RequestAnswered += async (contact, accept) =>
            {
                try
                {
                    if (accept) await Account.Session.Api.AcceptContactAsync(contact.User.Id);
                    else await Account.Session.Api.RemoveContactAsync(contact.User.Id);
                    await LoadContactsAsync();
                }
                catch (Exception ex) { SignedInState.Text = "Could not answer the request: " + ex.Message; }
            };
            if (Account != null) Account.Session.TypingChanged += (roomId, userId, typing) => Dispatcher.UIThread.Post(() => _contacts?.NoteTyping(userId, typing));
            _contacts.SetFilter(Search.Text);
            _ = LoadContactsAsync();
            _ = LoadServerNewsAsync();
            _ = LoadAvatarAsync(user);
            if (_signInAs != PresenceStatus.Online) _ = SetPresenceAsync(_signInAs);

            SignInView.IsVisible = false;
            SignedInView.IsVisible = true;
            FadeIn(SignedInView);

            if (OpenOptionsOnSignIn) ShowOptions();
            if (!string.IsNullOrEmpty(ToastPreview))
            {
                try { new ToastWindow().ShowToast("c says:", ToastPreview); }
                catch (Exception ex) { Log.Write("toast preview: " + ex); }
            }
        }

        // ---------------------------------------------------------------- calls

        private void OnIncomingCall(string roomId, string userId, string name)
        {
            Dispatcher.UIThread.Post(() =>
            {
                if (Account == null || _calls.ContainsKey(roomId)) return;
                var room = FindRoom(roomId);
                if (room == null) return;
                Sounds.Play("newalert.wma");
                OpenCall(room, room.IsDirect ? name : room.Name, incoming: true, callerName: name);
            });
        }

        private void OnCallStateChanged(CallState state)
        {
            Dispatcher.UIThread.Post(() =>
            {
                CallWindow window;
                if (state != null && _calls.TryGetValue(state.RoomId, out window)) window.ApplyState(state);
            });
        }

        private void OnCallEnded(string roomId)
        {
            Dispatcher.UIThread.Post(() =>
            {
                CallWindow window;
                if (_calls.TryGetValue(roomId, out window)) window.NotifyEnded();
            });
        }

        private void OpenCall(Room room, string title, bool incoming, string callerName)
        {
            CallWindow window;
            if (_calls.TryGetValue(room.Id, out window))
            {
                BringToFront(window);
                return;
            }

            window = new CallWindow(Account, room, title, incoming, callerName);
            _calls[room.Id] = window;
            window.Closed += (s, e) => _calls.Remove(room.Id);
            window.Show();
        }

        private void OnConversationStartedCall(Room room, string title)
        {
            OpenCall(room, title, incoming: false, callerName: null);
        }

        // ---------------------------------------------------------------- conversations

        private async void OnContactActivated(ContactListPresenter.Contact contact)
        {
            if (Account == null) return;
            try
            {
                var room = await Account.Session.Api.OpenDirectMessageAsync(contact.User.Id);
                if (room == null) return;
                var name = string.IsNullOrWhiteSpace(contact.User.DisplayName) ? contact.User.Username : contact.User.DisplayName;
                _contacts?.MarkRead(contact.User.Id);
                OpenConversation(room, name);
            }
            catch (Exception ex)
            {
                Log.Write("open conversation: " + ex.Message);
                SignedInState.Text = "Could not start that conversation: " + ex.Message;
            }
        }

        private void OnRoomActivated(Room room)
        {
            if (room == null) return;
            _contacts?.MarkRead(room.Id);
            OpenConversation(room, room.Name);
        }

        private ConversationWindow OpenConversation(Room room, string title)
        {
            ConversationWindow window;
            if (_conversations.TryGetValue(room.Id, out window))
            {
                BringToFront(window);
                return window;
            }

            window = new ConversationWindow(Account, room, title) { AttachOnOpen = AttachPath };
            window.StartedCall += OnConversationStartedCall;
            AttachPath = null;
            _conversations[room.Id] = window;
            window.Closed += (s, e) => _conversations.Remove(room.Id);
            window.Show();
            window.Activate();
            return window;
        }

        private static void BringToFront(Window window)
        {
            if (window.WindowState == WindowState.Minimized) window.WindowState = WindowState.Normal;
            window.Activate();
        }

        // ---------------------------------------------------------------- header

        private void ApplyProfileToHeader(HearthUser user)
        {
            if (user == null) return;
            MyName.Text = Displayable(string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName);
            MyPersonalMessage.Text = string.IsNullOrWhiteSpace(user.StatusMessage)
                ? "Share a quick message"
                : Displayable(user.StatusMessage);
            MyStatus.Text = "(" + StatusWord(user.Status) + ")";
            _myTile.SetName(MyName.Text);
            _myTile.SetStatus(user.Status == PresenceStatus.Invisible ? PresenceStatus.Offline : user.Status);

            if (!string.Equals(_avatarPath, user.Avatar, StringComparison.Ordinal))
            {
                _avatarPath = user.Avatar;
                _ = LoadAvatarAsync(user);
            }
        }

        private static string StatusWord(string status)
        {
            if (status == PresenceStatus.Online) return "Available";
            if (status == PresenceStatus.Busy) return "Busy";
            if (status == PresenceStatus.Away) return "Away";
            if (status == PresenceStatus.Invisible) return "Appear offline";
            return "Offline";
        }

        private async Task RefreshProfileAsync()
        {
            if (Account == null || !_signedIn) return;
            try
            {
                ApplyProfileToHeader(await Account.Session.Api.GetMeAsync());
            }
            catch (Exception ex)
            {
                Log.Write("profile refresh: " + ex.Message);
            }
        }

        private async Task LoadAvatarAsync(HearthUser user)
        {
            if (Account == null || user == null || string.IsNullOrWhiteSpace(user.Avatar))
            {
                _myTile.SetPicture(null);
                return;
            }
            try
            {
                var bitmap = await AvatarCache.GetAsync(Account.Session.Api, user.Avatar);
                if (bitmap == null) return;
                _myTile.SetPicture(bitmap);
            }
            catch (Exception ex)
            {
                Log.Write("avatar: " + ex.Message);
                _myTile.SetPicture(null);
            }
        }

        // ---------------------------------------------------------------- toasts

        private void OnMessageForToast(Message message)
        {
            if (SharedSettings != null && !SharedSettings.Toasts) return;
            Dispatcher.UIThread.Post(() =>
            {
                try { HandleMessageForToast(message); }
                catch (Exception ex) { Log.Write("toast: " + ex); }
            });
        }

        private void HandleMessageForToast(Message message)
        {
            if (message == null || Account == null) return;
            var me = Account.Me;
            if (me == null || message.UserId == me.Id) return;

            ConversationWindow open;
            if (_conversations.TryGetValue(message.RoomId, out open) && open.IsActive) return;

            if (FindRoom(message.RoomId) == null)
            {
                // A chat or group that started while signed in: fetch it, then toast.
                _ = RefreshThenToastAsync(message);
                return;
            }

            Sounds.Play("newalert.wma");
            _contacts?.NoteIncoming(message);

            var sender = message.User == null
                ? "Conversation"
                : (string.IsNullOrWhiteSpace(message.User.DisplayName) ? message.User.Username : message.User.DisplayName);

            _toast?.Close();
            _toast = new ToastWindow();
            _toast.Opened += () =>
            {
                var room = FindRoom(message.RoomId);
                if (room != null) OpenConversation(room, room.Title(me.Id));
            };
            var body = message.Body;
            if (string.IsNullOrWhiteSpace(body) && message.Attachments != null && message.Attachments.Count > 0)
                body = "sent " + (message.Attachments[0].IsImage ? "a picture" : message.Attachments[0].Filename);
            _toast.ShowToast(Displayable(sender) + " says:", body ?? string.Empty);
        }

        private async Task RefreshThenToastAsync(Message message)
        {
            try
            {
                await Account.Session.RefreshRoomsAsync();
                _contacts?.SetRooms(Account.Session.Rooms);
                if (Account.Session.Realtime != null && Account.Session.Realtime.IsOpen)
                {
                    try { await Account.Session.Realtime.SubscribeAsync(message.RoomId); }
                    catch (InvalidOperationException) { }
                }
            }
            catch (Exception ex)
            {
                Log.Write("rooms: " + ex.Message);
            }
            if (FindRoom(message.RoomId) != null) HandleMessageForToast(message);
        }

        private void OnRoomChanged(Room room)
        {
            Dispatcher.UIThread.Post(() => _contacts?.SetRooms(Account?.Session.Rooms));
        }

        private void OnRoomRemoved(string roomId)
        {
            Dispatcher.UIThread.Post(() => _contacts?.SetRooms(Account?.Session.Rooms));
        }

        /// <summary>A nudge with no window open still shakes one open, like the client.</summary>
        private void OnNudgedAnywhere(string roomId, string userId)
        {
            Dispatcher.UIThread.Post(() =>
            {
                if (Account == null || userId == (Account.Me == null ? null : Account.Me.Id)) return;
                if (_conversations.ContainsKey(roomId)) return;
                var room = FindRoom(roomId);
                if (room == null) return;
                var window = OpenConversation(room, room.Title(Account.Me == null ? null : Account.Me.Id));
                window.ShowNudgeOnOpen(userId);
            });
        }

        private Room FindRoom(string roomId)
        {
            if (Account == null) return null;
            return Account.Session.Rooms.FirstOrDefault(r => r.Id == roomId);
        }

        private async Task LoadContactsAsync()
        {
            if (_contacts == null || Account == null) return;
            try
            {
                await _contacts.LoadAsync();
                await Account.Session.RefreshRoomsAsync();

                var avatarPaths = Account.Session.VisibleRooms
                    .SelectMany(r => r.Members ?? new List<RoomMember>())
                    .Select(m => m.Avatar)
                    .Concat(new[] { Account.Me == null ? null : Account.Me.Avatar });
                AvatarCache.Prefetch(Account.Session.Api, avatarPaths);

                if (Account.Session.Realtime != null && Account.Session.Realtime.IsOpen)
                {
                    foreach (var room in Account.Session.VisibleRooms)
                    {
                        try { await Account.Session.Realtime.SubscribeAsync(room.Id); }
                        catch (InvalidOperationException) { }
                    }
                }
            }
            catch (Exception ex)
            {
                Log.Write("contact list: " + ex.Message);
            }
        }

        private void OnPresenceChanged(HearthUser user)
        {
            Dispatcher.UIThread.Post(() =>
            {
                // My own presence (set after sign-in, or from another device) updates the header.
                var me = Account == null ? null : Account.Me;
                if (me != null && user != null && user.Id == me.Id)
                {
                    ApplyProfileToHeader(user);
                    return;
                }
                var cameOnline = user.Status == PresenceStatus.Online && _onlineSeen.Add(user.Id);
                if (user.Status != PresenceStatus.Online) _onlineSeen.Remove(user.Id);
                if (cameOnline) Sounds.Play("online.wma");
                _contacts?.ApplyPresence(user);
                foreach (var window in _conversations.Values) window.ApplyPresence(user);
            });
        }

        // ---------------------------------------------------------------- info bar

        public void ShowOptions()
        {
            if (Account == null || !_signedIn) return;
            var dialog = new OptionsWindow(Account, Settings ?? LocalSettings.Load());
            dialog.Saved += user =>
            {
                if (user != null) ApplyProfileToHeader(user);
                if (Settings != null) TrayEnabled = Settings.CloseToTray;
            };
            dialog.SignOutChosen += async () => await SignOutAndShowPanelAsync();
            dialog.ShowDialog(this);
        }

        private async Task LoadServerNewsAsync()
        {
            if (Account == null) return;
            try
            {
                var config = await Account.Session.Api.GetAuthConfigAsync();
                var motd = NewsOverride ?? (config == null ? null : config.Motd);
                if (string.IsNullOrWhiteSpace(motd))
                {
                    ShowInfoBar(false);
                    return;
                }

                var lines = Wrap(motd.Trim(), 42, 2);
                _news1 = lines.Length > 0 ? lines[0] : string.Empty;
                _news2 = lines.Length > 1 ? lines[1] : string.Empty;
                InfoLine1.Text = _news1;
                InfoLine2.Text = _news2;
                _newsVisible = true;
                ShowInfoBar(!_newsDismissed);
            }
            catch (Exception ex)
            {
                Log.Write("server news: " + ex.Message);
            }
        }

        private static string[] Wrap(string text, int width, int maxLines)
        {
            var lines = new List<string>();
            var current = string.Empty;
            foreach (var word in text.Split(' '))
            {
                if (word.Length == 0) continue;
                var candidate = current.Length == 0 ? word : current + " " + word;
                if (candidate.Length <= width || current.Length == 0)
                {
                    current = candidate;
                }
                else
                {
                    lines.Add(current);
                    current = word;
                    if (lines.Count == maxLines) break;
                }
            }
            if (lines.Count < maxLines && current.Length > 0) lines.Add(current);
            if (lines.Count == maxLines && current.Length > 0 && lines[lines.Count - 1] != current)
            {
                var last = lines[lines.Count - 1];
                if (last.Length > width - 3) last = last.Substring(0, width - 3);
                lines[lines.Count - 1] = last + "...";
            }
            return lines.ToArray();
        }

        private void ShowInfoBar(bool visible)
        {
            InfoBar.IsVisible = visible;
        }

        private void OnContactsChanged()
        {
            Dispatcher.UIThread.Post(() => _ = LoadContactsAsync());
        }

        private void OnSessionReady(HearthUser me, IReadOnlyList<HearthUser> online, IReadOnlyList<CallState> calls)
        {
            Dispatcher.UIThread.Post(() =>
            {
                // The socket's hello carries my live presence; the login reply may predate it.
                if (me != null) ApplyProfileToHeader(me);
                if (online != null)
                {
                    foreach (var user in online) if (user != null && user.Status == PresenceStatus.Online) _onlineSeen.Add(user.Id);
                }
                UpdateSessionState();
            });
        }

        private void OnConnectionChanged(RealtimeState state)
        {
#if ANDROID
            // Evidence for the "Reconnecting to the server..." bar: when and why the socket dropped.
            Mobile.Diag.Write("realtime: " + state);
#endif
            Dispatcher.UIThread.Post(UpdateSessionState);
        }

#if ANDROID
        private static void OnSessionFaulted(Exception ex)
        {
            Mobile.Diag.Write("realtime fault: " + ex?.GetType().Name + ": " + ex?.Message);
        }
#endif

        private void UpdateSessionState()
        {
            if (Account == null) return;
            var state = Account.Session.ConnectionState;
            UpdateConnectionBanner(state);
            switch (state)
            {
                case RealtimeState.Open: SignedInState.Text = "Connected · " + ServerHost(); break;
                case RealtimeState.Connecting:
                case RealtimeState.Reconnecting: SignedInState.Text = "Connecting to " + ServerHost() + "..."; break;
                case RealtimeState.Closed: SignedInState.Text = "Disconnected"; break;
                default: SignedInState.Text = "Signed in"; break;
            }
            Hearth.HearthParts.SetPresence(ConnectionSquare, state == RealtimeState.Open ? PresenceStatus.Online
                : state == RealtimeState.Closed ? PresenceStatus.Busy : PresenceStatus.Away);
        }

        private void UpdateConnectionBanner(RealtimeState state)
        {
            if (state == RealtimeState.Open)
            {
                if (_newsVisible && !_newsDismissed)
                {
                    InfoLine1.Text = _news1;
                    InfoLine2.Text = _news2;
                    ShowInfoBar(true);
                }
                else
                {
                    ShowInfoBar(false);
                }
                return;
            }

            if (state == RealtimeState.Idle) return;
            InfoLine1.Text = state == RealtimeState.Closed
                ? "Disconnected. Messages will arrive after reconnecting."
                : "Reconnecting to the server...";
            InfoLine2.Text = string.Empty;
            ShowInfoBar(true);
        }

        private string ServerHost()
        {
            try { return Account.Session.Api.BaseUri.Host; } catch { return "server"; }
        }

        // ---------------------------------------------------------------- status menu

        private void OnStatusMenuClick()
        {
            if (!_signedIn || Account == null) return;
            var menu = new StatusMenu();
            menu.PresenceChosen += async status => await SetPresenceAsync(status);
            menu.SignOutChosen += async () => await SignOutAndShowPanelAsync();
            menu.Open(StatusMenuHit, new Point(2, 0));
        }

        private static void FadeIn(Control element)
        {
            element.Opacity = 0;
            element.Transitions = new Transitions
            {
                new DoubleTransition { Property = OpacityProperty, Duration = TimeSpan.FromMilliseconds(180) },
            };
            Dispatcher.UIThread.Post(() => element.Opacity = 1, DispatcherPriority.Background);
#if ANDROID
            // Diagnostics for the blank page seen for ~3 s after signing in: when do frames come?
            HearthLiveMessenger.App.Mobile.Diag.FrameTimes(element, "after " + element.Name + " shown", 6);
#endif
        }

        private void OnAddContactClick()
        {
            if (Account == null) return;
            var dialog = new AddContactWindow(Account);
            dialog.Added += () => _ = LoadContactsAsync();
            dialog.ShowDialog(this);
        }

        // ---------------------------------------------------------------- row menus

        private void OnContactMenuRequested(ContactListPresenter.Contact contact, Control row)
        {
            if (contact == null || row == null) return;

            var menu = new ContextMenu();
            var send = new MenuItem { Header = "Send an instant message" };
            send.Click += (s, e) => OnContactActivated(contact);
            menu.Items.Add(send);

            if (contact.IsIncomingRequest)
            {
                var accept = new MenuItem { Header = "Accept contact request" };
                accept.Click += async (s, e) =>
                {
                    try
                    {
                        await Account.Session.Api.AcceptContactAsync(contact.User.Id);
                        await LoadContactsAsync();
                    }
                    catch (Exception ex) { SignedInState.Text = "Could not accept: " + ex.Message; }
                };
                menu.Items.Add(accept);
            }

            if (!contact.IsIncomingRequest && Settings != null)
            {
                var isFavorite = Settings.IsFavorite(contact.User.Id);
                var favorite = new MenuItem { Header = isFavorite ? "Remove from Favorites" : "Add to Favorites" };
                favorite.Click += (s, e) => { Settings.SetFavorite(contact.User.Id, !isFavorite); _contacts?.Render(); };
                menu.Items.Add(favorite);
            }

            menu.Items.Add(new Separator());
            var remove = new MenuItem { Header = contact.IsIncomingRequest ? "Ignore request" : "Remove contact" };
            remove.Click += async (s, e) =>
            {
                try
                {
                    await Account.Session.Api.RemoveContactAsync(contact.User.Id);
                    await LoadContactsAsync();
                }
                catch (Exception ex) { SignedInState.Text = "Could not remove the contact: " + ex.Message; }
            };
            menu.Items.Add(remove);

            var block = new MenuItem { Header = "Block" };
            block.Click += async (s, e) =>
            {
                try
                {
                    await Account.Session.Api.BlockAsync(contact.User.Id);
                    await LoadContactsAsync();
                }
                catch (Exception ex) { SignedInState.Text = "Could not block the contact: " + ex.Message; }
            };
            menu.Items.Add(block);

            menu.Open(row);
        }

        private void OnRoomMenuRequested(Room room, Control row)
        {
            if (room == null || row == null) return;

            var menu = new ContextMenu();
            var open = new MenuItem { Header = "Open group conversation" };
            open.Click += (s, e) => OnRoomActivated(room);
            menu.Items.Add(open);
            menu.Items.Add(new Separator());

            var archive = new MenuItem { Header = room.Archived ? "Unarchive group" : "Archive group" };
            archive.Click += async (s, e) =>
            {
                try
                {
                    await Account.Session.Api.ArchiveRoomAsync(room.Id, !room.Archived);
                    await LoadContactsAsync();
                }
                catch (Exception ex) { SignedInState.Text = "Could not archive the group: " + ex.Message; }
            };
            menu.Items.Add(archive);

            var leave = new MenuItem { Header = "Leave group" };
            leave.Click += async (s, e) =>
            {
                try
                {
                    await Account.Session.Api.LeaveRoomAsync(room.Id);
                    await LoadContactsAsync();
                }
                catch (Exception ex) { SignedInState.Text = "Could not leave the group: " + ex.Message; }
            };
            menu.Items.Add(leave);

            menu.Open(row);
        }

        private void OnNewGroupClick()
        {
            if (Account == null) return;
            var dialog = new NewGroupWindow(Account);
            dialog.Created += room =>
            {
                _ = LoadContactsAsync();
                if (room != null) OpenConversation(room, room.Name);
            };
            dialog.ShowDialog(this);
        }

        private async Task SetPresenceAsync(string status)
        {
            try
            {
                if (Account == null) return;
                var me = Account.Me;
                await Account.Session.SetPresenceAsync(status, me == null ? string.Empty : me.StatusMessage ?? string.Empty);
                if (me != null) me.Status = status;
                MyStatus.Text = "(" + StatusWord(status) + ")";
                _myTile.SetStatus(status == PresenceStatus.Invisible ? PresenceStatus.Offline : status);
            }
            catch (Exception ex)
            {
                Log.Write("presence: " + ex.Message);
            }
        }

        private async Task SignOutAndShowPanelAsync()
        {
            if (Account == null || _busy) return;

            foreach (var window in _conversations.Values.ToList()) window.Close();
            foreach (var window in _calls.Values.ToList()) window.Close();

            SetBusy(true, null);
            try
            {
                Account.Session.ConnectionChanged -= OnConnectionChanged;
#if ANDROID
                Account.Session.Faulted -= OnSessionFaulted;
#endif
                Account.Session.Ready -= OnSessionReady;
                Account.Session.PresenceChanged -= OnPresenceChanged;
                Account.Session.ContactsChanged -= OnContactsChanged;
                Account.Session.MessageAdded -= OnMessageForToast;
                Account.Session.IncomingCall -= OnIncomingCall;
                Account.Session.CallStateChanged -= OnCallStateChanged;
                Account.Session.CallEnded -= OnCallEnded;
                Account.Session.Nudged -= OnNudgedAnywhere;
                Account.Session.RoomChanged -= OnRoomChanged;
                Account.Session.RoomRemoved -= OnRoomRemoved;
                await Account.SignOutAsync();
            }
            catch (Exception ex)
            {
                Log.Write("sign out: " + ex.Message);
            }
            finally
            {
                _signedIn = false;
                _contacts = null;
                _onlineSeen.Clear();
                ContactRows.Children.Clear();
                SignedInView.IsVisible = false;
                SignInView.IsVisible = true;
                FadeIn(SignInView);
                RestoreSavedSignIn();
                SetBusy(false, null);
                Username.Focus();
            }
        }

        // ---------------------------------------------------------------- panel state

        private void SyncChecks(CheckBox source)
        {
            if (_settingChecks) return;
            _settingChecks = true;
            try
            {
                if (source == RememberMe && RememberMe.IsChecked != true)
                {
                    RememberPassword.IsChecked = false;
                    SignInAutomatically.IsChecked = false;
                }
                else if (source == RememberPassword && RememberPassword.IsChecked == true)
                {
                    RememberMe.IsChecked = true;
                }
                else if (source == RememberPassword && RememberPassword.IsChecked != true)
                {
                    SignInAutomatically.IsChecked = false;
                }
                else if (source == SignInAutomatically && SignInAutomatically.IsChecked == true)
                {
                    RememberMe.IsChecked = true;
                    RememberPassword.IsChecked = true;
                }
            }
            finally
            {
                _settingChecks = false;
            }
        }

        private void SetBusy(bool busy, string status)
        {
            _busy = busy;
            Username.IsReadOnly = busy;
            Password.IsEnabled = !busy;
            RememberMe.IsEnabled = !busy;
            RememberPassword.IsEnabled = !busy;
            SignInAutomatically.IsEnabled = !busy;
            SignInButton.IsEnabled = !busy;
            Cursor = busy ? new Cursor(StandardCursorType.Wait) : Cursor.Default;
            if (status != null) SetStatus(status, false);
        }

        private void SetStatus(string message, bool isError)
        {
            if (string.IsNullOrEmpty(message))
            {
                ClearStatus();
                return;
            }
            SignInStatus.Text = message;
            SignInStatus.Foreground = Hearth.HearthResources.Brush(isError ? "Danger" : "Text");
            SignInStatus.IsVisible = true;
        }

        private void ClearStatus()
        {
            SignInStatus.Text = string.Empty;
            SignInStatus.IsVisible = false;
        }

        private static string Describe(Exception ex)
        {
            var hearth = ex as HearthException;
            if (hearth != null)
            {
                if (hearth.IsStandby && !string.IsNullOrEmpty(hearth.ServingUrl))
                    return "The server is moving. Try again in a moment.";
                if (hearth.IsRateLimited)
                {
                    return hearth.RetryAfterSeconds.HasValue
                        ? "Too many sign-in attempts. Try again in " + hearth.RetryAfterSeconds.Value + " seconds."
                        : "Too many sign-in attempts. Try again in a minute.";
                }
                if (hearth.StatusCode == System.Net.HttpStatusCode.Unauthorized)
                    return "The username or password is incorrect.";
                if (hearth.StatusCode == System.Net.HttpStatusCode.Forbidden)
                    return string.IsNullOrWhiteSpace(hearth.Message) ? "This account has been switched off." : hearth.Message;
                if (!string.IsNullOrWhiteSpace(hearth.Message)) return hearth.Message;
            }

            if (ex is HttpRequestException)
                return "Hearth Live Messenger can't connect right now. Check your connection and try again.";
            if (ex is OperationCanceledException)
                return "The server took too long to answer. Try again.";
            return string.IsNullOrWhiteSpace(ex == null ? null : ex.Message)
                ? "Something went wrong while signing in. Try again."
                : ex.Message;
        }

        // ---------------------------------------------------------------- window behaviour

        public void ShowFromTray()
        {
            if (!IsVisible) Show();
            if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;
            Activate();
        }

        public void CloseForExit()
        {
            _exiting = true;
            Close();
        }

        protected override void OnClosing(WindowClosingEventArgs e)
        {
            if (TrayEnabled && !_exiting && e.CloseReason == WindowCloseReason.WindowClosing)
            {
                e.Cancel = true;
                HiddenToTray?.Invoke();
                Hide();
                return;
            }

            foreach (var window in _conversations.Values.ToList()) window.Close();
            foreach (var window in _calls.Values.ToList()) window.Close();
            base.OnClosing(e);
        }

        /// <summary>The links point at the Hearth server's own pages instead of live.com.</summary>
        private string ServerPage(string path)
        {
            if (Account == null) return null;
            return Account.ServerUrl.TrimEnd('/') + path;
        }

        internal static void Open(string url)
        {
            if (string.IsNullOrEmpty(url)) return;
#if ANDROID
            Mobile.Platform.OpenUrl(url);
#else
            try { Process.Start(new ProcessStartInfo("xdg-open", url) { UseShellExecute = false }); }
            catch (Exception ex) { Log.Write("open " + url + ": " + ex.Message); }
#endif
        }

        internal static string Displayable(string text)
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
    }
}
