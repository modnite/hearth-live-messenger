using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Linq;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using HearthLiveMessenger.Core;
using HearthLiveMessenger.App.ContactList;
using HearthLiveMessenger.App.Infrastructure;

namespace HearthLiveMessenger.App
{
    public partial class MainWindow : Window
    {
        private bool _exiting;
        private bool _busy;
        private bool _settingChecks;
        private bool _signedIn;
        private CancellationTokenSource _signInCancellation;

        // Presence as this client last set or saw it; Busy keeps the client quiet.
        private string _myStatus = PresenceStatus.Online;
        // True while we put the user in Away because they were idle, so coming back
        // restores Available, but never overrides a status they picked themselves.
        private bool _autoAway;
        private IdleWatcher _idle;

        public MainWindow()
        {
            InitializeComponent();

            // The real client focuses the account field on open, showing its caret.
            Loaded += (s, e) => { if (!_signedIn) Username.Focus(); };
            MyName.SizeChanged += (s, e) => PositionHeaderStatus();

            // Pick up a status message or picture changed in another client.
            Activated += async (s, e) =>
            {
                if ((DateTime.UtcNow - _lastProfileRefresh).TotalSeconds < 15) return;
                _lastProfileRefresh = DateTime.UtcNow;
                await RefreshProfileAsync();
            };

            // Field text is painted by the client's rasteriser (GDI+); the TextBoxes
            // stay as invisible input hosts: keyboard, selection, clipboard, undo.
            UsernameText.Attach(Username, mask: false);
            PasswordText.Attach(Password, mask: true);
            SearchText.Attach(Search, mask: false);
            Search.TextChanged += (s, e) => { UpdateSearchCue(); _contacts?.SetFilter(Search.Text); };
            UpdateSearchCue();

            // Checking a lower toggle implies the ones above it, like the client.
            RememberMe.Checked += (s, e) => SyncChecks(RememberMe);
            RememberMe.Unchecked += (s, e) => SyncChecks(RememberMe);
            RememberPassword.Checked += (s, e) => SyncChecks(RememberPassword);
            RememberPassword.Unchecked += (s, e) => SyncChecks(RememberPassword);
            SignInAutomatically.Checked += (s, e) => SyncChecks(SignInAutomatically);
            SignInAutomatically.Unchecked += (s, e) => SyncChecks(SignInAutomatically);
        }

        /// <summary>X hides to the notification area instead of closing (client behaviour).</summary>
        public bool TrayEnabled { get; set; } = true;

        /// <summary>Raised once each time the window is hidden by its close button.</summary>
        public event Action HiddenToTray;

        /// <summary>The account layer. Null means the app was started without one.</summary>
        public HearthAccount Account { get; set; }

        /// <summary>Set once a session exists; used by the shell to keep it alive.</summary>
        public bool IsSignedIn { get { return _signedIn; } }

        public event Action<HearthUser> SignedIn;
        public event Action SignedOut;

        // ---------------------------------------------------------------- startup

