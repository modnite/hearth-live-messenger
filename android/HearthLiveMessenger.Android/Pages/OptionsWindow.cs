using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Mobile;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options on the phone, the approved boards: nine pages (Personal, Account and security, Privacy and contacts, Messages,
    /// Notifications and sounds, Files and backup, Calls, Appearance and skins, Server) behind a search box.
    /// Portrait shows the page list, then the page; wide screens (landscape) show the list as a rail beside the page.
    /// Local settings apply on OK or Apply; things the server owns act at once.
    /// </summary>
    public class OptionsWindow : Window
    {
        private sealed class Page { public string Title, Keywords; public Action<StackPanel> Build; public Border NavBox; public TextBlock NavText; }

        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;
        private readonly List<Page> _pages = new List<Page>();
        private readonly List<Action> _apply = new List<Action>();
        private readonly List<Action> _closers = new List<Action>();
        private readonly StackPanel _nav = new StackPanel { Spacing = 2 };
        private readonly StackPanel _host = new StackPanel { Margin = new Thickness(12, 8, 12, 16) };
        private readonly ScrollViewer _pageScroll;
        private readonly ScrollViewer _navScroll;
        private readonly NativeTextBox _search = PhoneSheets.Field("", NativeFieldKind.Search);
        private readonly TextBlock _status = new TextBlock { TextWrapping = TextWrapping.Wrap, Foreground = B("#C03535"), VerticalAlignment = VerticalAlignment.Center };
        private readonly TextBlock _pageTitle = new TextBlock { FontSize = 19, Foreground = B("#355A88"), VerticalAlignment = VerticalAlignment.Center };
        private readonly Button _back;
        private readonly Grid _body = new Grid();
        private Page _current;
        private bool _showingPage;
        private NativeTextBox _profileName, _profileMessage;

        public OptionsWindow() : this(null, null) { }

        public OptionsWindow(HearthAccount account, LocalSettings settings, string startPage = null)
        {
            _account = account;
            _settings = settings ?? LocalSettings.Load();
            Title = "Options";
            Background = B("#EAF4FA");

            AddPage("Personal", "name picture avatar status message profile", PersonalPage);
            AddPage("Account & security", "password username two-step code authenticator recovery remember device sign-in away offline", AccountPage);
            AddPage("Privacy & contacts", "friend code requests blocked block receipts typing", PrivacyPage);
            AddPage("Messages", "typing nudge shake enter send encrypted e2ee key", MessagesPage);
            AddPage("Notifications & sounds", "sound toast notification mute notify mentions crash report", NotificationsPage);
            AddPage("Files & backup", "backup restore folder webdav s3 ftp sftp server quota key download files photos encryption", FilesPage);
            AddPage("Calls", "call camera microphone livekit video", CallsPage);
            AddPage("Appearance & skins", "skin theme density text size colour accent wallpaper", AppearancePage);
            AddPage("Server", "server version invite link registration limits features", ServerPage);

            foreach (var page in _pages)
            {
                var text = new TextBlock { Text = page.Title, Foreground = B("#355A88"), FontSize = 15, VerticalAlignment = VerticalAlignment.Center };
                var box = new Border { CornerRadius = new CornerRadius(4), MinHeight = 48, Padding = new Thickness(14, 0), Child = text, Tag = page, Background = Brushes.Transparent, BorderThickness = new Thickness(1), BorderBrush = Brushes.Transparent };
                var p = page;
                box.PointerReleased += (s, e) => { ShowPage(p); _showingPage = true; Relayout(); };
                page.NavBox = box; page.NavText = text;
                _nav.Children.Add(box);
            }

            _search.Watermark = "Search settings";
            _search.TextChanged += (s, e) => OnSearch();
            _navScroll = new ScrollViewer { Content = _nav, Padding = new Thickness(0, 0, 6, 0) };
            _pageScroll = new ScrollViewer { Content = _host };

            _back = PhoneSheets.Btn("‹", () => { _showingPage = false; Relayout(); }, false, 44);
            var ok = PhoneSheets.Btn("OK", async () => { if (await ApplyAllAsync()) Close(); }, true);
            var cancel = PhoneSheets.Btn("Cancel", () => Close());
            var apply = PhoneSheets.Btn("Apply", async () => { await ApplyAllAsync(); });
            var dock = new DockPanel { LastChildFill = true };
            var footer = new Border { Background = Brushes.White, BorderBrush = B("#DFDFDF"), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(10, 6), Child = dock };
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            buttons.Children.Add(ok); buttons.Children.Add(cancel); buttons.Children.Add(apply);
            DockPanel.SetDock(buttons, Dock.Right);
            dock.Children.Add(buttons);
            dock.Children.Add(_status);

            var head = new DockPanel { Margin = new Thickness(10, 8, 10, 6) };
            DockPanel.SetDock(_back, Dock.Left);
            _back.Margin = new Thickness(0, 0, 8, 0);
            head.Children.Add(_back);
            head.Children.Add(_pageTitle);

            var root = new Grid { RowDefinitions = new RowDefinitions("Auto,Auto,*,Auto") };
            root.Children.Add(head);
            Grid.SetRow(_search, 1); _search.Margin = new Thickness(10, 0, 10, 6);
            root.Children.Add(_search);
            Grid.SetRow(_body, 2);
            root.Children.Add(_body);
            Grid.SetRow(footer, 3);
            root.Children.Add(footer);
            Content = root;

            _current = _pages.FirstOrDefault(p => startPage != null && p.Title.StartsWith(startPage, StringComparison.OrdinalIgnoreCase)) ?? _pages[0];
            _showingPage = startPage != null;
            ShowPage(_current);
            SizeChanged += (s, e) => Relayout();
            Relayout();
            Closed += (s, e) => { foreach (var a in _closers) a(); };
        }

        public event Action<HearthUser> Saved;
        public event Action SettingsChanged;

        private static SolidColorBrush B(string hex) { return new SolidColorBrush(Color.Parse(hex)); }

        // ------------------------------------------------------------------ frame

        private void AddPage(string title, string keywords, Action<StackPanel> build)
        {
            _pages.Add(new Page { Title = title, Keywords = (title + " " + keywords).ToLowerInvariant(), Build = build });
        }

        /// <summary>Wide (landscape): rail and page side by side. Narrow: the page list, or one page with a back button.</summary>
        private void Relayout()
        {
            var wide = Bounds.Width >= 560;
            _body.Children.Clear();
            _body.ColumnDefinitions.Clear();
            _back.IsVisible = !wide && _showingPage;
            _pageTitle.IsVisible = wide || _showingPage;
            _search.IsVisible = wide || !_showingPage;
            if (wide)
            {
                _body.ColumnDefinitions.Add(new ColumnDefinition(240, GridUnitType.Pixel));
                _body.ColumnDefinitions.Add(new ColumnDefinition(1, GridUnitType.Star));
                _body.Children.Add(_navScroll);
                Grid.SetColumn(_pageScroll, 1);
                _body.Children.Add(_pageScroll);
            }
            else _body.Children.Add(_showingPage ? (Control)_pageScroll : _navScroll);
        }

        private void ShowPage(Page page)
        {
            _current = page;
            foreach (var p in _pages)
            {
                var on = p == page;
                p.NavBox.Background = on ? B("#D6F0FD") : Brushes.Transparent;
                p.NavBox.BorderBrush = on ? B("#9ADFFE") : Brushes.Transparent;
                p.NavText.FontWeight = on ? FontWeight.SemiBold : FontWeight.Normal;
            }
            _pageTitle.Text = page.Title;
            _host.Children.Clear();
            _apply.Clear();
            _profileName = null; _profileMessage = null;
            try { page.Build(_host); }
            catch (Exception ex) { _host.Children.Add(new TextBlock { Text = ex.Message, Foreground = B("#C03535"), TextWrapping = TextWrapping.Wrap }); }
            _pageScroll.Offset = default(Vector);
        }

        private void OnSearch()
        {
            var q = (_search.Text ?? "").Trim().ToLowerInvariant();
            Page first = null;
            foreach (var p in _pages)
            {
                var hit = q.Length == 0 || q.Split(' ').All(w => p.Keywords.Contains(w));
                p.NavBox.IsVisible = hit;
                if (hit && first == null) first = p;
            }
            if (first != null && (_current == null || !_current.NavBox.IsVisible)) ShowPage(first);
        }

        private async Task<bool> ApplyAllAsync()
        {
            _status.Text = "";
            try
            {
                foreach (var a in _apply.ToList()) a();
                Sounds.Enabled = _settings.SoundsEnabled;
                PhoneServices.ApplyDownloadFolder(_settings);
                SettingsChanged?.Invoke();
                if (_profileName != null && _account != null)
                {
                    var user = await Api.UpdateProfileAsync(displayName: (_profileName.Text ?? "").Trim(), statusMessage: (_profileMessage.Text ?? "").Trim());
                    Saved?.Invoke(user);
                }
                return true;
            }
            catch (HearthException ex) { _status.Text = ex.Message; }
            catch (Exception ex) { _status.Text = "Could not save: " + ex.Message; }
            return false;
        }

        private async void Run(Func<Task> work, string done = null, Action after = null)
        {
            _status.Foreground = B("#C03535");
            _status.Text = "";
            try
            {
                await work();
                if (done != null) { _status.Foreground = B("#1F7A3A"); _status.Text = done; }
                after?.Invoke();
            }
            catch (OperationCanceledException) { }
            catch (Exception ex) { _status.Text = ex.Message; }
        }

        private HearthApiClient Api { get { return _account.Session.Api; } }

        // ------------------------------------------------------------------ small controls

        private static Border Group(string title, params Control[] rows)
        {
            var stack = new StackPanel { Spacing = 8 };
            if (title != null) stack.Children.Add(new TextBlock { Text = title, FontWeight = FontWeight.SemiBold, FontSize = 14, Foreground = B("#355A88") });
            foreach (var r in rows) stack.Children.Add(r);
            return new Border { Background = Brushes.White, BorderBrush = B("#D8E8F0"), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(6), Padding = new Thickness(12, 10), Margin = new Thickness(0, 0, 0, 10), Child = stack };
        }

        private static Control Row(string label, params Control[] items)
        {
            var row = new WrapPanel { Orientation = Orientation.Horizontal };
            if (label != null) row.Children.Add(new TextBlock { Text = label, Width = 130, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 2, 8, 2) });
            foreach (var i in items) { i.Margin = new Thickness(0, 2, 8, 2); row.Children.Add(i); }
            return row;
        }

        private static TextBlock Text(string s, string colour = null)
        {
            var t = new TextBlock { Text = s, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
            if (colour != null) t.Foreground = B(colour);
            return t;
        }

        private static Button Btn(string text, Action click) { return PhoneSheets.Btn(text, click); }

        private CheckBox Check(string text, bool value, Action<bool> apply)
        {
            var box = new CheckBox { IsChecked = value, MinHeight = 40, Content = new TextBlock { Text = text, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center } };
            _apply.Add(() => apply(box.IsChecked == true));
            return box;
        }

        private static ComboBox Combo(IEnumerable<string> items, int selected)
        {
            var c = new ComboBox { MinWidth = 170, Height = 36 };
            foreach (var i in items) c.Items.Add(i);
            c.SelectedIndex = selected;
            return c;
        }

        private static string Name(HearthUser u) { return string.IsNullOrWhiteSpace(u.DisplayName) ? u.Username : u.DisplayName + " (" + u.Username + ")"; }

        private async Task<string> PickFilePathAsync(string title, params string[] patterns)
        {
            var provider = StorageProvider;
            if (provider == null) return null;
            var files = await provider.OpenFilePickerAsync(new FilePickerOpenOptions { Title = title, AllowMultiple = false, FileTypeFilter = new[] { new FilePickerFileType(title) { Patterns = patterns } } });
            var f = files.FirstOrDefault();
            return f == null ? null : f.TryGetLocalPath() ?? f.Path.ToString();
        }

        // ------------------------------------------------------------------ 1. Personal

        private void PersonalPage(StackPanel host)
        {
            var me = _account == null ? null : _account.Me;
            _profileName = PhoneSheets.Field(me == null ? "" : me.DisplayName, NativeFieldKind.Name);
            _profileMessage = PhoneSheets.Field(me == null ? "" : me.StatusMessage);
            host.Children.Add(Group("Profile", Text("Display name"), _profileName, Text("Personal message"), _profileMessage));
            host.Children.Add(Group("Picture", Row(null,
                Btn("Choose picture", ChoosePicture),
                Btn("Remove picture", () => Run(async () => { var u = await Api.DeleteAvatarAsync(); Saved?.Invoke(u); }, "Picture removed.")))));
            host.Children.Add(Group("Signed in",
                Row("Username", Text(me == null ? "" : me.Username)),
                Row("Server", Text(_account == null ? "" : _account.ServerUrl))));
        }

        private void ChoosePicture()
        {
            Run(async () =>
            {
                var provider = StorageProvider;
                if (provider == null) return;
                var files = await provider.OpenFilePickerAsync(new FilePickerOpenOptions { Title = "Choose a picture", AllowMultiple = false, FileTypeFilter = new[] { FilePickerFileTypes.ImageAll } });
                var file = files.FirstOrDefault();
                if (file == null) return;
                using (var s = await file.OpenReadAsync())
                {
                    var ext = System.IO.Path.GetExtension(file.Name ?? "").ToLowerInvariant();
                    var mime = ext == ".png" ? "image/png" : ext == ".gif" ? "image/gif" : ext == ".webp" ? "image/webp" : "image/jpeg";
                    var user = await Api.UploadAvatarAsync(s, file.Name ?? "picture", mime);
                    Saved?.Invoke(user);
                }
            }, "Picture changed.");
        }

        // ------------------------------------------------------------------ 2. Account & security

        private void AccountPage(StackPanel host)
        {
            var me = _account.Me;
            host.Children.Add(Group("Sign-in", Row("Username", Text(me == null ? "" : me.Username), Btn("Change", async () =>
            {
                var v = await PhoneSheets.AskAsync(this, "Change username", "Change", new PhoneSheets.Item("New username", me == null ? "" : me.Username), new PhoneSheets.Item("Password", "", true));
                if (v == null) return;
                Run(async () => { var u = await Api.ChangeUsernameAsync(v[1], v[0].Trim()); Saved?.Invoke(u); }, "Username changed.");
            })), Row("Password", Btn("Change password", async () =>
            {
                var v = await PhoneSheets.AskAsync(this, "Change password", "Change", new PhoneSheets.Item("Current password", "", true), new PhoneSheets.Item("New password", "", true), new PhoneSheets.Item("New password again", "", true));
                if (v == null) return;
                if (v[1] != v[2]) { _status.Foreground = B("#C03535"); _status.Text = "The two new passwords are different."; return; }
                Run(() => Api.ChangePasswordAsync(v[0], v[1]), "Password changed.");
            }))));
            host.Children.Add(TwoStepGroup());

            var saved = _account.Settings;
            host.Children.Add(Group("This phone",
                Check("Remember me", saved.RememberUsername, v => { saved.RememberUsername = v; Persist(); }),
                Check("Remember my password", saved.RememberPassword, v => { saved.RememberPassword = v; Persist(); }),
                Check("Sign me in automatically", saved.SignInAutomatically, v => { saved.SignInAutomatically = v; Persist(); }),
                Btn("Forget this device", () => Run(() => _account.ForgetRememberedDeviceAsync(), "This device was forgotten, here and on the server."))));

            var minutes = PhoneSheets.Field(_settings.AwayAfterMinutes.ToString());
            minutes.Width = 70;
            host.Children.Add(Group("Presence",
                Check("Show me as Away when idle", _settings.AwayWhenIdle, v => _settings.AwayWhenIdle = v),
                Row("Away after (minutes)", minutes),
                Check("Appear offline when I sign in", _settings.AppearOffline, v => _settings.AppearOffline = v)));
            _apply.Add(() => { int m; if (int.TryParse(minutes.Text, out m)) _settings.AwayAfterMinutes = m; });
        }

        private void Persist() { try { SignInStore.Save(DataPaths.SignInFile, _account.Settings); } catch (Exception) { } }

        private Control TwoStepGroup()
        {
            var state = Text("Checking...");
            var actions = new WrapPanel();
            var group = Group("Two-step sign-in", state, actions);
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
                        actions.Children.Add(Btn("Turn off", async () =>
                        {
                            var v = await PhoneSheets.AskAsync(this, "Turn off two-step sign-in", "Turn off", new PhoneSheets.Item("Password", "", true), new PhoneSheets.Item("Code", ""));
                            if (v == null) return;
                            Run(() => Api.TwoStepDisableAsync(v[0], v[1].Trim()), "Two-step sign-in is off.", refresh);
                        }));
                    }
                    else
                    {
                        state.Text = "Two-step sign-in is off.";
                        actions.Children.Add(Btn("Turn on", () => StartTwoStep(refresh)));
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
                var v = await PhoneSheets.AskAsync(this, "Turn on two-step sign-in", "Turn on", new PhoneSheets.Item("Key", setup.Secret, false, true), new PhoneSheets.Item("Code from the app", ""));
                if (v == null) return;
                var rec = await Api.TwoStepEnableAsync(v[1].Trim());
                await PhoneSheets.AskAsync(this, "Keep these recovery codes", "Done", new PhoneSheets.Item("Recovery codes", string.Join("  ", rec.Recovery ?? new List<string>()), false, true));
                refresh();
            }
            catch (Exception ex) { _status.Foreground = B("#C03535"); _status.Text = ex.Message; }
        }

        // ------------------------------------------------------------------ 3. Privacy & contacts

        private void PrivacyPage(StackPanel host)
        {
            var code = PhoneSheets.Field("...", NativeFieldKind.Text, true);
            Run(async () => { var c = await Api.GetFriendCodeAsync(); code.Text = c.Display ?? c.Code; });
            host.Children.Add(Group("My friend code", code, Row(null,
                Btn("Copy", async () => { try { var cb = Clipboard; if (cb != null) await cb.SetTextAsync(code.Text); _status.Foreground = B("#1F7A3A"); _status.Text = "Copied."; } catch (Exception) { } }),
                Btn("Make a new code", () => Run(async () => { var c = await Api.RegenerateFriendCodeAsync(); code.Text = c.Display ?? c.Code; }, "New code made. The old one stopped working.")))));

            var requests = new StackPanel { Spacing = 4 };
            host.Children.Add(Group("Requests", requests));
            var blocked = new StackPanel { Spacing = 4 };
            var who = PhoneSheets.Field("");
            host.Children.Add(Group("Blocked", blocked, who, Btn("Block", () => BlockByName(who, blocked))));
            host.Children.Add(Group("Receipts", Check("Send “is writing...”", _settings.SendTyping, v => _settings.SendTyping = v)));
            LoadRequests(requests);
            LoadBlocked(blocked);
        }

        private async void LoadRequests(StackPanel panel)
        {
            panel.Children.Clear();
            try
            {
                var list = await Api.GetContactsAsync();
                foreach (var u in list.Incoming ?? new List<HearthUser>())
                {
                    var user = u;
                    panel.Children.Add(Row(null, Text(Name(user)),
                        Btn("Accept", () => Run(() => Api.AcceptContactAsync(user.Id), "Accepted.", () => LoadRequests(panel))),
                        Btn("Ignore", () => Run(() => Api.RemoveContactAsync(user.Id), "Ignored.", () => LoadRequests(panel)))));
                }
                foreach (var u in list.Outgoing ?? new List<HearthUser>())
                {
                    var user = u;
                    panel.Children.Add(Row(null, Text(Name(user)), Text("sent by you", "#777777"),
                        Btn("Cancel", () => Run(() => Api.RemoveContactAsync(user.Id), "Request cancelled.", () => LoadRequests(panel)))));
                }
            }
            catch (Exception) { }
        }

        private async void LoadBlocked(StackPanel panel)
        {
            panel.Children.Clear();
            try
            {
                foreach (var u in await Api.GetBlocksAsync())
                {
                    var user = u;
                    panel.Children.Add(Row(null, Text(string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName),
                        Btn("Unblock", () => Run(() => Api.UnblockAsync(user.Id), "Unblocked.", () => LoadBlocked(panel)))));
                }
            }
            catch (Exception) { }
        }

        private void BlockByName(NativeTextBox who, StackPanel blockedPanel)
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
                Check("Send “is writing...” to the people I am talking to", _settings.SendTyping, v => _settings.SendTyping = v),
                Check("Shake the chat and buzz when someone sends a nudge", _settings.ShakeOnNudge, v => _settings.ShakeOnNudge = v)));
            host.Children.Add(EncryptionGroup());
        }

        private Control EncryptionGroup()
        {
            var e2ee = _account.Session.E2ee;
            var state = Text("");
            var actions = new WrapPanel();
            Action refresh = null;
            refresh = () =>
            {
                actions.Children.Clear();
                if (e2ee == null) { state.Text = "End-to-end encryption is not available."; return; }
                switch (e2ee.Status)
                {
                    case E2eeStatus.Ready: state.Text = "This phone can read encrypted chats. Key " + e2ee.LatestKeyId + "."; break;
                    case E2eeStatus.Waiting:
                        state.Text = "Waiting for one of your other devices to let this phone in.";
                        actions.Children.Add(Btn("Check again", () => Run(() => e2ee.InitAsync(false), null, refresh)));
                        break;
                    default:
                        state.Text = "Encryption is not set up on this account yet.";
                        actions.Children.Add(Btn("Set up on this phone", () => Run(() => e2ee.InitAsync(true), "Encryption is ready on this phone.", refresh)));
                        break;
                }
            };
            if (e2ee != null) Run(() => e2ee.InitAsync(false), null, refresh);
            refresh();
            return Group("Encrypted chats", state, actions);
        }

        // ------------------------------------------------------------------ 5. Notifications & sounds

        private void NotificationsPage(StackPanel host)
        {
            host.Children.Add(Group("On this phone",
                Check("Play sounds", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v),
                Check("Show a notification when a message arrives", _settings.Toasts, v => _settings.Toasts = v),
                Check("Stay signed in when I leave the app", _settings.CloseToTray, v => _settings.CloseToTray = v)));
            var chats = new StackPanel { Spacing = 6 };
            host.Children.Add(Group("Chats", chats));
            LoadChatNotifications(chats);
            host.Children.Add(Group("Problems", Check("Send a report to the server when the app crashes", _settings.CrashReports, v => _settings.CrashReports = v)));
        }

        private async void LoadChatNotifications(StackPanel panel)
        {
            panel.Children.Clear();
            List<Room> rooms;
            try { rooms = (await Api.GetRoomsAsync()).Where(r => !r.Archived).ToList(); }
            catch (Exception) { rooms = _account.Session.VisibleRooms.ToList(); }
            var now = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            foreach (var r in rooms)
            {
                var room = r;
                var mute = new CheckBox { IsChecked = room.IsMuted(now), Content = "Mute", MinHeight = 40 };
                var level = Combo(new[] { "All messages", "Only when named", "Nothing" }, room.EffectiveNotifyLevel == "mentions" ? 1 : room.EffectiveNotifyLevel == "none" ? 2 : 0);
                var other = room.Members == null ? null : room.Members.FirstOrDefault(m => m.Id != _account.Me.Id);
                var title = !string.IsNullOrWhiteSpace(room.Name) ? room.Name : other == null ? "Chat" : (string.IsNullOrWhiteSpace(other.DisplayName) ? other.Username : other.DisplayName);
                mute.IsCheckedChanged += (s, e) => Run(() => Api.SetRoomMutedAsync(room.Id, mute.IsChecked == true ? (long?)0 : null), mute.IsChecked == true ? "Muted." : "Unmuted.");
                level.SelectionChanged += (s, e) =>
                {
                    var v = level.SelectedIndex == 1 ? "mentions" : level.SelectedIndex == 2 ? "none" : "all";
                    if (v != room.EffectiveNotifyLevel) Run(() => Api.SetRoomNotifyLevelAsync(room.Id, v), "Saved.");
                };
                var box = new StackPanel { Spacing = 2 };
                box.Children.Add(new TextBlock { Text = title, FontWeight = FontWeight.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis });
                box.Children.Add(Row(null, mute, level));
                panel.Children.Add(box);
            }
        }

        // ------------------------------------------------------------------ 6. Files & backup

        private void FilesPage(StackPanel host)
        {
            var folder = PhoneSheets.Field(_settings.DownloadFolder ?? "");
            _apply.Add(() => _settings.DownloadFolder = string.IsNullOrWhiteSpace(folder.Text) ? null : folder.Text.Trim());
            var limit = Text("set by the server");
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                var mb = s.Limits == null ? null : s.Limits["uploadMb"] ?? s.Limits["maxUploadMb"] ?? s.Limits["fileMb"];
                limit.Text = mb == null ? "set by the server" : mb + " MB per message";
            });
            host.Children.Add(Group("Sending files",
                Row("Largest file", limit),
                Check("Ask before opening a downloaded file", _settings.AskBeforeOpen, v => _settings.AskBeforeOpen = v),
                Check("Send photos at full size", _settings.FullSizePhotos, v => _settings.FullSizePhotos = v),
                Row("Save downloads to", folder, Btn("Browse", async () =>
                {
                    var provider = StorageProvider;
                    if (provider == null) return;
                    var picked = await provider.OpenFolderPickerAsync(new FolderPickerOpenOptions { Title = "Save downloads to", AllowMultiple = false });
                    var f = picked.FirstOrDefault();
                    if (f != null) folder.Text = f.TryGetLocalPath() ?? "";
                }))));
            var backup = PhoneServices.Backup;
            if (backup == null) return;
            host.Children.Add(BackupGroup(backup));
            host.Children.Add(EncryptionGroup());
        }

        private Control BackupGroup(BackupService backup)
        {
            var settings = backup.Settings;
            var places = new StackPanel { Spacing = 6 };
            var quota = new StackPanel();
            var progress = new TextBlock { Foreground = B("#355A88"), TextWrapping = TextWrapping.Wrap };
            Action<BackupActivity> onActivity = a => Dispatcher.UIThread.Post(() => progress.Text = a == null ? "" : a.Text);
            backup.Activity += onActivity;
            _closers.Add(() => backup.Activity -= onActivity);

            Action fill = null;
            fill = () => FillPlaces(backup, places, quota, fill);

            var schedule = Combo(new[] { "Off", "Daily", "Weekly", "Monthly" }, (int)settings.Schedule);
            var time = PhoneSheets.Field(string.Format("{0:00}:{1:00}", settings.AtMinute / 60, settings.AtMinute % 60)); time.Width = 90;
            var keep = PhoneSheets.Field(settings.Keep.ToString()); keep.Width = 70;
            _apply.Add(() =>
            {
                settings.Schedule = (BackupSchedule)Math.Max(0, schedule.SelectedIndex);
                var parts = (time.Text ?? "").Split(':');
                int h, m;
                if (parts.Length == 2 && int.TryParse(parts[0], out h) && int.TryParse(parts[1], out m)) settings.AtMinute = h * 60 + m;
                int k; if (int.TryParse(keep.Text, out k)) settings.Keep = k;
            });

            var group = Group("Backup and encryption", quota, places,
                Row(null, Btn("Add a place", async () => { var d = await AskForPlaceAsync(); if (d != null) { settings.AddDestination(d); fill(); } }),
                    Btn("Back up now", () => Run(async () =>
                    {
                        var results = await backup.RunNowAsync(true);
                        var failed = results.Where(r => !r.Value.Ok).ToList();
                        if (failed.Count > 0) throw new InvalidOperationException(failed[0].Key.Label + ": " + failed[0].Value.Message);
                    }, "Backed up.", fill)),
                    Btn("Restore", () => RestoreFlow(backup))),
                progress,
                Row("Automatic backup", schedule, time),
                Check("Include chat history", settings.IncludeHistory, v => settings.IncludeHistory = v),
                Check("Include pictures and files up to 64 MB", settings.IncludeMedia, v => settings.IncludeMedia = v),
                Row("Keep the last", keep),
                Btn("Show backup key", () => Run(async () =>
                {
                    var key = await backup.KeyAsync();
                    await PhoneSheets.AskAsync(this, "Your backup key", "Done", new PhoneSheets.Item("Key (" + key.Id + ")", key.Text, false, true));
                })));
            fill();
            return group;
        }

        private void FillPlaces(BackupService backup, StackPanel places, StackPanel quota, Action refresh)
        {
            places.Children.Clear();
            quota.Children.Clear();
            foreach (var d in backup.Settings.Destinations)
            {
                var dest = d;
                BackupRun run;
                backup.Settings.LastRuns.TryGetValue(dest.Id, out run);
                var when = run == null ? "never backed up" : (run.Ok ? "" : "failed: ") + (run.Message ?? "") + (run.At > 0 ? " · " + DateTimeOffset.FromUnixTimeMilliseconds(run.At).LocalDateTime.ToString("d MMM HH:mm") : "");
                var text = new StackPanel { Spacing = 0 };
                text.Children.Add(new TextBlock { Text = KindName(dest.Kind) + " · " + dest.Label, FontWeight = FontWeight.SemiBold, TextTrimming = TextTrimming.CharacterEllipsis });
                text.Children.Add(new TextBlock { Text = when, Foreground = B(run != null && !run.Ok ? "#C03535" : "#777777"), TextTrimming = TextTrimming.CharacterEllipsis });
                var line = new DockPanel();
                var remove = Btn("Remove", () => { backup.Settings.RemoveDestination(dest.Id); refresh(); });
                DockPanel.SetDock(remove, Dock.Right);
                line.Children.Add(remove);
                line.Children.Add(text);
                places.Children.Add(line);
                if (dest.Kind == Destination.KindServer) ShowQuota(backup, dest, quota);
            }
        }

        private async void ShowQuota(BackupService backup, Destination dest, StackPanel quota)
        {
            try
            {
                var target = (ServerTarget)backup.TargetFor(dest);
                await target.ListAsync(System.Threading.CancellationToken.None);
                var q = target.LastQuota;
                if (q == null || q.Limit <= 0) return;
                var fraction = Math.Min(1.0, (double)q.Used / q.Limit);
                quota.Children.Add(new TextBlock { Text = "Hearth server: " + (q.Limit / 1048576) + " MB quota · " + (q.Used / 1048576) + " MB used", Foreground = B("#355A88") });
                quota.Children.Add(new ProgressBar { Minimum = 0, Maximum = 1, Value = fraction, Height = 8 });
            }
            catch (Exception) { }
        }

        private static string KindName(string kind)
        {
            switch (kind)
            {
                case Destination.KindServer: return "Hearth server";
                case Destination.KindFolder: return "Folder";
                case Destination.KindS3: return "S3";
                case Destination.KindFtp: return "FTP";
                case Destination.KindSftp: return "SFTP";
                default: return "WebDAV";
            }
        }

        private async Task<Destination> AskForPlaceAsync()
        {
            var kinds = new[] { Destination.KindServer, Destination.KindFolder, Destination.KindDav, Destination.KindS3, Destination.KindFtp, Destination.KindSftp };
            var picked = await PhoneSheets.PickAsync(this, "Add a place", "Next", new[] { "Hearth server", "Folder", "WebDAV or Nextcloud", "S3", "FTP or FTPS", "SFTP" }, false);
            if (picked == null || picked.Count == 0) return null;
            var kind = kinds[picked[0]];
            var items = new List<PhoneSheets.Item> { new PhoneSheets.Item("Name") };
            if (kind == Destination.KindFolder) items.Add(new PhoneSheets.Item("Folder"));
            else if (kind != Destination.KindServer)
            {
                items.Add(new PhoneSheets.Item("Address"));
                items.Add(new PhoneSheets.Item(kind == Destination.KindS3 ? "Access key" : "User name"));
                items.Add(new PhoneSheets.Item(kind == Destination.KindS3 ? "Secret" : "Password", "", true));
                if (kind == Destination.KindS3) { items.Add(new PhoneSheets.Item("Region", "us-east-1")); items.Add(new PhoneSheets.Item("Bucket")); items.Add(new PhoneSheets.Item("Folder in the bucket")); }
            }
            var v = await PhoneSheets.AskAsync(this, "Add a place", "Add", items.ToArray());
            if (v == null) return null;
            var d = new Destination { Kind = kind, Label = string.IsNullOrWhiteSpace(v[0]) ? KindName(kind) : v[0].Trim() };
            if (kind == Destination.KindFolder) d.Uri = v[1].Trim();
            else if (kind != Destination.KindServer)
            {
                d.Uri = v[1].Trim(); d.User = v[2]; d.Pass = v[3];
                if (kind == Destination.KindS3) d.Extra = v[4].Trim() + "|" + v[5].Trim() + "|" + v[6].Trim();
            }
            if (kind != Destination.KindServer && (d.Uri ?? "").Length == 0) { _status.Foreground = B("#C03535"); _status.Text = "Give the address or folder."; return null; }
            return d;
        }

        private void RestoreFlow(BackupService backup)
        {
            var places = backup.Settings.Destinations;
            if (places.Count == 0) { _status.Foreground = B("#C03535"); _status.Text = "Add a place first."; return; }
            Run(async () =>
            {
                var place = places[0];
                if (places.Count > 1)
                {
                    var pick = await PhoneSheets.PickAsync(this, "Restore from where?", "Next", places.Select(p => p.Label).ToList(), false);
                    if (pick == null || pick.Count == 0) return;
                    place = places[pick[0]];
                }
                var found = await backup.BackupsInAsync(place);
                if (found.Count == 0) throw new InvalidOperationException("There are no backups in " + place.Label + " yet.");
                var which = await PhoneSheets.PickAsync(this, "Restore a backup", "Restore", found.Take(12).Select(e => e.Name + " (" + DateTimeOffset.FromUnixTimeMilliseconds(e.Modified).LocalDateTime.ToString("d MMM yyyy HH:mm") + ")").ToList(), false);
                if (which == null || which.Count == 0) return;
                var name = found[which[0]].Name;
                string password = null;
                while (true)
                {
                    try
                    {
                        var message = await backup.RestoreFromAsync(place, name, null, password);
                        _status.Foreground = B("#1F7A3A"); _status.Text = message;
                        return;
                    }
                    catch (BackupException e) when (e.NeedsPassword || e.NeedsPassphrase)
                    {
                        var ask = await PhoneSheets.AskAsync(this, e.NeedsPassword ? "Account password" : "Passphrase", "OK", new PhoneSheets.Item(e.NeedsPassword ? "Account password" : "Passphrase", "", true));
                        if (ask == null) return;
                        password = ask[0];
                        if (e.NeedsPassphrase)
                        {
                            var message = await backup.RestoreFromAsync(place, name, password, null);
                            _status.Foreground = B("#1F7A3A"); _status.Text = message;
                            return;
                        }
                    }
                }
            });
        }

        // ------------------------------------------------------------------ 7. Calls

        private void CallsPage(StackPanel host)
        {
            var info = Text("Checking the server...");
            host.Children.Add(Group("Calls", info));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                info.Text = s.Feature("calls") ? "This server offers voice and video calls." : "This server does not offer calls.";
            });
            host.Children.Add(Group("This phone",
                Check("Play sounds, including the ringing for incoming calls", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v),
                Check("Start calls with the camera off", _settings.CameraOffInCalls, v => _settings.CameraOffInCalls = v)));
        }

        // ------------------------------------------------------------------ 8. Appearance & skins

        private void AppearancePage(StackPanel host)
        {
            var picks = new WrapPanel();
            var chosen = _settings.Skin;
            Action build = null;
            build = () =>
            {
                picks.Children.Clear();
                foreach (var pack in SkinPack.All())
                {
                    var p = pack;
                    var on = string.Equals(chosen, p.Name, StringComparison.OrdinalIgnoreCase);
                    var swatch = new Border
                    {
                        Width = 120, Height = 56, CornerRadius = new CornerRadius(4), BorderThickness = new Thickness(2), BorderBrush = on ? B("#3C7FB1") : Brushes.Transparent,
                        Background = new LinearGradientBrush
                        {
                            StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                            GradientStops = { new GradientStop(p.Sky(0), 0), new GradientStop(p.Sky(1), 0.5), new GradientStop(SkinPack.C(p.Window, "#FFFFFF"), 1) },
                        },
                    };
                    var cell = new StackPanel { Margin = new Thickness(0, 0, 10, 8) };
                    cell.Children.Add(swatch);
                    cell.Children.Add(new TextBlock { Text = p.Name, Margin = new Thickness(2, 3, 0, 0), FontWeight = on ? FontWeight.SemiBold : FontWeight.Normal });
                    cell.PointerReleased += (s, e) => { chosen = p.Name; build(); };
                    picks.Children.Add(cell);
                }
            };
            build();
            _apply.Add(() => _settings.Skin = chosen);

            var import = Btn("Import skin", async () =>
            {
                try
                {
                    var path = await PickFilePathAsync("Skin", "*.json");
                    if (path == null) return;
                    var text = System.IO.File.ReadAllText(path);
                    var pack = Newtonsoft.Json.JsonConvert.DeserializeObject<SkinPack>(text);
                    if (pack == null || string.IsNullOrWhiteSpace(pack.Name)) throw new InvalidOperationException("The file has no skin name.");
                    _settings.AddSkinPack(text); chosen = pack.Name; build();
                }
                catch (Exception ex) { _status.Foreground = B("#C03535"); _status.Text = "That skin could not be read: " + ex.Message; }
            });
            var export = Btn("Export skin", async () =>
            {
                try
                {
                    var pack = SkinPack.All().Reverse().FirstOrDefault(p => string.Equals(p.Name, chosen, StringComparison.OrdinalIgnoreCase)) ?? SkinPack.Hearth;
                    var provider = StorageProvider;
                    if (provider == null) return;
                    var file = await provider.SaveFilePickerAsync(new FilePickerSaveOptions { SuggestedFileName = pack.Name + ".json", DefaultExtension = "json" });
                    if (file == null) return;
                    using (var s = await file.OpenWriteAsync())
                    using (var w = new System.IO.StreamWriter(s)) w.Write(Newtonsoft.Json.JsonConvert.SerializeObject(pack, Newtonsoft.Json.Formatting.Indented));
                }
                catch (Exception ex) { _status.Foreground = B("#C03535"); _status.Text = ex.Message; }
            });
            host.Children.Add(Group("Skin", picks, Row(null, import, export)));

            var density = Combo(new[] { "Comfortable", "Compact" }, _settings.CompactList ? 1 : 0);
            _apply.Add(() => _settings.CompactList = density.SelectedIndex == 1);

            var accent = PhoneSheets.Field(_settings.Accent ?? ""); accent.Width = 120;
            var swatchBox = new Border { Width = 28, Height = 28, BorderBrush = B("#8FB6CC"), BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center };
            Action showAccent = () => { Color c; swatchBox.Background = new SolidColorBrush(Color.TryParse((accent.Text ?? "").Trim(), out c) ? c : Color.Parse("#349CCD")); };
            accent.TextChanged += (s, e) => showAccent();
            showAccent();
            _apply.Add(() => { var t = (accent.Text ?? "").Trim(); Color c; if (t.Length == 0) _settings.Accent = null; else if (Color.TryParse(t, out c)) _settings.Accent = t; });

            var wallpaper = Combo(new[] { "Sky wash", "Plain", "Picture" }, _settings.Wallpaper == "sky" ? 0 : _settings.Wallpaper == "none" ? 1 : 2);
            var picture = _settings.Wallpaper != "sky" && _settings.Wallpaper != "none" ? _settings.Wallpaper : null;
            var chooseWall = Btn("Choose picture", async () => { var path = await PickFilePathAsync("Pictures", "*.png", "*.jpg", "*.jpeg", "*.bmp"); if (path != null) { picture = path; wallpaper.SelectedIndex = 2; } });
            _apply.Add(() => _settings.Wallpaper = wallpaper.SelectedIndex == 0 ? "sky" : wallpaper.SelectedIndex == 1 ? "none" : (picture ?? "sky"));

            var size = Combo(new[] { "80%", "90%", "100%", "110%", "125%", "150%" }, 2);
            size.SelectedItem = _settings.TextScale + "%";
            if (size.SelectedIndex < 0) size.SelectedIndex = 2;
            _apply.Add(() => { int v; if (size.SelectedItem != null && int.TryParse(size.SelectedItem.ToString().TrimEnd('%'), out v)) _settings.TextScale = v; });

            var reset = Btn("Follow the skin again", () => { accent.Text = ""; wallpaper.SelectedIndex = 0; });
            host.Children.Add(Group("Details",
                Check("Chat bubbles", _settings.Bubbles, v => _settings.Bubbles = v),
                Check("“name says:” lines", _settings.SaysLines, v => _settings.SaysLines = v),
                Check("Framed picture tiles with presence ring", _settings.FramedTiles, v => _settings.FramedTiles = v),
                Check("Show the connection line at the bottom of the list", !_settings.HideConnection, v => _settings.HideConnection = !v),
                Row("List density", density),
                Row("Accent colour", swatchBox, accent),
                Row("Wallpaper", wallpaper, chooseWall),
                Row("Text size", size),
                reset));
        }

        // ------------------------------------------------------------------ 9. Server

        private void ServerPage(StackPanel host)
        {
            var facts = new StackPanel { Spacing = 4 };
            host.Children.Add(Group("This server", Row("Address", Text(_account.ServerUrl)), facts));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                facts.Children.Add(Row("Software", Text((s.Name ?? s.Software ?? "Hearth") + " " + (s.Version ?? ""))));
                facts.Children.Add(Row("Registration", Text(s.Registration ?? "unknown")));
                if (s.Features != null && s.Features.Count > 0)
                    facts.Children.Add(Row("Features", Text(string.Join(", ", s.Features.Where(f => f.Value).Select(f => f.Key)))));
                if (s.Limits != null)
                    facts.Children.Add(Row("Limits", Text(string.Join(", ", s.Limits.Properties().Select(p => p.Name + " " + p.Value)), "#777777")));
            });
            var link = PhoneSheets.Field("", NativeFieldKind.Text, true);
            host.Children.Add(Group("Invite someone", link, Row(null,
                Btn("Make an invite code", () => Run(async () => { link.Text = await Api.CreateInviteAsync(); }, "Invite made.")),
                Btn("Copy", async () => { try { var cb = Clipboard; if (cb != null && !string.IsNullOrEmpty(link.Text)) await cb.SetTextAsync(link.Text); } catch (Exception) { } }))));
        }
    }
}
