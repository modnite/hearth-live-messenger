using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options, the approved desktop design: nine pages, one per area of the Hearth server (Personal, Account and security, Privacy and contacts,
    /// Messages, Notifications and sounds, Files and backup, Calls, Appearance and skins, Server). A search box filters the pages. Settings that live on
    /// this PC are applied on OK or Apply; things the server owns (password, two-step, blocks, mutes, backups) act at once and say so.
    /// </summary>
    public partial class OptionsWindow : Window
    {
        private sealed class Page
        {
            public string Title;
            public string Keywords;
            public Action<StackPanel> Build;
            public TextBlock NavItem;
            public Border NavBox;
        }

        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;
        private readonly List<Page> _pages = new List<Page>();
        private readonly List<Action> _apply = new List<Action>();
        private Page _current;

        public OptionsWindow(HearthAccount account, LocalSettings settings, string startPage = null)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (settings == null) throw new ArgumentNullException("settings");
            InitializeComponent();
            _account = account;
            _settings = settings;

            AddPage("Personal", "name picture avatar status message profile", PersonalPage);
            AddPage("Account & security", "password username two-step code authenticator recovery remember device sign-in away offline", AccountPage);
            AddPage("Privacy & contacts", "friend code requests blocked block receipts typing", PrivacyPage);
            AddPage("Messages", "typing nudge shake enter send encrypted e2ee key", MessagesPage);
            AddPage("Notifications & sounds", "sound toast notification mute notify mentions tray crash report", NotificationsPage);
            AddPage("Files & backup", "backup restore folder webdav s3 ftp sftp server quota key download files photos encryption", FilesPage);
            AddPage("Calls", "call camera microphone webview2 livekit video", CallsPage);
            AddPage("Appearance & skins", "skin theme density text size colour", AppearancePage);
            AddPage("Server", "server version invite link registration limits features motd", ServerPage);

            foreach (var page in _pages)
            {
                var label = new TextBlock { Text = page.Title, Foreground = Brush("#355A88"), Padding = new Thickness(11, 7, 11, 7) };
                var box = new Border { CornerRadius = new CornerRadius(3), Child = label, Cursor = Cursors.Hand, Margin = new Thickness(0, 0, 0, 2), Tag = page };
                box.MouseLeftButtonUp += (s, e) => Show((Page)((Border)s).Tag);
                page.NavItem = label; page.NavBox = box;
                NavList.Children.Add(box);
            }
            Show(_pages.FirstOrDefault(p => startPage != null && p.Title.StartsWith(startPage, StringComparison.OrdinalIgnoreCase)) ?? _pages[0]);
        }

        /// <summary>Raised after the profile was saved, so the header can refresh.</summary>
        public event Action<HearthUser> Saved;

        /// <summary>Raised when the local preferences were applied.</summary>
        public event Action SettingsChanged;

        // ------------------------------------------------------------------ frame

        private void AddPage(string title, string keywords, Action<StackPanel> build)
        {
            _pages.Add(new Page { Title = title, Keywords = title.ToLowerInvariant() + " " + keywords, Build = build });
        }

        private void Show(Page page)
        {
            _current = page;
            foreach (var p in _pages)
            {
                var on = p == page;
                p.NavBox.Background = on ? (Brush)new LinearGradientBrush(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90) : Brushes.Transparent;
                p.NavBox.BorderBrush = on ? Brush("#9ADFFE") : Brushes.Transparent;
                p.NavBox.BorderThickness = new Thickness(1);
                p.NavItem.FontWeight = on ? FontWeights.SemiBold : FontWeights.Normal;
                p.NavItem.Foreground = Brush(on ? "#1B3C5A" : "#355A88");
            }
            PageHost.Children.Clear();
            _apply.Clear();
            _profileName = null; _profileMessage = null;
            PageHost.Children.Add(Title(page.Title));
            try { page.Build(PageHost); }
            catch (Exception ex) { PageHost.Children.Add(Note("This page could not be built: " + ex.Message)); }
            PageScroll.ScrollToTop();
            ResetLink.Visibility = Visibility.Collapsed;
        }

        private void OnSearchChanged(object sender, TextChangedEventArgs e)
        {
            var q = (SearchBox.Text ?? "").Trim().ToLowerInvariant();
            SearchHint.Visibility = q.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
            Page first = null;
            foreach (var p in _pages)
            {
                var hit = q.Length == 0 || q.Split(' ').All(w => p.Keywords.Contains(w));
                p.NavBox.Visibility = hit ? Visibility.Visible : Visibility.Collapsed;
                if (hit && first == null) first = p;
            }
            if (first != null && (_current == null || _current.NavBox.Visibility != Visibility.Visible)) Show(first);
        }

        private void OnResetPage(object sender, MouseButtonEventArgs e) { }

        private async void OnOk(object sender, RoutedEventArgs e) { if (await ApplyAllAsync()) Close(); }

        private async void OnApply(object sender, RoutedEventArgs e) { await ApplyAllAsync(); }

        private async Task<bool> ApplyAllAsync()
        {
            StatusText.Text = "";
            try
            {
                foreach (var a in _apply.ToList()) a();
                Infrastructure.Sounds.Enabled = _settings.SoundsEnabled;
                var handler = SettingsChanged;
                if (handler != null) handler();
                if (_profileName != null)
                {
                    var user = await _account.Session.Api.UpdateProfileAsync(displayName: (_profileName.Text ?? "").Trim(), statusMessage: (_profileMessage.Text ?? "").Trim()).ConfigureAwait(true);
                    var saved = Saved;
                    if (saved != null) saved(user);
                }
                return true;
            }
            catch (HearthException ex) { StatusText.Text = ex.Message; }
            catch (Exception ex) { StatusText.Text = "Could not save: " + ex.Message; }
            return false;
        }

        /// <summary>Runs a server action, shows its result in the footer, and keeps the window alive if it fails.</summary>
        private async void Run(Func<Task> work, string done = null, Action after = null)
        {
            StatusText.Foreground = Brush("#C03535");
            StatusText.Text = "";
            try
            {
                await work().ConfigureAwait(true);
                if (done != null) { StatusText.Foreground = Brush("#1F7A3A"); StatusText.Text = done; }
                if (after != null) after();
            }
            catch (OperationCanceledException) { }
            catch (Exception ex) { StatusText.Text = ex.Message; }
        }

        private HearthApiClient Api { get { return _account.Session.Api; } }

        // ------------------------------------------------------------------ small controls, to match the board

        private static SolidColorBrush Brush(string hex) { return (SolidColorBrush)new BrushConverter().ConvertFromString(hex); }

        private static TextBlock Title(string text) { return new TextBlock { Text = text, FontSize = 19, Foreground = Brush("#355A88"), Margin = new Thickness(0, 0, 0, 8) }; }

        /// <summary>Helper text is not wanted in the UI; the call sites stay so a state message can be restored, but nothing is shown.</summary>
        private static TextBlock Note(string text) { return new TextBlock { Visibility = Visibility.Collapsed }; }

        private static Border Group(string title, params UIElement[] rows)
        {
            var stack = new StackPanel();
            if (title != null) stack.Children.Add(new TextBlock { Text = title, FontWeight = FontWeights.SemiBold, FontSize = 13, Foreground = Brush("#355A88"), Margin = new Thickness(0, 0, 0, 7) });
            foreach (var r in rows)
            {
                var f = r as FrameworkElement;
                if (f != null && !(r is TextBlock)) f.Margin = new Thickness(0, 0, 0, 7);
                stack.Children.Add(r);
            }
            return new Border { Background = Brushes.White, BorderBrush = Brush("#D8E8F0"), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Padding = new Thickness(12, 10, 12, 10), Margin = new Thickness(0, 0, 0, 8), Child = stack };
        }

        private static StackPanel Row(string label, params UIElement[] items)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            if (label != null) row.Children.Add(new TextBlock { Text = label, Width = 130, VerticalAlignment = VerticalAlignment.Center });
            var first = true;
            foreach (var i in items)
            {
                var f = i as FrameworkElement;
                if (f != null && !first) f.Margin = new Thickness(8, 0, 0, 0);
                first = false;
                row.Children.Add(i);
            }
            return row;
        }

        private static TextBox Field(string text, double width, bool readOnly = false)
        {
            return new TextBox { Text = text ?? "", Width = width, Height = 24, VerticalContentAlignment = VerticalAlignment.Center, Padding = new Thickness(3, 0, 3, 0), BorderBrush = Brush("#8FB6CC"), IsReadOnly = readOnly };
        }

        private static Button Btn(string text, RoutedEventHandler click, double minWidth = 0)
        {
            var b = new Button { Content = text, Height = 23, Padding = new Thickness(12, 0, 12, 0), MinWidth = minWidth };
            b.Click += click;
            return b;
        }

        private static Border Tag(string text, bool server)
        {
            return new Border
            {
                Background = Brush(server || text == "skin" ? "#E6F2F9" : "#FFF0D6"), CornerRadius = new CornerRadius(8), Padding = new Thickness(7, 1, 7, 1), VerticalAlignment = VerticalAlignment.Center,
                Child = new TextBlock { Text = text, FontSize = 10.5, Foreground = Brush(server || text == "skin" ? "#355A88" : "#7A4B00") },
            };
        }

        private const string ServerTag = "kept on the server", DeviceTag = "this PC only";

        private CheckBox Check(string text, bool value, Action<bool> apply, string tag = null, UIElement extra = null)
        {
            var box = new CheckBox { IsChecked = value, VerticalAlignment = VerticalAlignment.Center };
            var panel = new StackPanel { Orientation = Orientation.Horizontal };
            panel.Children.Add(new TextBlock { Text = text, VerticalAlignment = VerticalAlignment.Center });
            if (extra != null) { ((FrameworkElement)extra).Margin = new Thickness(6, 0, 0, 0); panel.Children.Add(extra); }
            if (tag != null) { var t = Tag(tag, tag == ServerTag); t.Margin = new Thickness(8, 0, 0, 0); panel.Children.Add(t); }
            box.Content = panel;
            _apply.Add(() => apply(box.IsChecked == true));
            return box;
        }

        // ------------------------------------------------------------------ 1. Personal

        private TextBox _profileName, _profileMessage;

        private void PersonalPage(StackPanel host)
        {
            var me = _account.Me;
            _profileName = Field(me == null ? "" : me.DisplayName, 300);
            _profileMessage = Field(me == null ? "" : me.StatusMessage, 300);
            host.Children.Add(Group("Profile",
                Row("Display name", _profileName),
                Row("Personal message", _profileMessage),
                Note("Shown to your contacts. 160 characters at most for the personal message.")));
            host.Children.Add(Group("Picture",
                Row(null, Btn("Choose picture…", (s, e) => ChoosePicture()), Btn("Remove picture", (s, e) => Run(async () => { var u = await Api.DeleteAvatarAsync(); var h = Saved; if (h != null) h(u); }, "Picture removed."))),
                Note("PNG, JPG, GIF or WebP up to 4 MiB. Everyone you talk to sees it.")));
            host.Children.Add(Group("Signed in",
                Row("Username", new TextBlock { Text = me == null ? "" : me.Username, VerticalAlignment = VerticalAlignment.Center }),
                Row("Server", new TextBlock { Text = _account.ServerUrl, VerticalAlignment = VerticalAlignment.Center })));
        }

        private void ChoosePicture()
        {
            var dialog = new Microsoft.Win32.OpenFileDialog { Title = "Choose a picture", Filter = "Pictures|*.png;*.jpg;*.jpeg;*.gif;*.webp" };
            if (dialog.ShowDialog(this) != true) return;
            Run(async () =>
            {
                using (var f = System.IO.File.OpenRead(dialog.FileName))
                {
                    var ext = System.IO.Path.GetExtension(dialog.FileName).ToLowerInvariant();
                    var mime = ext == ".png" ? "image/png" : ext == ".gif" ? "image/gif" : ext == ".webp" ? "image/webp" : "image/jpeg";
                    var user = await Api.UploadAvatarAsync(f, System.IO.Path.GetFileName(dialog.FileName), mime);
                    var h = Saved; if (h != null) h(user);
                }
            }, "Picture changed.");
        }

        // ------------------------------------------------------------------ 2. Account & security

        private void AccountPage(StackPanel host)
        {
            var me = _account.Me;
            var user = Field(me == null ? "" : me.Username, 180);
            host.Children.Add(Group("Sign-in",
                Row("Username", user, Btn("Change…", (s, e) =>
                {
                    var v = Prompt.Show(this, "Change username", "Your username is how people find you. Enter your password to change it.", new Prompt.Item("New username", user.Text), new Prompt.Item("Password", "", true));
                    if (v == null) return;
                    Run(async () => { var u = await Api.ChangeUsernameAsync(v[1], v[0].Trim()); var h = Saved; if (h != null) h(u); }, "Username changed.");
                })),
                Row("Password", Btn("Change password…", (s, e) =>
                {
                    var v = Prompt.Show(this, "Change password", "Use at least 8 characters.", new Prompt.Item("Current password", "", true), new Prompt.Item("New password", "", true), new Prompt.Item("New password again", "", true));
                    if (v == null) return;
                    if (v[1] != v[2]) { StatusText.Text = "The two new passwords are different."; return; }
                    Run(() => Api.ChangePasswordAsync(v[0], v[1]), "Password changed.");
                }), new TextBlock { Text = "8+ characters", Foreground = Brush("#777777"), VerticalAlignment = VerticalAlignment.Center })));
            host.Children.Add(TwoStepGroup());

            var saved = _account.Settings;
            host.Children.Add(Group("This computer",
                Check("Remember me", saved.RememberUsername, v => { saved.RememberUsername = v; Persist(); }),
                Check("Remember my password", saved.RememberPassword, v => { saved.RememberPassword = v; Persist(); }, "kept safe by Windows"),
                Check("Sign me in automatically", saved.SignInAutomatically, v => { saved.SignInAutomatically = v; Persist(); }),
                Row(null, Btn("Forget this device", (s, e) => Run(() => _account.ForgetRememberedDeviceAsync(), "This device was forgotten, here and on the server.")),
                    new TextBlock { Text = "Removes the remember-device token on the server too", Foreground = Brush("#777777"), VerticalAlignment = VerticalAlignment.Center })));

            var minutes = Field(_settings.AwayAfterMinutes.ToString(), 40);
            var idle = new StackPanel { Orientation = Orientation.Horizontal };
            idle.Children.Add(minutes);
            idle.Children.Add(new TextBlock { Text = " minutes idle", VerticalAlignment = VerticalAlignment.Center });
            host.Children.Add(Group("Presence",
                Check("Show me as Away after", _settings.AwayWhenIdle, v => _settings.AwayWhenIdle = v, DeviceTag, idle),
                Check("Appear offline when I sign in", _settings.AppearOffline, v => _settings.AppearOffline = v, DeviceTag)));
            _apply.Add(() => { int m; if (int.TryParse(minutes.Text, out m)) _settings.AwayAfterMinutes = m; });
        }

        private void Persist() { try { SignInStore.Save(DataPaths.SignInFile, _account.Settings); } catch (Exception) { } }

        private UIElement TwoStepGroup()
        {
            var state = new TextBlock { Text = "Checking…", VerticalAlignment = VerticalAlignment.Center };
            var actions = new StackPanel { Orientation = Orientation.Horizontal };
            var group = Group("Two-step sign-in", Row(null, state), actions, Note("When it is on, signing in asks for a code from your authenticator app."));
            Action refresh = null;
            refresh = async () =>
            {
                try
                {
                    var s = await Api.GetTwoStepAsync();
                    actions.Children.Clear();
                    if (s != null && s.Enabled)
                    {
                        state.Text = "Authenticator app is on. " + s.RecoveryLeft + " recovery codes left.";
                        actions.Children.Add(Btn("Turn off…", (a, b) =>
                        {
                            var v = Prompt.Show(this, "Turn off two-step sign-in", "Enter your password and a current code from your authenticator app.", new Prompt.Item("Password", "", true), new Prompt.Item("Code", ""));
                            if (v == null) return;
                            Run(() => Api.TwoStepDisableAsync(v[0], v[1].Trim()), "Two-step sign-in is off.", refresh);
                        }));
                    }
                    else
                    {
                        state.Text = "Two-step sign-in is off.";
                        actions.Children.Add(Btn("Turn on…", (a, b) => StartTwoStep(refresh)));
                    }
                }
                catch (Exception) { state.Text = "This server does not offer two-step sign-in."; actions.Children.Clear(); }
            };
            refresh();
            return group;
        }

        private async void StartTwoStep(Action refresh)
        {
            try
            {
                var setup = await Api.TwoStepSetupAsync();
                var v = Prompt.Show(this, "Turn on two-step sign-in",
                    "In your authenticator app add an account with this key, then type the 6-digit code it shows.",
                    new Prompt.Item("Key", setup.Secret, false, true), new Prompt.Item("Code from the app", ""));
                if (v == null) return;
                var rec = await Api.TwoStepEnableAsync(v[1].Trim());
                Prompt.Show(this, "Keep these recovery codes", "Each one signs you in once if you lose your phone. They are shown only now.", new Prompt.Item("Recovery codes", string.Join("  ", rec.Recovery ?? new List<string>()), false, true));
                refresh();
            }
            catch (Exception ex) { StatusText.Foreground = Brush("#C03535"); StatusText.Text = ex.Message; }
        }

        // ------------------------------------------------------------------ 3. Privacy & contacts

        private void PrivacyPage(StackPanel host)
        {
            var code = Field("…", 140, true);
            code.FontFamily = new FontFamily("Consolas"); code.FontSize = 14;
            Run(async () => { var c = await Api.GetFriendCodeAsync(); code.Text = c.Display ?? c.Code; });
            host.Children.Add(Group("My friend code",
                Row(null, code, Btn("Copy", (s, e) => { try { Clipboard.SetText(code.Text); StatusText.Foreground = Brush("#1F7A3A"); StatusText.Text = "Copied."; } catch (Exception) { } }),
                    Btn("Make a new code", (s, e) => Run(async () => { var c = await Api.RegenerateFriendCodeAsync(); code.Text = c.Display ?? c.Code; }, "New code made. The old one stopped working."))),
                Note("Anyone with the code can send you a request. A new code stops the old one.")));

            var requests = new StackPanel();
            host.Children.Add(Group("Requests", requests));
            var blocked = new StackPanel();
            var who = Field("", 200);
            host.Children.Add(Group("Blocked", blocked, Row(null, who, Btn("Block", (s, e) => BlockByName(who, blocked)))));
            host.Children.Add(Group("Receipts",
                Check("Send “is writing…”", _settings.SendTyping, v => _settings.SendTyping = v, DeviceTag)));
            LoadRequests(requests);
            LoadBlocked(blocked);
        }

        private async void LoadRequests(StackPanel panel)
        {
            panel.Children.Clear();
            try
            {
                var list = await Api.GetContactsAsync();
                var any = false;
                foreach (var u in list.Incoming ?? new List<HearthUser>())
                {
                    any = true; var user = u;
                    panel.Children.Add(Row(null, new TextBlock { Text = Name(user), Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        Btn("Accept", (s, e) => Run(() => Api.AcceptContactAsync(user.Id), "Accepted.", () => LoadRequests(panel))),
                        Btn("Ignore", (s, e) => Run(() => Api.RemoveContactAsync(user.Id), "Ignored.", () => LoadRequests(panel)))));
                }
                foreach (var u in list.Outgoing ?? new List<HearthUser>())
                {
                    any = true; var user = u;
                    panel.Children.Add(Row(null, new TextBlock { Text = Name(user), Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        new TextBlock { Text = "sent by you", Foreground = Brush("#777777"), VerticalAlignment = VerticalAlignment.Center },
                        Btn("Cancel", (s, e) => Run(() => Api.RemoveContactAsync(user.Id), "Request cancelled.", () => LoadRequests(panel)))));
                }
                if (!any) panel.Children.Add(Note("No requests waiting."));
            }
            catch (Exception ex) { panel.Children.Add(Note(ex.Message)); }
        }

        private static string Name(HearthUser u) { return string.IsNullOrWhiteSpace(u.DisplayName) ? u.Username : u.DisplayName + " (" + u.Username + ")"; }

        private async void LoadBlocked(StackPanel panel)
        {
            panel.Children.Clear();
            try
            {
                var list = await Api.GetBlocksAsync();
                foreach (var u in list)
                {
                    var user = u;
                    panel.Children.Add(Row(null, new TextBlock { Text = string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName, Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        Btn("Unblock", (s, e) => Run(() => Api.UnblockAsync(user.Id), "Unblocked.", () => LoadBlocked(panel)))));
                }
                if (list.Count == 0) panel.Children.Add(Note("You have not blocked anyone."));
            }
            catch (Exception ex) { panel.Children.Add(Note(ex.Message)); }
        }

        private void BlockByName(TextBox who, StackPanel blockedPanel)
        {
            var name = (who.Text ?? "").Trim();
            if (name.Length == 0) return;
            Run(async () =>
            {
                var found = await Api.LookupAsync(name);
                if (found == null || found.User == null || found.Relation == "self") throw new InvalidOperationException("No one with that username was found.");
                await Api.BlockAsync(found.User.Id);
            }, "Blocked.", () => { who.Text = ""; LoadBlocked(blockedPanel); });
        }

        // ------------------------------------------------------------------ 4. Messages

        private void MessagesPage(StackPanel host)
        {
            host.Children.Add(Group("Typing and nudges",
                Check("Send “is writing…” to the people I am talking to", _settings.SendTyping, v => _settings.SendTyping = v, DeviceTag),
                Check("Shake the window when someone sends a nudge", _settings.ShakeOnNudge, v => _settings.ShakeOnNudge = v, DeviceTag)));
            host.Children.Add(Group("Writing",
                Note("Enter sends your message. Messages can be up to 16,000 characters. In a chat, right-click a message to reply, react, pin, forward, edit, delete or copy it.")));
            host.Children.Add(EncryptionGroup());
        }

        private UIElement EncryptionGroup()
        {
            var e2ee = _account.Session.E2ee;
            var state = new TextBlock { VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.Wrap, MaxWidth = 420 };
            var actions = new StackPanel { Orientation = Orientation.Horizontal };
            Action refresh = null;
            refresh = () =>
            {
                actions.Children.Clear();
                if (e2ee == null) { state.Text = "End-to-end encryption is not available."; return; }
                switch (e2ee.Status)
                {
                    case E2eeStatus.Ready:
                        state.Text = "This PC can read encrypted chats. Key " + e2ee.LatestKeyId + ".";
                        break;
                    case E2eeStatus.Waiting:
                        state.Text = "Waiting for one of your other devices to let this PC in. Open Hearth on a device that can already read your encrypted chats.";
                        actions.Children.Add(Btn("Check again", (s, ev) => Run(() => e2ee.InitAsync(false), null, refresh)));
                        break;
                    default:
                        state.Text = "Encryption is not set up on this account yet.";
                        actions.Children.Add(Btn("Set up on this PC…", (s, ev) => Run(() => e2ee.InitAsync(true), "Encryption is ready on this PC.", refresh)));
                        break;
                }
            };
            if (e2ee != null) Run(() => e2ee.InitAsync(false), null, refresh);
            refresh();
            return Group("Encrypted chats", Row(null, state), actions, Note("A chat made as end-to-end encrypted cannot be changed later. The server only ever stores text it cannot read."));
        }

        // ------------------------------------------------------------------ 5. Notifications & sounds

        private void NotificationsPage(StackPanel host)
        {
            host.Children.Add(Group("On this PC",
                Check("Play sounds", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v, DeviceTag),
                Check("Show a notification when a message arrives", _settings.Toasts, v => _settings.Toasts = v, DeviceTag),
                Check("Keep running in the notification area when I close the window", _settings.CloseToTray, v => _settings.CloseToTray = v, DeviceTag),
                Note("While you are Busy, sounds and notifications stay quiet.")));
            var chats = new StackPanel();
            host.Children.Add(Group("Chats", chats, Note("Muting and the notify level are kept on the server, so they follow you to every device.")));
            LoadChatNotifications(chats);
            host.Children.Add(Group("Problems",
                Check("Send a report to the server when the app crashes", _settings.CrashReports, v => _settings.CrashReports = v, DeviceTag),
                Note("The report holds the error and the app version, never your messages.")));
        }

        private async void LoadChatNotifications(StackPanel panel)
        {
            panel.Children.Clear();
            List<Room> rooms;
            try { rooms = (await Api.GetRoomsAsync()).Where(r => !r.Archived).ToList(); }
            catch (Exception) { rooms = _account.Session.VisibleRooms.ToList(); }
            if (rooms.Count == 0) panel.Children.Add(Note("You are not in any chats yet."));
            var now = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            foreach (var r in rooms)
            {
                var room = r;
                var mute = new CheckBox { IsChecked = room.IsMuted(now), Content = "Mute", VerticalAlignment = VerticalAlignment.Center };
                var level = new ComboBox { Width = 150, Height = 22, VerticalAlignment = VerticalAlignment.Center };
                level.Items.Add("All messages"); level.Items.Add("Only when named"); level.Items.Add("Nothing");
                level.SelectedIndex = room.EffectiveNotifyLevel == "mentions" ? 1 : room.EffectiveNotifyLevel == "none" ? 2 : 0;
                var other = room.Members == null ? null : room.Members.FirstOrDefault(m => m.Id != _account.Me.Id);
                var title = !string.IsNullOrWhiteSpace(room.Name) ? room.Name : other == null ? "Chat" : (string.IsNullOrWhiteSpace(other.DisplayName) ? other.Username : other.DisplayName);
                mute.Click += (s, e) => Run(() => Api.SetRoomMutedAsync(room.Id, mute.IsChecked == true ? (long?)0 : null), mute.IsChecked == true ? "Muted." : "Unmuted.");
                level.SelectionChanged += (s, e) =>
                {
                    var v = level.SelectedIndex == 1 ? "mentions" : level.SelectedIndex == 2 ? "none" : "all";
                    if (v != room.EffectiveNotifyLevel) Run(() => Api.SetRoomNotifyLevelAsync(room.Id, v), "Saved.");
                };
                var row = Row(null, new TextBlock { Text = title, Width = 170, TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center }, mute, level);
                row.Margin = new Thickness(0, 0, 0, 4);
                panel.Children.Add(row);
            }
        }

        // ------------------------------------------------------------------ 7. Calls

        private void CallsPage(StackPanel host)
        {
            var info = new TextBlock { Text = "Checking the server…", TextWrapping = TextWrapping.Wrap };
            host.Children.Add(Group("Calls", info,
                Note("Voice and video run in Microsoft Edge WebView2 (Windows 10 and later). On Windows 7 the client keeps the ring and the signalling and opens the call in your browser.")));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                info.Text = s.Feature("calls") ? "This server offers voice and video calls. Start one from the Call button in a chat." : "This server does not offer calls, so the Call button is hidden.";
            });
            host.Children.Add(Group("This PC",
                Check("Play sounds, including the ringing for incoming calls", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v, DeviceTag),
                Note("Choose your camera, microphone and speakers in the call window under Devices.")));
        }

        // ------------------------------------------------------------------ 8. Appearance & skins

        private void AppearancePage(StackPanel host)
        {
            var picks = new WrapPanel();
            Action paint = null;
            var chosen = _settings.Skin;
            Action<string> choose = name => { chosen = name; if (paint != null) paint(); };
            Action build = () =>
            {
                picks.Children.Clear();
                foreach (var pack in SkinPack.All())
                {
                    var p = pack;
                    var swatch = new Border
                    {
                        Width = 128, Height = 58, CornerRadius = new CornerRadius(4), Margin = new Thickness(0, 0, 12, 0), Cursor = Cursors.Hand,
                        BorderThickness = new Thickness(2), BorderBrush = string.Equals(chosen, p.Name, StringComparison.OrdinalIgnoreCase) ? Brush("#3C7FB1") : Brushes.Transparent,
                        Background = new LinearGradientBrush(new GradientStopCollection { new GradientStop(p.Sky(0), 0), new GradientStop(p.Sky(1), 0.5), new GradientStop(SkinPack.C(p.Window, "#FFFFFF"), 1) }, 90),
                    };
                    swatch.MouseLeftButtonUp += (s, e) => choose(p.Name);
                    var cell = new StackPanel { Margin = new Thickness(0, 0, 0, 6) };
                    cell.Children.Add(swatch);
                    cell.Children.Add(new TextBlock { Text = p.Name + (string.Equals(chosen, p.Name, StringComparison.OrdinalIgnoreCase) ? " (selected)" : ""), Margin = new Thickness(2, 3, 0, 0) });
                    picks.Children.Add(cell);
                }
            };
            paint = build; build();
            _apply.Add(() => _settings.Skin = chosen);

            var import = Btn("Import skin…", (s, e) =>
            {
                var dialog = new Microsoft.Win32.OpenFileDialog { Filter = "Skin (*.json)|*.json" };
                if (dialog.ShowDialog(this) != true) return;
                try
                {
                    var text = System.IO.File.ReadAllText(dialog.FileName);
                    var pack = Newtonsoft.Json.JsonConvert.DeserializeObject<SkinPack>(text);
                    if (pack == null || string.IsNullOrWhiteSpace(pack.Name)) throw new InvalidOperationException("The file has no skin name.");
                    _settings.AddSkinPack(text); chosen = pack.Name; build();
                }
                catch (Exception ex) { MessageDialog.Confirm(this, "That skin could not be read", ex.Message, "OK", "Close"); }
            });
            var export = Btn("Export skin…", (s, e) =>
            {
                var pack = SkinPack.All().Reverse().FirstOrDefault(p => string.Equals(p.Name, chosen, StringComparison.OrdinalIgnoreCase)) ?? SkinPack.Hearth;
                var dialog = new Microsoft.Win32.SaveFileDialog { Filter = "Skin (*.json)|*.json", FileName = pack.Name + ".json" };
                if (dialog.ShowDialog(this) == true) System.IO.File.WriteAllText(dialog.FileName, Newtonsoft.Json.JsonConvert.SerializeObject(pack, Newtonsoft.Json.Formatting.Indented));
            });
            host.Children.Add(Group("Skin", picks, Row(null, import, export)));

            var density = new ComboBox { Width = 150, Height = 22 };
            density.Items.Add("Comfortable (24 px)"); density.Items.Add("Compact (20 px)");
            density.SelectedIndex = _settings.CompactList ? 1 : 0;
            _apply.Add(() => _settings.CompactList = density.SelectedIndex == 1);

            var accent = Field(_settings.Accent ?? "", 90);
            var accentSwatch = new Border { Width = 20, Height = 20, BorderBrush = Brush("#8FB6CC"), BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center };
            Action showAccent = () =>
            {
                try { accentSwatch.Background = string.IsNullOrWhiteSpace(accent.Text) ? Brush("#349CCD") : Brush(accent.Text.Trim()); } catch (Exception) { }
            };
            accent.TextChanged += (s, e) => showAccent(); showAccent();
            _apply.Add(() =>
            {
                var t = accent.Text.Trim();
                try { if (t.Length > 0) Brush(t); _settings.Accent = t.Length == 0 ? null : t; } catch (Exception) { }
            });

            var wallpaper = new ComboBox { Width = 150, Height = 22 };
            wallpaper.Items.Add("Sky wash"); wallpaper.Items.Add("Plain"); wallpaper.Items.Add("Picture");
            var picture = _settings.Wallpaper != "sky" && _settings.Wallpaper != "none" ? _settings.Wallpaper : null;
            wallpaper.SelectedIndex = _settings.Wallpaper == "sky" ? 0 : _settings.Wallpaper == "none" ? 1 : 2;
            var chooseWall = Btn("Choose picture…", (s, e) =>
            {
                var dialog = new Microsoft.Win32.OpenFileDialog { Filter = "Pictures|*.png;*.jpg;*.jpeg;*.bmp" };
                if (dialog.ShowDialog(this) == true) { picture = dialog.FileName; wallpaper.SelectedIndex = 2; }
            });
            _apply.Add(() => _settings.Wallpaper = wallpaper.SelectedIndex == 0 ? "sky" : wallpaper.SelectedIndex == 1 ? "none" : (picture ?? "sky"));

            var size = new ComboBox { Width = 150, Height = 22 };
            foreach (var pct in new[] { 80, 90, 100, 110, 125, 150 }) size.Items.Add(pct + "%");
            size.SelectedItem = _settings.TextScale + "%";
            if (size.SelectedIndex < 0) size.SelectedItem = "100%";
            _apply.Add(() => { int v; if (size.SelectedItem != null && int.TryParse(size.SelectedItem.ToString().TrimEnd('%'), out v)) _settings.TextScale = v; });

            var reset = Btn("Follow the skin again", (s, e) => { accent.Text = ""; wallpaper.SelectedIndex = 0; });
            reset.HorizontalAlignment = HorizontalAlignment.Left;

            host.Children.Add(Group("Details (start from the skin; yours wins)",
                Check("Chat bubbles", _settings.Bubbles, v => _settings.Bubbles = v, "skin"),
                Check("\u201cname says:\u201d lines", _settings.SaysLines, v => _settings.SaysLines = v, "skin"),
                Check("Framed picture tiles with presence ring", _settings.FramedTiles, v => _settings.FramedTiles = v, "skin"),
                Check("Show the connection line at the bottom of the list", !_settings.HideConnection, v => _settings.HideConnection = !v, DeviceTag),
                Row("List density", density),
                Row("Accent colour", accentSwatch, accent),
                Row("Wallpaper", wallpaper, chooseWall),
                Row("Text size", size),
                reset));
        }

        // ------------------------------------------------------------------ 9. Server

        private void ServerPage(StackPanel host)
        {
            var facts = new StackPanel();
            host.Children.Add(Group("This server", Row("Address", new TextBlock { Text = _account.ServerUrl, VerticalAlignment = VerticalAlignment.Center }), facts));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                facts.Children.Add(Row("Software", new TextBlock { Text = (s.Name ?? s.Software ?? "Hearth") + " " + (s.Version ?? ""), VerticalAlignment = VerticalAlignment.Center }));
                facts.Children.Add(Row("Registration", new TextBlock { Text = s.Registration ?? "unknown", VerticalAlignment = VerticalAlignment.Center }));
                if (s.Features != null && s.Features.Count > 0)
                    facts.Children.Add(Row("Features", new TextBlock { Text = string.Join(", ", s.Features.Where(f => f.Value).Select(f => f.Key)), TextWrapping = TextWrapping.Wrap, MaxWidth = 400 }));
                if (s.Limits != null)
                    facts.Children.Add(Row("Limits", new TextBlock { Text = string.Join(", ", s.Limits.Properties().Select(p => p.Name + " " + p.Value)), TextWrapping = TextWrapping.Wrap, MaxWidth = 400, Foreground = Brush("#777777") }));
            });
            var link = Field("", 260, true);
            host.Children.Add(Group("Invite someone",
                Row(null, Btn("Make an invite code", (s, e) => Run(async () => { link.Text = await Api.CreateInviteAsync(); }, "Invite made. Give the code to the person you want to invite.")), link,
                    Btn("Copy", (s, e) => { try { if (link.Text.Length > 0) Clipboard.SetText(link.Text); } catch (Exception) { } })),
                Note("Whoever enters the code on the sign-in screen can create an account, even when the server is otherwise closed.")));
        }
    }
}