        /// <summary>Prefills the panel from the last session (word wheel aside).</summary>
        public void RestoreSavedSignIn()
        {
            if (Account == null) return;
            var settings = Account.Settings;

            if (settings.RememberUsername && !string.IsNullOrEmpty(settings.Username))
            {
                Username.Text = settings.Username;
            }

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

        /// <summary>
        /// Trades the stored device secret for a session. Returns false when there was
        /// nothing to try, so the caller can leave the sign-in panel exactly as captured.
        /// </summary>
        public async Task<bool> TryAutoSignInAsync()
        {
            if (Account == null) return false;
            if (!Account.Settings.SignInAutomatically || !Account.Settings.HasRememberedDevice) return false;

            SetBusy(true, "Signing in...");
            try
            {
                var result = await Account.TryAutoSignInAsync().ConfigureAwait(true);
                switch (result.Status)
                {
                    case AutoSignInStatus.SignedIn:
                        ClearStatus();
                        ShowSignedIn(result.User);
                        return true;

                    case AutoSignInStatus.Expired:
                        // The client puts the account name back and asks for the password.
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

            await SignInWithPasswordAsync(username, password, null).ConfigureAwait(true);
        }

        private async Task SignInWithPasswordAsync(string username, string password, string code)
        {
            var rememberUsername = RememberMe.IsChecked == true;
            var rememberPassword = RememberPassword.IsChecked == true;
            var automatic = SignInAutomatically.IsChecked == true;

            _signInCancellation = new CancellationTokenSource();
            SetBusy(true, "Signing in...");
            try
            {
                var user = await Account.SignInAsync(username, password, rememberUsername,
                    rememberPassword, automatic, code, _signInCancellation.Token).ConfigureAwait(true);
                ClearStatus();
                Password.Clear();
                ShowSignedIn(user);
            }
            catch (HearthException ex) when (ex.NeedsTwoFactor)
            {
                SetBusy(false, null);
                var entered = CodePromptWindow.Ask(this, ex.Message);
                if (string.IsNullOrWhiteSpace(entered))
                {
                    SetStatus(ex.Message, true);
                    return;
                }

                await SignInWithPasswordAsync(username, password, entered.Trim()).ConfigureAwait(true);
            }
            catch (OperationCanceledException) when (_signInCancellation != null
                                                       && _signInCancellation.IsCancellationRequested)
            {
                // The user pressed Cancel: back to the panel, nothing to report.
                ClearStatus();
            }
            catch (HearthException ex)
            {
                SetStatus(Describe(ex), true);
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

        /// <summary>Gives the session this PC's encryption identity, then learns which keys the server has for it. Chats that cannot be read yet say so.</summary>
        private System.Windows.Threading.DispatcherTimer _backupTimer;

        /// <summary>Every ten minutes, runs the automatic backup when it is due: the chosen interval has passed since the last good one and the time of day has come.</summary>
        private void StartBackupSchedule(BackupService backup)
        {
            if (_backupTimer != null) _backupTimer.Stop();
            _backupTimer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMinutes(10) };
            _backupTimer.Tick += async (s, e) =>
            {
                try
                {
                    var settings = backup.Settings;
                    if (settings.Schedule == BackupSchedule.Off || settings.Destinations.Count == 0) return;
                    var days = settings.Schedule == BackupSchedule.Daily ? 1 : settings.Schedule == BackupSchedule.Weekly ? 7 : 30;
                    var last = settings.LastRuns.Values.Where(r => r.Ok).Select(r => r.At).DefaultIfEmpty(0).Max();
                    var due = DateTimeOffset.FromUnixTimeMilliseconds(last).LocalDateTime.Date.AddDays(days).AddMinutes(settings.AtMinute);
                    if (DateTime.Now >= due) await backup.RunNowAsync(false);
                }
                catch (Exception) { }
            };
            _backupTimer.Start();
        }

        private void StartEncryption()
        {
            try
            {
                var e2ee = new E2ee(Account.Session.Api, new Infrastructure.DpapiKeyStore(Infrastructure.DataPaths.Root, Account.ServerUrl));
                Account.Session.E2ee = e2ee;
                var settings = Infrastructure.LocalSettings.Current;
                var backup = new BackupService(Account.Session,
                    new BackupSettings(System.IO.Path.Combine(Infrastructure.DataPaths.Root, "backup.json"), SignInStore.Protect, SignInStore.Unprotect),
                    () => Account.ServerUrl, () => settings.Dump(), values => settings.Restore(values));
                Infrastructure.AppServices.Backup = backup;
                StartBackupSchedule(backup);
                _ = Task.Run(async () =>
                {
                    try { await e2ee.InitAsync(false).ConfigureAwait(false); } catch (Exception) { }
                });
            }
            catch (Exception) { }
        }

        private void ShowSignedIn(HearthUser user)
        {
            _signedIn = true;

            ApplyProfileToHeader(user);
            UpdateSessionState();

            if (Account != null)
            {
                StartEncryption();
                Account.Session.ConnectionChanged += OnConnectionChanged;
                Account.Session.Ready += OnSessionReady;
                Account.Session.PresenceChanged += OnPresenceChanged;
                Account.Session.ContactsChanged += OnContactsChanged;
                Account.Session.MessageAdded += OnMessageForToast;
                Account.Session.IncomingCall += OnIncomingCall;
                Account.Session.CallStateChanged += OnCallStateChanged;
                Account.Session.CallEnded += OnCallEnded;
                Account.Session.RingStopped += OnRingStopped;
                Account.Session.CallDeclined += OnCallDeclined;
                Account.Session.RoomChanged += OnRoomChanged;
                Account.Session.RoomRemoved += OnRoomRemoved;
            }

            if (LocalSettings.Current.AppearOffline) _ = SetPresenceAsync(PresenceStatus.Invisible, automatic: true);

            _contacts = new ContactListPresenter(ContactRows, Account);
            _contacts.ContactActivated += OnContactActivated;
            _contacts.RoomActivated += OnRoomActivated;
            _contacts.ContactMenuRequested += OnContactMenuRequested;
            _contacts.RoomMenuRequested += OnRoomMenuRequested;
            _contacts.SetFilter(Search.Text);
            BuildModeStrip();
            _ = LoadContactsAsync();
            _ = LoadServerNewsAsync();
            _ = LoadAvatarAsync(user);
            StartIdleWatch();

            SignInView.Visibility = Visibility.Collapsed;
            SignedInView.Visibility = Visibility.Visible;
            FadeIn(SignedInView);

            if (OpenOptionsOnSignIn) ShowOptions();

            if (!string.IsNullOrEmpty(ToastPreview))
            {
                try
                {
                    var toast = new ToastWindow();
                    toast.Show("c says:", ToastPreview);
                }
                catch (Exception ex)
                {
                    try
                    {
                        System.IO.File.AppendAllText(
                            System.IO.Path.Combine(System.IO.Path.GetTempPath(), "hlm-errors.log"),
                            DateTime.Now.ToString("s") + " toast preview: " + ex + Environment.NewLine);
                    }
                    catch (Exception) { }
                }
            }

            SignedIn?.Invoke(user);
        }

        private ContactListPresenter _contacts;
        private readonly System.Collections.Generic.HashSet<string> _onlineSeen =
            new System.Collections.Generic.HashSet<string>(StringComparer.Ordinal);
        private readonly System.Collections.Generic.Dictionary<string, ConversationWindow> _conversations =
            new System.Collections.Generic.Dictionary<string, ConversationWindow>(StringComparer.Ordinal);
        private readonly System.Collections.Generic.Dictionary<string, CallWindow> _calls =
            new System.Collections.Generic.Dictionary<string, CallWindow>(StringComparer.Ordinal);

        // ---------------------------------------------------------------- calls

        private void OnIncomingCall(string roomId, string userId, string name)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string, string, string>(OnIncomingCall), roomId, userId, name);
                return;
            }
            if (Account == null || _calls.ContainsKey(roomId)) return;

            var room = FindRoom(roomId);
            if (room == null) return;

            Sounds.Play("newalert.wma");
            var title = room.IsDirect
                ? (Account.Session.Api.Me != null && Account.Session.Api.Me.Username == name ? name : name)
                : room.Name;
            OpenCall(room, title, incoming: true, callerName: name);
        }

        private void OnCallStateChanged(CallState state)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<CallState>(OnCallStateChanged), state);
                return;
            }
            if (state == null) return;

            CallWindow window;
            if (_calls.TryGetValue(state.RoomId, out window)) window.ApplyState(state);
        }

        private void OnCallEnded(string roomId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string>(OnCallEnded), roomId);
                return;
            }

            CallWindow window;
            if (_calls.TryGetValue(roomId, out window)) window.NotifyEnded();
        }

        private void OnRingStopped(string roomId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string>(OnRingStopped), roomId);
                return;
            }
            CallWindow window;
            if (_calls.TryGetValue(roomId, out window)) window.NotifyRingStopped();
        }

        private void OnCallDeclined(string roomId, string userId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string, string>(OnCallDeclined), roomId, userId);
                return;
            }
            CallWindow window;
            if (_calls.TryGetValue(roomId, out window)) window.NotifyDeclined(userId);
        }

        private void OpenCall(Room room, string title, bool incoming, string callerName, bool camera = true)
        {
            CallWindow window;
            if (_calls.TryGetValue(room.Id, out window))
            {
                if (window.WindowState == WindowState.Minimized) window.WindowState = WindowState.Normal;
                window.Activate();
                return;
            }

            window = new CallWindow(Account, room, title, incoming, callerName, camera) { Owner = this };
            _calls[room.Id] = window;
            window.Closed += (s, e) => _calls.Remove(room.Id);
            window.Show();
        }

        private void OnConversationStartedCall(Room room, string title, bool camera)
        {
            OpenCall(room, title, incoming: false, callerName: null, camera: camera);
        }

        // ---------------------------------------------------------------- conversations

        private async void OnContactActivated(ContactListPresenter.Contact contact)
        {
            if (Account == null) return;
            try
            {
                var room = await Account.Session.Api.OpenDirectMessageAsync(contact.User.Id).ConfigureAwait(true);
                if (room == null) return;
                var name = string.IsNullOrWhiteSpace(contact.User.DisplayName)
                    ? contact.User.Username
                    : contact.User.DisplayName;
                _contacts?.MarkRead(contact.User.Id);
                OpenConversation(room, name);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("open conversation: " + ex.Message);
                SetStatus("Could not start that conversation: " + ex.Message, true);
            }
        }

        private void OnRoomActivated(Room room)
        {
            if (room == null) return;
            _contacts?.MarkRead(room.Id);
            OpenConversation(room, room.Name);
        }

        private void OpenConversation(Room room, string title)
        {
            ConversationWindow window;
            if (_conversations.TryGetValue(room.Id, out window))
            {
                if (window.WindowState == WindowState.Minimized) window.WindowState = WindowState.Normal;
                window.Activate();
                return;
            }

            window = new ConversationWindow(Account, room, title)
            {
                AttachOnOpen = AttachPath,
            };
            window.StartedCall += OnConversationStartedCall;
            AttachPath = null;
            _conversations[room.Id] = window;
            window.Closed += (s, e) => _conversations.Remove(room.Id);
            window.Show();
            window.Activate();
        }

        private string _avatarPath;
        private DateTime _lastProfileRefresh = DateTime.MinValue;

        /// <summary>Name, personal message, presence and picture in the header.</summary>
        private void ApplyProfileToHeader(HearthUser user)
        {
            if (user == null) return;
            _fullName = string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName;
            _fullPersonalMessage = string.IsNullOrWhiteSpace(user.StatusMessage)
                ? "Share a quick message"
                : user.StatusMessage;
            MyName.Text = _fullName;
            MyPersonalMessage.Text = _fullPersonalMessage;
            ApplyMyStatus(user.Status);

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

        /// <summary>Shows my presence in the header and applies what it implies locally.</summary>
        private void ApplyMyStatus(string status)
        {
            if (string.IsNullOrEmpty(status)) status = PresenceStatus.Online;
            _myStatus = status;
            Sounds.Muted = status == PresenceStatus.Busy;
            MyStatus.Text = "(" + StatusWord(status) + ")";
            PositionHeaderStatus();
        }

        // ---------------------------------------------------------------- idle

        private void StartIdleWatch()
        {
            StopIdleWatch();
            var settings = Settings ?? LocalSettings.Load();
            _idle = new IdleWatcher
            {
                Threshold = settings.AwayWhenIdle
                    ? TimeSpan.FromMinutes(settings.AwayAfterMinutes)
                    : TimeSpan.Zero
            };
            _idle.BecameIdle += OnBecameIdle;
            _idle.BecameActive += OnBecameActive;
            _idle.Start();
        }

        private void StopIdleWatch()
        {
            if (_idle == null) return;
            _idle.BecameIdle -= OnBecameIdle;
            _idle.BecameActive -= OnBecameActive;
            _idle.Dispose();
            _idle = null;
            _autoAway = false;
        }

        private async void OnBecameIdle()
        {
            if (Account == null || _myStatus != PresenceStatus.Online) return;
            _autoAway = true;
            await SetPresenceAsync(PresenceStatus.Away, automatic: true);
        }

        private async void OnBecameActive()
        {
            if (!_autoAway) return;
            _autoAway = false;
            if (Account == null || _myStatus != PresenceStatus.Away) return;
            await SetPresenceAsync(PresenceStatus.Online, automatic: true);
        }

        private string _fullName = string.Empty;
        private string _fullPersonalMessage = string.Empty;
        private bool _positioningHeader;

        /// <summary>Right edge the header text and its arrows must stay inside (the header art is 294 wide).</summary>
        private const int HeaderTextRight = 286;

        /// <summary>
        /// Lays out "Name (Status) v" and "Personal message v": each arrow sits just after its text,
        /// and text too long for the header is cut with an ellipsis so it never runs under the arrow.
        /// </summary>
        private void PositionHeaderStatus()
        {
            if (_positioningHeader) return;
            _positioningHeader = true;
            try
            {
                var statusWidth = TextWidth(MyStatus);
                // name, 6 px gap, status, 5 px gap, 7 px arrow
                var nameBudget = HeaderTextRight - 87 - 6 - statusWidth - 5 - 7;
                FitText(MyName, _fullName, nameBudget);

                var left = 87 + TextWidth(MyName) + 6;
                if (left < 90) left = 90;
                Canvas.SetLeft(MyStatus, left);
                MyStatus.BackdropOriginX = left;
                MyStatus.BackdropOriginY = 22;

                var arrowLeft = left + statusWidth + 5;
                Canvas.SetLeft(NameArrow, arrowLeft);
                Canvas.SetLeft(NameMenuHit, left - 2);
                NameMenuHit.Width = arrowLeft + 9 - (left - 2);

                // personal message, 6 px gap, 5 px arrow
                FitText(MyPersonalMessage, _fullPersonalMessage, HeaderTextRight - 86 - 6 - 5);
                Canvas.SetLeft(PsmArrow, 86 + TextWidth(MyPersonalMessage) + 6);
            }
            finally
            {
                _positioningHeader = false;
            }
        }

        private static int TextWidth(Rendering.GdiText text)
        {
            text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            return (int)Math.Ceiling(text.DesiredSize.Width);
        }

        /// <summary>Shows <paramref name="full"/>, or as much of it as fits in <paramref name="budget"/> followed by "...".</summary>
        private static void FitText(Rendering.GdiText text, string full, int budget)
        {
            full = full ?? string.Empty;
            if (text.Text != full) text.Text = full;
            if (TextWidth(text) <= budget || full.Length == 0) return;
            int lo = 0, hi = full.Length;
            while (lo < hi)
            {
                var mid = (lo + hi + 1) / 2;
                text.Text = full.Substring(0, mid).TrimEnd() + "...";
                if (TextWidth(text) <= budget) lo = mid; else hi = mid - 1;
            }
            text.Text = full.Substring(0, lo).TrimEnd() + "...";
        }

        private async Task RefreshProfileAsync()
        {
            if (Account == null || !_signedIn) return;
            try
            {
                var me = await Account.Session.Api.GetMeAsync().ConfigureAwait(true);
                ApplyProfileToHeader(me);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("profile refresh: " + ex.Message);
            }
        }

        private async Task LoadAvatarAsync(HearthUser user)
        {
            if (Account == null || user == null || string.IsNullOrWhiteSpace(user.Avatar))
            {
                MyAvatar.Visibility = Visibility.Collapsed;
                return;
            }

            try
            {
                // user.Avatar is already a server path ("/api/avatars/...").
                var path = user.Avatar.StartsWith("/", StringComparison.Ordinal)
                    ? user.Avatar
                    : "/" + user.Avatar;
                var bitmap = await AvatarCache.GetAsync(Account.Session.Api, path).ConfigureAwait(true);
                if (bitmap == null) return;

                MyAvatar.Clip = new RectangleGeometry(new Rect(0, 0, 48, 48), 2, 2);
                MyAvatar.Source = bitmap;
                MyAvatar.Visibility = Visibility.Visible;
            }
            catch (Exception ex)
            {
                Debug.WriteLine("avatar: " + ex.Message);
                MyAvatar.Visibility = Visibility.Collapsed;
            }
        }
        // ---------------------------------------------------------------- toasts

        private ToastWindow _toast;
        private string _news1 = string.Empty;
        private string _news2 = string.Empty;
        private bool _newsVisible;

        private void OnMessageForToast(Message message)
        {
            try { HandleMessageForToast(message); }
            catch (Exception ex)
            {
                try
                {
                    System.IO.File.AppendAllText(
                        System.IO.Path.Combine(System.IO.Path.GetTempPath(), "hlm-errors.log"),
                        DateTime.Now.ToString("s") + " toast: " + ex + Environment.NewLine);
                }
                catch (Exception) { }
            }
        }

        private void HandleMessageForToast(Message message)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<Message>(OnMessageForToast), message);
                return;
            }
            if (message == null || Account == null) return;

            var me = Account.Me;
            if (me == null || message.UserId == me.Id) return;

            ConversationWindow open;
            var isOpen = _conversations.TryGetValue(message.RoomId, out open);
            if (isOpen && open.IsActive) return;

            Sounds.Play("newalert.wma");   // silent while Busy (Sounds.Muted)

            // An open conversation that is not in front flashes its taskbar button,
            // as the client does, instead of popping a toast over it.
            if (isOpen)
            {
                TaskbarFlash.Start(open);
                return;
            }

            _contacts?.NoteIncoming(message);

            // Busy means no pop-ups; the unread count on the contact row still shows.
            if (_myStatus == PresenceStatus.Busy) return;

            var sender = message.User == null
                ? "Conversation"
                : (string.IsNullOrWhiteSpace(message.User.DisplayName)
                    ? message.User.Username
                    : message.User.DisplayName);

            // A message in a room this session has not seen yet (a new chat or a
            // group someone just added us to): fetch the rooms so the list shows it.
            if (FindRoom(message.RoomId) == null) _ = RefreshRoomsAsync();

            if (!LocalSettings.Current.Toasts) return;
            var toastRoom = FindRoom(message.RoomId);
            if (toastRoom != null && message.UserId != Account.Me.Id)
            {
                var level = toastRoom.EffectiveNotifyLevel;
                var mine = (Account.Me.Username ?? "");
                if (toastRoom.IsMuted(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()) || level == "none") return;
                if (level == "mentions" && (mine.Length == 0 || (message.Body ?? "").IndexOf("@" + mine, StringComparison.OrdinalIgnoreCase) < 0)) return;
            }
            _toast?.Close();
            _toast = new ToastWindow();
            _toast.Opened += async () =>
            {
                var room = FindRoom(message.RoomId);
                if (room == null)
                {
                    await RefreshRoomsAsync();
                    room = FindRoom(message.RoomId);
                }
                if (room != null && Account != null) OpenConversation(room, room.Title(me.Id));
            };
            _toast.Show(sender + " says:", message.Body ?? string.Empty);
        }

        private void OnRoomChanged(Room room)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<Room>(OnRoomChanged), room);
                return;
            }
            if (room == null || Account == null) return;
            _contacts?.UpsertRoom(room);
            _ = SubscribeRoomAsync(room.Id);
        }

        private void OnRoomRemoved(string roomId)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<string>(OnRoomRemoved), roomId);
                return;
            }
            _contacts?.RemoveRoom(roomId);
        }

        /// <summary>Reloads the room list and hands any group the list lacks to the presenter.</summary>
        private async Task RefreshRoomsAsync()
        {
            if (Account == null) return;
            try
            {
                await Account.Session.RefreshRoomsAsync().ConfigureAwait(true);
                if (Account == null) return;
                foreach (var room in Account.Session.VisibleRooms)
                {
                    _contacts?.UpsertRoom(room);
                    await SubscribeRoomAsync(room.Id).ConfigureAwait(true);
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine("rooms: " + ex.Message);
            }
        }

        private async Task SubscribeRoomAsync(string roomId)
        {
            var realtime = Account == null ? null : Account.Session.Realtime;
            if (realtime == null || !realtime.IsOpen || string.IsNullOrEmpty(roomId)) return;
            try { await realtime.SubscribeAsync(roomId).ConfigureAwait(true); }
            catch (InvalidOperationException) { }
            catch (Exception ex) { Debug.WriteLine("subscribe: " + ex.Message); }
        }

        private Room FindRoom(string roomId)
        {
            if (Account == null) return null;
            foreach (var room in Account.Session.Rooms)
            {
                if (room.Id == roomId) return room;
            }
            return null;
        }

        private async Task LoadContactsAsync()
        {
            if (_contacts == null || Account == null) return;
            try
            {
                await _contacts.LoadAsync();

                // Listening on every room is what lets the client show a toast for
                // messages that arrive while no conversation is open.
                await Account.Session.RefreshRoomsAsync();

                // Warm the picture cache from the contact list so opening a chat
                // with history shows the tiles immediately.
                var avatarPaths = Account.Session.VisibleRooms
                    .SelectMany(r => r.Members ?? new System.Collections.Generic.List<RoomMember>())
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
                Debug.WriteLine("contact list: " + ex.Message);
            }
        }

        private void OnPresenceChanged(HearthUser user)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<HearthUser>(OnPresenceChanged), user);
                return;
            }
            var cameOnline = user.Status == PresenceStatus.Online && _onlineSeen.Add(user.Id);
            if (cameOnline) Sounds.Play("online.wma");
            _contacts?.ApplyPresence(user);
        }

        // ---------------------------------------------------------------- info bar

        /// <summary>Set from --news so the bar can be verified against the reference.</summary>
        public string NewsOverride { get; set; }

        /// <summary>Set from --toast to preview the notification window.</summary>
        public string ToastPreview { get; set; }

        /// <summary>Local preferences (sounds, tray behaviour).</summary>
        public LocalSettings Settings { get; set; }

        /// <summary>Set from --options to open the sheet right after sign-in.</summary>
        public bool OpenOptionsOnSignIn { get; set; }

        /// <summary>Set from --attach to send a file in the first conversation.</summary>
        public string AttachPath { get; set; }

        /// <summary>Opens the Options sheet (tray menu, status menu).</summary>
        public async void SetPresenceFromTray(string status) { await SetPresenceAsync(status).ConfigureAwait(true); }

        public void ShowOptions()
        {
            if (Account == null) return;
            var dialog = new OptionsWindow(Account, Settings ?? LocalSettings.Load(), Environment.GetEnvironmentVariable("HLM_OPTIONS_PAGE")) { Owner = this };
            dialog.Saved += user =>
            {
                if (user == null) return;
                ApplyProfileToHeader(user);
            };
            dialog.SettingsChanged += () => { if (_signedIn) StartIdleWatch(); };
            dialog.ShowDialog();
        }

        private async Task LoadServerNewsAsync()
        {
            if (Account == null) return;
            try
            {
                var config = await Account.Session.Api.GetAuthConfigAsync().ConfigureAwait(true);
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
                ShowInfoBar(true);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("server news: " + ex.Message);
            }
        }

        private static string[] Wrap(string text, int width, int maxLines)
        {
            var lines = new System.Collections.Generic.List<string>();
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
                // More text than fits: mark the last line.
                var last = lines[lines.Count - 1];
                if (last.Length > width - 3) last = last.Substring(0, width - 3);
                lines[lines.Count - 1] = last + "...";
            }
            return lines.ToArray();
        }

        /// <summary>Click the "Connected to…" line to clear it; Options › Appearance brings it back.</summary>
        private void OnConnectionLineClick(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            Infrastructure.LocalSettings.Current.HideConnection = true;
            UpdateSessionState();
        }

        /// <summary>The bottom strip of the design: Contacts, Rooms, Calls and Archive, the open one highlighted.</summary>
        private void BuildModeStrip()
        {
            ModeStrip.Children.Clear();
            foreach (var name in new[] { "Contacts", "Rooms", "Calls", "Archive" })
            {
                var label = name;
                var tab = new Border { Cursor = System.Windows.Input.Cursors.Hand, BorderBrush = new SolidColorBrush(Color.FromRgb(0xD8, 0xE8, 0xF0)), BorderThickness = new Thickness(0, 1, 0, 0) };
                var text = new TextBlock { Text = label, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, FontSize = 12, FontWeight = FontWeights.SemiBold };
                tab.Child = text;
                Action paint = () =>
                {
                    var on = _contacts.Mode == label;
                    tab.Background = on ? (Brush)new LinearGradientBrush(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90) : Brushes.Transparent;
                    text.Foreground = new SolidColorBrush(on ? Color.FromRgb(0x0A, 0x4A, 0x6B) : Color.FromRgb(0x35, 0x5A, 0x88));
                };
                paint(); 
                tab.MouseLeftButtonDown += (s, e) => { _contacts.SetMode(label); foreach (Border b in ModeStrip.Children) b.Tag = null; RepaintModeStrip(); };
                ModeStrip.Children.Add(tab);
            }
        }

        private void RepaintModeStrip()
        {
            var names = new[] { "Contacts", "Rooms", "Calls", "Archive" };
            for (var i = 0; i < ModeStrip.Children.Count; i++)
            {
                var tab = (Border)ModeStrip.Children[i];
                var on = _contacts.Mode == names[i];
                tab.Background = on ? (Brush)new LinearGradientBrush(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90) : Brushes.Transparent;
                ((TextBlock)tab.Child).Foreground = new SolidColorBrush(on ? Color.FromRgb(0x0A, 0x4A, 0x6B) : Color.FromRgb(0x35, 0x5A, 0x88));
            }
        }

        private void ShowInfoBar(bool visible)
        {
            InfoBar.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;

            // The list starts under the bar when it is shown, at the header when not.
            // It lives in a Grid row (top 147 = header 127 + wash 20), so push it below
            // the bar (bottom 165, +4 gap) with a margin and let the row size it as the
            // window resizes. Hidden, it keeps its row top as before.
            const double rowTop = 147;
            ContactScroll.Margin = new Thickness(0, visible ? 169 - rowTop : 0, 0, 0);
            ContactScroll.ClearValue(FrameworkElement.HeightProperty);
        }

        private void OnInfoBarClose(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            // Closing the news dismisses it for this session, as in the client.
            _noticeTimer?.Stop();
            _newsVisible = false;
            ShowInfoBar(false);
        }

        private void OnContactsChanged()
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action(OnContactsChanged));
                return;
            }
            _ = LoadContactsAsync();
        }

        private void OnSessionReady(HearthUser me, System.Collections.Generic.IReadOnlyList<HearthUser> online,
            System.Collections.Generic.IReadOnlyList<CallState> calls)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action(() => OnSessionReady(me, online, calls)));
                return;
            }
            // The sign-in answer carries the status stored while we were offline ("offline");
            // the real-time ready frame carries the one the server restored on connect.
            if (me != null && _signedIn && !string.IsNullOrEmpty(me.Status)) ApplyMyStatus(me.Status);
            UpdateSessionState();
        }

        private void OnConnectionChanged(RealtimeState state)
        {
            if (!Dispatcher.CheckAccess())
            {
                Dispatcher.BeginInvoke(new Action<RealtimeState>(OnConnectionChanged), state);
                return;
            }
            UpdateSessionState();
        }

        private void UpdateSessionState()
        {
            if (Account == null) return;
            var state = Account.Session.ConnectionState;
            UpdateConnectionBanner(state);
            string text;
            switch (state)
            {
                case RealtimeState.Open:
                    text = "Connected to " + Account.Session.Api.BaseUri.Host;
                    break;
                case RealtimeState.Connecting:
                case RealtimeState.Reconnecting:
                    text = "Connecting...";
                    break;
                case RealtimeState.Closed:
                    text = "Disconnected. Trying again shortly.";
                    break;
                default:
                    text = "Signed in.";
                    break;
            }
            SignedInState.Text = Infrastructure.LocalSettings.Current.HideConnection && state == RealtimeState.Open ? string.Empty : text;
            SignedInDot.Source = Rendering.AppImages.Load(state == RealtimeState.Open || state == RealtimeState.Idle
                ? "Assets/presence-online.png"
                : state == RealtimeState.Closed ? "Assets/presence-offline.png" : "Assets/presence-away.png");
        }

        /// <summary>While the socket is down the news bar explains why the list looks stale.</summary>
        private void UpdateConnectionBanner(RealtimeState state)
        {
            if (state == RealtimeState.Open)
            {
                if (_newsVisible)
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

        private void UpdateSearchCue()
        {
            SearchCue.Visibility = Search.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        }

        private void OnSearchTextChanged(object sender, TextChangedEventArgs e)
        {
            UpdateSearchCue();
            _contacts?.SetFilter(Search.Text);
        }

        // ---------------------------------------------------------------- status menu

        private void OnStatusMenuClick(object sender, MouseButtonEventArgs e)
        {
            if (!_signedIn || Account == null) return;
            e.Handled = true;
            var anchor = sender as FrameworkElement;
            var menu = new StatusMenuWindow(Account.Me == null ? null : Account.Me.Status);
            // The menu drops from the header's left edge, under the name line, wherever the
            // (moving) name arrow is. PointToScreen gives device pixels; Left/Top are DIPs.
            var header = anchor != null ? anchor.Parent as FrameworkElement : null;
            var source = header != null ? PresentationSource.FromVisual(header) : null;
            if (header != null && source != null && source.CompositionTarget != null)
            {
                var point = header.PointToScreen(new Point(-2, 36));
                point = source.CompositionTarget.TransformFromDevice.Transform(point);
                menu.Left = point.X;
                menu.Top = point.Y;
            }

            menu.PresenceChosen += async status => await SetPresenceAsync(status).ConfigureAwait(true);
            menu.SignOutChosen += async () => await SignOutAndShowPanelAsync().ConfigureAwait(true);
            menu.ShowDialog();
        }

        /// <summary>The client fades between the sign-in panel and the list.</summary>
        private static void FadeIn(UIElement element)
        {
            element.Opacity = 0;
            element.BeginAnimation(UIElement.OpacityProperty,
                new System.Windows.Media.Animation.DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180)));
        }

        private void OnAddContactClick(object sender, MouseButtonEventArgs e)
        {
            if (Account == null) return;
            e.Handled = true;

            var dialog = new AddWindow(Account) { Owner = this };
            dialog.Added += () => _ = LoadContactsAsync();
            dialog.ShowDialog();
        }

        // ---------------------------------------------------------------- row menus

        private static string ContactName(ContactListPresenter.Contact contact)
        {
            var user = contact == null ? null : contact.User;
            if (user == null) return "this contact";
            return string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName;
        }

        private void OnContactMenuRequested(ContactListPresenter.Contact contact, UIElement row)
        {
            if (contact == null || row == null) return;

            var menu = new ContextMenu { PlacementTarget = row, Placement = System.Windows.Controls.Primitives.PlacementMode.MousePoint };
            var send = new MenuItem { Header = "Send an instant message" };
            send.Click += (s, e) => OnContactActivated(contact);
            menu.Items.Add(send);

            menu.Items.Add(new Separator());
            var remove = new MenuItem { Header = "Remove contact" };
            remove.Click += async (s, e) =>
            {
                if (!MessageDialog.Confirm(this, "Remove " + ContactName(contact) + " from your contacts?",
                        "You can add them again later.", "Remove", "Cancel"))
                    return;
                try
                {
                    await Account.Session.Api.RemoveContactAsync(contact.User.Id).ConfigureAwait(true);
                    await LoadContactsAsync().ConfigureAwait(true);
                }
                catch (Exception ex) { SetStatus("Could not remove the contact: " + ex.Message, true); }
            };
            menu.Items.Add(remove);

            var block = new MenuItem { Header = "Block" };
            block.Click += async (s, e) =>
            {
                if (!MessageDialog.Confirm(this, "Block " + ContactName(contact) + "?",
                        null, "Block", "Cancel"))
                    return;
                try
                {
                    await Account.Session.Api.BlockAsync(contact.User.Id).ConfigureAwait(true);
                    await LoadContactsAsync().ConfigureAwait(true);
                }
                catch (Exception ex) { SetStatus("Could not block the contact: " + ex.Message, true); }
            };
            menu.Items.Add(block);

            menu.IsOpen = true;
        }

        private void OnRoomMenuRequested(Room room, UIElement row)
        {
            if (room == null || row == null) return;

            var menu = new ContextMenu { PlacementTarget = row, Placement = System.Windows.Controls.Primitives.PlacementMode.MousePoint };

            var open = new MenuItem { Header = "Open group conversation" };
            open.Click += (s, e) => OnRoomActivated(room);
            menu.Items.Add(open);

            menu.Items.Add(new Separator());
            var archive = new MenuItem { Header = room.Archived ? "Unarchive group" : "Archive group" };
            archive.Click += async (s, e) =>
            {
                try
                {
                    await Account.Session.Api.ArchiveRoomAsync(room.Id, !room.Archived).ConfigureAwait(true);
                    await LoadContactsAsync().ConfigureAwait(true);
                }
                catch (Exception ex) { SetStatus("Could not archive the group: " + ex.Message, true); }
            };
            menu.Items.Add(archive);

            var leave = new MenuItem { Header = "Leave group" };
            leave.Click += async (s, e) =>
            {
                if (!MessageDialog.Confirm(this, "Leave " + (string.IsNullOrWhiteSpace(room.Name) ? "this group" : room.Name) + "?",
                        "You'll stop getting its messages unless someone adds you again.", "Leave", "Cancel"))
                    return;
                try
                {
                    await Account.Session.Api.LeaveRoomAsync(room.Id).ConfigureAwait(true);
                    await LoadContactsAsync().ConfigureAwait(true);
                }
                catch (Exception ex) { SetStatus("Could not leave the group: " + ex.Message, true); }
            };
            menu.Items.Add(leave);

            menu.IsOpen = true;
        }

        private void OnNewGroupClick(object sender, MouseButtonEventArgs e)
        {
            if (Account == null) return;
            e.Handled = true;

            var dialog = new AddWindow(Account) { Owner = this };
            dialog.Created += room =>
            {
                _ = LoadContactsAsync();
                if (room != null) OpenConversation(room, room.Name);
            };
            dialog.ShowDialog();
        }

        private async System.Threading.Tasks.Task SetPresenceAsync(string status, bool automatic = false)
        {
            // A status the user picks by hand ends any automatic Away.
            if (!automatic) _autoAway = false;
            try
            {
                if (Account == null) return;
                var me = Account.Me;
                await Account.Session.SetPresenceAsync(status,
                    me == null ? string.Empty : me.StatusMessage ?? string.Empty).ConfigureAwait(true);
                ApplyMyStatus(status);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("presence: " + ex.Message);
            }
        }
        private async Task SignOutAndShowPanelAsync()
        {
            if (Account == null || _busy) return;

            SetBusy(true, null);
            try
            {
                Account.Session.ConnectionChanged -= OnConnectionChanged;
                Account.Session.Ready -= OnSessionReady;
                Account.Session.PresenceChanged -= OnPresenceChanged;
                Account.Session.ContactsChanged -= OnContactsChanged;
                Account.Session.MessageAdded -= OnMessageForToast;
                Account.Session.IncomingCall -= OnIncomingCall;
                Account.Session.CallStateChanged -= OnCallStateChanged;
                Account.Session.CallEnded -= OnCallEnded;
                Account.Session.RingStopped -= OnRingStopped;
                Account.Session.CallDeclined -= OnCallDeclined;
                Account.Session.RoomChanged -= OnRoomChanged;
                Account.Session.RoomRemoved -= OnRoomRemoved;
                await Account.SignOutAsync().ConfigureAwait(true);
            }
            catch (Exception ex)
            {
                Debug.WriteLine(ex.Message);
            }
            finally
            {
                _signedIn = false;
                StopIdleWatch();
                Sounds.Muted = false;
                _myStatus = PresenceStatus.Online;
                _contacts = null;
                ContactRows.Children.Clear();
                SignedInView.Visibility = Visibility.Collapsed;
                SignInView.Visibility = Visibility.Visible;
                FadeIn(SignInView);
                RestoreSavedSignIn();
                SetBusy(false, null);
                Username.Focus();
                SignedOut?.Invoke();
            }
        }

        private async void OnSignOutClick(object sender, MouseButtonEventArgs e)
        {
            await SignOutAndShowPanelAsync().ConfigureAwait(true);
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
            Mouse.OverrideCursor = busy ? Cursors.Wait : null;

            if (status != null) SetStatus(status, false);

            // Progress text gets moving dots and a way out; failures stop both.
            if (busy && status != null) StartProgressDots(status);
            else StopProgressDots();
            SignInCancel.Visibility = busy && _signInCancellation != null && !_signedIn
                ? Visibility.Visible
                : Visibility.Collapsed;
        }

        private System.Windows.Threading.DispatcherTimer _dots;

        private void StartProgressDots(string status)
        {
            StopProgressDots();
            var stem = status.TrimEnd('.', ' ');
            var step = 0;
            _dots = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromMilliseconds(400) };
            _dots.Tick += (s, e) =>
            {
                step = (step + 1) % 4;
                SignInStatus.Text = stem + new string('.', step);
            };
            SignInStatus.Text = stem;
            _dots.Start();
        }

        private void StopProgressDots()
        {
            if (_dots == null) return;
            _dots.Stop();
            _dots = null;
        }

        private void OnCancelSignInClick(object sender, MouseButtonEventArgs e)
        {
            try { _signInCancellation?.Cancel(); }
            catch (ObjectDisposedException) { }
        }

        private void SetStatus(string message, bool isError)
        {
            if (string.IsNullOrEmpty(message))
            {
                ClearStatus();
                return;
            }

            // Signed in, the sign-in panel is hidden: say it in the news bar instead,
            // where the user can actually see it.
            if (_signedIn)
            {
                ShowNotice(message);
                return;
            }

            StopProgressDots();
            SignInStatus.Text = message;
            SignInStatus.Foreground = isError
                ? new SolidColorBrush(Color.FromRgb(0xB0, 0x2A, 0x2A))
                : new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33));
            SignInStatusPanel.Background = isError
                ? new SolidColorBrush(Color.FromRgb(0xFF, 0xF4, 0xF2))
                : Brushes.Transparent;
            SignInStatusPanel.BorderBrush = isError
                ? new SolidColorBrush(Color.FromRgb(0xE8, 0xBC, 0xB4))
                : Brushes.Transparent;
            SignInStatusPanel.Visibility = Visibility.Visible;
        }

        private System.Windows.Threading.DispatcherTimer _noticeTimer;

        /// <summary>A short-lived message in the news bar; the bar returns to its usual content after.</summary>
        private void ShowNotice(string message)
        {
            var lines = Wrap(message.Trim(), 42, 2);
            InfoLine1.Text = lines.Length > 0 ? lines[0] : string.Empty;
            InfoLine2.Text = lines.Length > 1 ? lines[1] : string.Empty;
            ShowInfoBar(true);

            _noticeTimer?.Stop();
            _noticeTimer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(8) };
            _noticeTimer.Tick += (s, e) =>
            {
                _noticeTimer.Stop();
                if (Account != null) UpdateConnectionBanner(Account.Session.ConnectionState);
                else ShowInfoBar(false);
            };
            _noticeTimer.Start();
        }

        private void ClearStatus()
        {
            StopProgressDots();
            SignInStatus.Text = string.Empty;
            SignInStatusPanel.Visibility = Visibility.Collapsed;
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
                    return string.IsNullOrWhiteSpace(hearth.Message)
                        ? "This account has been switched off."
                        : hearth.Message;
                if (!string.IsNullOrWhiteSpace(hearth.Message)) return hearth.Message;
            }

            if (ex is HttpRequestException)
                return "Hearth Live Messenger can't connect right now. Check your connection and try again.";
            if (ex is OperationCanceledException)
                return "The server took too long to answer. Try again.";
            return string.IsNullOrWhiteSpace(ex.Message)
                ? "Something went wrong while signing in. Try again."
                : ex.Message;
        }

        // ---------------------------------------------------------------- window behaviour

        /// <summary>Brings the window back from the tray, taskbar or a second launch.</summary>
        public void ShowFromTray()
        {
            if (!IsVisible) Show();
            if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;

            Activate();
            Focus();
            var handle = new WindowInteropHelper(this).Handle;
            if (handle != IntPtr.Zero) SetForegroundWindow(handle);
        }

        /// <summary>Closes for real, bypassing close-to-tray.</summary>
        public void CloseForExit()
        {
            _exiting = true;
            Close();
        }

        protected override void OnClosing(CancelEventArgs e)
        {
            if (TrayEnabled && !_exiting)
            {
                e.Cancel = true;
                Hide();
                HiddenToTray?.Invoke();
                return;
            }

            base.OnClosing(e);
        }

        [DllImport("user32.dll")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetForegroundWindow(IntPtr handle);

        private async void OnSignUpClick(object sender, MouseButtonEventArgs e)
        {
            if (Account == null || _busy || _signedIn) return;
            try
            {
                var info = await Account.Session.Api.GetServerInfoAsync().ConfigureAwait(true);
                var mode = info == null ? "open" : (info.Registration ?? "open");
                if (mode == "closed") { SetStatus("This server is not taking new accounts.", true); return; }
                var items = new List<Prompt.Item>();
                if (mode == "invite") items.Add(new Prompt.Item("Invite code", ""));
                items.Add(new Prompt.Item("Username", Username.Text ?? ""));
                items.Add(new Prompt.Item("Display name", ""));
                items.Add(new Prompt.Item("Password (8 or more characters)", "", true));
                items.Add(new Prompt.Item("Repeat password", "", true));
                var a = Prompt.Show(this, "Sign up", null, items.ToArray());
                if (a == null) return;
                var at = mode == "invite" ? 1 : 0;
                var invite = mode == "invite" ? a[0].Trim() : null;
                var name = a[at].Trim(); var shown = a[at + 1].Trim(); var password = a[at + 2];
                if (name.Length == 0 || password.Length < 8) { SetStatus("A username and a password of 8 or more characters are needed.", true); return; }
                if (password != a[at + 3]) { SetStatus("The two passwords are not the same.", true); return; }
                SetBusy(true, "Creating your account...");
                try { await Account.Session.Api.RegisterAsync(invite, name, shown.Length == 0 ? name : shown, password).ConfigureAwait(true); }
                finally { SetBusy(false, null); }
                Username.Text = name;
                await SignInWithPasswordAsync(name, password, null).ConfigureAwait(true);
            }
            catch (Exception ex) { SetStatus(Describe(ex), true); }
        }

        private void OnForgotPasswordClick(object sender, MouseButtonEventArgs e) { Open("https://account.live.com/password/reset"); }

        private void OnPrivacyClick(object sender, MouseButtonEventArgs e) { Open("https://privacy.microsoft.com/"); }

        private void OnServerStatusClick(object sender, MouseButtonEventArgs e) { Open("https://status.live.com/"); }

        private static void Open(string url)
        {
            try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); }
            catch (Exception ex) { Debug.WriteLine(ex.Message); }
        }
    }
}
