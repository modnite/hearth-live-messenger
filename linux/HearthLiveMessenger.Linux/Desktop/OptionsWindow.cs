using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options, the approved desktop design: nine pages, one per area of the Hearth server (Personal, Account and security, Privacy and contacts,
    /// Messages, Notifications and sounds, Files and backup, Calls, Appearance and skins, Server). A search box filters the pages. Settings that live on
    /// this PC are applied on OK or Apply; things the server owns (password, two-step, blocks, mutes, backups) act at once.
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
        private TextBox _searchBox;
        private StackPanel _navList;
        private StackPanel _pageHost;
        private ScrollViewer _pageScroll;
        private TextBlock _statusText;

        public OptionsWindow() : this(null, null) { }

        public OptionsWindow(HearthAccount account, LocalSettings settings, string startPage = null)
        {
            _account = account;
            _settings = settings;
            Title = "Options";
            Width = 700; Height = 660; MinWidth = 640; MinHeight = 520;
            ShowInTaskbar = false;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Background = Ui.Brush("#EEF4F8");
            try { Icon = new WindowIcon(Rendering.AppImages.Open("Assets/app.ico")); } catch (Exception) { }
            BuildFrame();
            if (account == null || settings == null) return;

            AddPage("Personal", "name picture avatar status message profile", PersonalPage);
            AddPage("Account & security", "password username two-step code authenticator recovery remember device sign-in away offline", AccountPage);
            AddPage("Privacy & contacts", "friend code requests blocked block receipts typing", PrivacyPage);
            AddPage("Messages", "typing nudge shake enter send encrypted e2ee key", MessagesPage);
            AddPage("Notifications & sounds", "sound toast notification mute notify mentions tray crash report", NotificationsPage);
            AddPage("Files & backup", "backup restore folder webdav s3 ftp sftp server quota key download files photos encryption", FilesPage);
            AddPage("Calls", "call camera microphone livekit video", CallsPage);
            AddPage("Appearance & skins", "skin theme density text size colour", AppearancePage);
            AddPage("Server", "server version invite link registration limits features motd", ServerPage);

            foreach (var page in _pages)
            {
                var label = new TextBlock { Text = page.Title, Foreground = Ui.Brush("#355A88"), Padding = new Thickness(11, 7) };
                var box = new Border { CornerRadius = new CornerRadius(3), Child = label, Cursor = new Cursor(StandardCursorType.Hand), Margin = new Thickness(0, 0, 0, 2), Tag = page, Background = Brushes.Transparent };
                var target = page;
                box.PointerReleased += (s, e) => { if (e.InitialPressMouseButton == MouseButton.Left) Show(target); };
                page.NavItem = label; page.NavBox = box;
                _navList.Children.Add(box);
            }
            Show(_pages.FirstOrDefault(p => startPage != null && p.Title.StartsWith(startPage, StringComparison.OrdinalIgnoreCase)) ?? _pages[0]);
        }

        /// <summary>Raised after the profile was saved, so the header can refresh.</summary>
        public event Action<HearthUser> Saved;

        /// <summary>Raised when the local preferences were applied.</summary>
        public event Action SettingsChanged;

        // ------------------------------------------------------------------ frame

        private void BuildFrame()
        {
            var root = new Grid { RowDefinitions = new RowDefinitions("Auto,*,Auto") };

            _searchBox = new TextBox { Height = 24, Watermark = "Search settings (try “backup”, “sound”, “code”)", VerticalContentAlignment = VerticalAlignment.Center };
            _searchBox.Classes.Add("wlm");
            _searchBox.TextChanged += (s, e) => OnSearchChanged();
            root.Children.Add(new Border { Background = Brushes.White, BorderBrush = Ui.Brush("#D8E8F0"), BorderThickness = new Thickness(0, 0, 0, 1), Padding = new Thickness(10, 8), Child = _searchBox });

            _navList = new StackPanel();
            var nav = new Border { Background = Brushes.White, BorderBrush = Ui.Brush("#D8E8F0"), BorderThickness = new Thickness(0, 0, 1, 0), Padding = new Thickness(8), Child = _navList };
            _pageHost = new StackPanel { Margin = new Thickness(12, 10, 12, 12) };
            _pageScroll = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Auto, HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Background = Ui.Brush("#F4F9FC"), Content = _pageHost };
            var body = new Grid { ColumnDefinitions = new ColumnDefinitions("168,*") };
            body.Children.Add(nav);
            Grid.SetColumn(_pageScroll, 1);
            body.Children.Add(_pageScroll);
            Grid.SetRow(body, 1);
            root.Children.Add(body);

            _statusText = new TextBlock { Foreground = Ui.Brush("#C03535"), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 12, 0), MaxWidth = 260, TextTrimming = TextTrimming.CharacterEllipsis };
            var ok = Dialogs.NewButton("OK", 72, isDefault: true); ok.Margin = new Thickness(0, 0, 8, 0);
            var cancel = Dialogs.NewButton("Cancel", 72, isCancel: true); cancel.Margin = new Thickness(0, 0, 8, 0);
            var apply = Dialogs.NewButton("Apply", 72);
            ok.Click += async (s, e) => { if (await ApplyAllAsync()) Close(); };
            cancel.Click += (s, e) => Close();
            apply.Click += async (s, e) => { await ApplyAllAsync(); };
            var footer = new Border
            {
                Background = Ui.Brush("#E9F3F9"), BorderBrush = Ui.Brush("#D8E8F0"), BorderThickness = new Thickness(0, 1, 0, 0), Padding = new Thickness(10, 7),
                Child = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Children = { _statusText, ok, cancel, apply } },
            };
            Grid.SetRow(footer, 2);
            root.Children.Add(footer);
            Content = root;
        }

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
                p.NavBox.Background = on
                    ? new LinearGradientBrush { StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative), GradientStops = { new GradientStop(Color.Parse("#F7FCFE"), 0), new GradientStop(Color.Parse("#D6F0FD"), 1) } }
                    : (IBrush)Brushes.Transparent;
                p.NavBox.BorderBrush = on ? Ui.Brush("#9ADFFE") : Brushes.Transparent;
                p.NavBox.BorderThickness = new Thickness(1);
                p.NavItem.FontWeight = on ? FontWeight.SemiBold : FontWeight.Normal;
                p.NavItem.Foreground = Ui.Brush(on ? "#1B3C5A" : "#355A88");
            }
            _pageHost.Children.Clear();
            _apply.Clear();
            _profileName = null; _profileMessage = null;
            _pageHost.Children.Add(new TextBlock { Text = page.Title, FontSize = 19, Foreground = Ui.Brush("#355A88"), Margin = new Thickness(0, 0, 0, 8) });
            try { page.Build(_pageHost); }
            catch (Exception ex) { Log.Write("options page " + page.Title + ": " + ex); }
            _pageScroll.Offset = new Vector(0, 0);
        }

        private void OnSearchChanged()
        {
            if (_pages.Count == 0 || _pages[0].NavBox == null) return;
            var q = (_searchBox.Text ?? "").Trim().ToLowerInvariant();
            Page first = null;
            foreach (var p in _pages)
            {
                var hit = q.Length == 0 || q.Split(' ').All(w => p.Keywords.Contains(w));
                p.NavBox.IsVisible = hit;
                if (hit && first == null) first = p;
            }
            if (first != null && (_current == null || !_current.NavBox.IsVisible)) Show(first);
        }

        private async Task<bool> ApplyAllAsync()
        {
            _statusText.Text = "";
            try
            {
                foreach (var a in _apply.ToList()) a();
                Sounds.Enabled = _settings.SoundsEnabled;
                var handler = SettingsChanged;
                if (handler != null) handler();
                if (_profileName != null)
                {
                    var user = await _account.Session.Api.UpdateProfileAsync(displayName: (_profileName.Text ?? "").Trim(), statusMessage: (_profileMessage.Text ?? "").Trim());
                    var saved = Saved;
                    if (saved != null) saved(user);
                }
                return true;
            }
            catch (HearthException ex) { _statusText.Text = ex.Message; }
            catch (Exception ex) { _statusText.Text = "Could not save: " + ex.Message; }
            return false;
        }

        /// <summary>Runs a server action, shows its result in the footer, and keeps the window alive if it fails.</summary>
        private async void Run(Func<Task> work, string done = null, Action after = null)
        {
            _statusText.Foreground = Ui.Brush("#C03535");
            _statusText.Text = "";
            try
            {
                await work();
                if (done != null) { _statusText.Foreground = Ui.Brush("#1F7A3A"); _statusText.Text = done; }
                if (after != null) after();
            }
            catch (OperationCanceledException) { }
            catch (Exception ex) { _statusText.Text = ex.Message; }
        }

        private HearthApiClient Api { get { return _account.Session.Api; } }

        // ------------------------------------------------------------------ small controls, to match the board

        private static Border Group(string title, params Control[] rows)
        {
            var stack = new StackPanel();
            if (title != null) stack.Children.Add(new TextBlock { Text = title, FontWeight = FontWeight.SemiBold, FontSize = 13, Foreground = Ui.Brush("#355A88"), Margin = new Thickness(0, 0, 0, 7) });
            foreach (var r in rows)
            {
                if (r == null) continue;
                r.Margin = new Thickness(0, 0, 0, 7);
                stack.Children.Add(r);
            }
            return new Border { Background = Brushes.White, BorderBrush = Ui.Brush("#D8E8F0"), BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Padding = new Thickness(12, 10), Margin = new Thickness(0, 0, 0, 8), Child = stack };
        }

        private static StackPanel Row(string label, params Control[] items)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            if (label != null) row.Children.Add(new TextBlock { Text = label, Width = 130, VerticalAlignment = VerticalAlignment.Center });
            var first = true;
            foreach (var i in items)
            {
                if (!first) i.Margin = new Thickness(8, 0, 0, 0);
                first = false;
                row.Children.Add(i);
            }
            return row;
        }

        private static TextBox Field(string text, double width, bool readOnly = false) { return Ui.Field(text, width, readOnly); }

        private static Button Btn(string text, Action click, double minWidth = 0) { return Ui.Btn(text, click, minWidth); }

        private static Border Tag(string text, bool server)
        {
            var skin = server || text == "skin";
            return new Border
            {
                Background = Ui.Brush(skin ? "#E6F2F9" : "#FFF0D6"), CornerRadius = new CornerRadius(8), Padding = new Thickness(7, 1), VerticalAlignment = VerticalAlignment.Center,
                Child = new TextBlock { Text = text, FontSize = 10.5, Foreground = Ui.Brush(skin ? "#355A88" : "#7A4B00") },
            };
        }

        private const string ServerTag = "kept on the server", DeviceTag = "this PC only";

        private CheckBox Check(string text, bool value, Action<bool> apply, string tag = null, Control extra = null)
        {
            var box = new CheckBox { IsChecked = value, VerticalAlignment = VerticalAlignment.Center };
            var panel = new StackPanel { Orientation = Orientation.Horizontal };
            panel.Children.Add(new TextBlock { Text = text, VerticalAlignment = VerticalAlignment.Center });
            if (extra != null) { extra.Margin = new Thickness(6, 0, 0, 0); panel.Children.Add(extra); }
            if (tag != null) { var t = Tag(tag, tag == ServerTag); t.Margin = new Thickness(8, 0, 0, 0); panel.Children.Add(t); }
            box.Content = panel;
            _apply.Add(() => apply(box.IsChecked == true));
            return box;
        }

        private static ComboBox Combo(double width, params string[] items)
        {
            var c = new ComboBox { Width = width, Height = 24, MinHeight = 24, FontSize = 12, VerticalContentAlignment = VerticalAlignment.Center };
            foreach (var i in items) c.Items.Add(i);
            return c;
        }

        private async Task<string> PickFileAsync(string title, params string[] patterns)
        {
            var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
            {
                Title = title, AllowMultiple = false,
                FileTypeFilter = new[] { new FilePickerFileType(title) { Patterns = patterns }, FilePickerFileTypes.All },
            });
            return files == null || files.Count == 0 ? null : files[0].TryGetLocalPath();
        }

        private async Task<string> PickFolderAsync(string title)
        {
            var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { Title = title, AllowMultiple = false });
            return folders == null || folders.Count == 0 ? null : folders[0].TryGetLocalPath();
        }

        // ------------------------------------------------------------------ 1. Personal

        private TextBox _profileName, _profileMessage;

        private void PersonalPage(StackPanel host)
        {
            var me = _account.Me;
            _profileName = Field(me == null ? "" : me.DisplayName, 300);
            _profileMessage = Field(me == null ? "" : me.StatusMessage, 300);
            _profileMessage.MaxLength = 160;
            host.Children.Add(Group("Profile", Row("Display name", _profileName), Row("Personal message", _profileMessage)));
            host.Children.Add(Group("Picture",
                Row(null, Btn("Choose picture…", () => ChoosePicture()), Btn("Remove picture", () => Run(async () => { var u = await Api.DeleteAvatarAsync(); var h = Saved; if (h != null) h(u); }, "Picture removed.")))));
            host.Children.Add(Group("Signed in",
                Row("Username", Ui.Text(me == null ? "" : me.Username)),
                Row("Server", Ui.Text(_account.ServerUrl))));
        }

        private async void ChoosePicture()
        {
            var path = await PickFileAsync("Pictures", "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp");
            if (path == null) return;
            Run(async () =>
            {
                using (var f = System.IO.File.OpenRead(path))
                {
                    var ext = System.IO.Path.GetExtension(path).ToLowerInvariant();
                    var mime = ext == ".png" ? "image/png" : ext == ".gif" ? "image/gif" : ext == ".webp" ? "image/webp" : "image/jpeg";
                    var user = await Api.UploadAvatarAsync(f, System.IO.Path.GetFileName(path), mime);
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
                Row("Username", user, Btn("Change…", async () =>
                {
                    var v = await Prompt.ShowAsync(this, "Change username", null, new Prompt.Item("New username", user.Text), new Prompt.Item("Password", "", true));
                    if (v == null) return;
                    Run(async () => { var u = await Api.ChangeUsernameAsync(v[1], v[0].Trim()); var h = Saved; if (h != null) h(u); }, "Username changed.");
                })),
                Row("Password", Btn("Change password…", async () =>
                {
                    var v = await Prompt.ShowAsync(this, "Change password", null, new Prompt.Item("Current password", "", true), new Prompt.Item("New password", "", true), new Prompt.Item("New password again", "", true));
                    if (v == null) return;
                    if (v[1] != v[2]) { _statusText.Text = "The two new passwords are different."; return; }
                    Run(() => Api.ChangePasswordAsync(v[0], v[1]), "Password changed.");
                }), Ui.Text("8+ characters", "#777777"))));
            host.Children.Add(TwoStepGroup());

            var saved = _account.Settings;
            host.Children.Add(Group("This computer",
                Check("Remember me", saved.RememberUsername, v => { saved.RememberUsername = v; Persist(); }),
                Check("Remember my password", saved.RememberPassword, v => { saved.RememberPassword = v; Persist(); }, "key file, this PC"),
                Check("Sign me in automatically", saved.SignInAutomatically, v => { saved.SignInAutomatically = v; Persist(); }),
                Row(null, Btn("Forget this device", () => Run(() => _account.ForgetRememberedDeviceAsync(), "This device was forgotten, here and on the server.")),
                    Ui.Text("Removes the remember-device token on the server too", "#777777"))));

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

        private Control TwoStepGroup()
        {
            var state = Ui.Text("Checking…");
            var actions = new StackPanel { Orientation = Orientation.Horizontal };
            var group = Group("Two-step sign-in", Row(null, state), actions);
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
                        actions.Children.Add(Btn("Turn off…", async () =>
                        {
                            var v = await Prompt.ShowAsync(this, "Turn off two-step sign-in", null, new Prompt.Item("Password", "", true), new Prompt.Item("Code", ""));
                            if (v == null) return;
                            Run(() => Api.TwoStepDisableAsync(v[0], v[1].Trim()), "Two-step sign-in is off.", refresh);
                        }));
                    }
                    else
                    {
                        state.Text = "Two-step sign-in is off.";
                        actions.Children.Add(Btn("Turn on…", () => StartTwoStep(refresh)));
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
                var v = await Prompt.ShowAsync(this, "Turn on two-step sign-in", null, new Prompt.Item("Key", setup.Secret, false, true), new Prompt.Item("Code from the app", ""));
                if (v == null) return;
                var rec = await Api.TwoStepEnableAsync(v[1].Trim());
                await Prompt.ShowAsync(this, "Keep these recovery codes", null, new Prompt.Item("Recovery codes", string.Join("  ", rec.Recovery ?? new List<string>()), false, true));
                refresh();
            }
            catch (Exception ex) { _statusText.Foreground = Ui.Brush("#C03535"); _statusText.Text = ex.Message; }
        }

        // ------------------------------------------------------------------ 3. Privacy & contacts

        private void PrivacyPage(StackPanel host)
        {
            var code = Field("…", 140, true);
            code.FontFamily = new FontFamily("monospace"); code.FontSize = 14;
            Run(async () => { var c = await Api.GetFriendCodeAsync(); code.Text = c.Display ?? c.Code; });
            host.Children.Add(Group("My friend code",
                Row(null, code, Btn("Copy", async () => { try { await Clipboard.SetTextAsync(code.Text); _statusText.Foreground = Ui.Brush("#1F7A3A"); _statusText.Text = "Copied."; } catch (Exception) { } }),
                    Btn("Make a new code", () => Run(async () => { var c = await Api.RegenerateFriendCodeAsync(); code.Text = c.Display ?? c.Code; }, "New code made. The old one stopped working.")))));

            var requests = new StackPanel();
            host.Children.Add(Group("Requests", requests));
            var blocked = new StackPanel();
            var who = Field("", 200);
            who.Watermark = "Block a username…";
            host.Children.Add(Group("Blocked", blocked, Row(null, who, Btn("Block", () => BlockByName(who, blocked)))));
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
                foreach (var u in list.Incoming ?? new List<HearthUser>())
                {
                    var user = u;
                    var row = Row(null, new TextBlock { Text = Name(user), Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        Btn("Accept", () => Run(() => Api.AcceptContactAsync(user.Id), "Accepted.", () => LoadRequests(panel))),
                        Btn("Ignore", () => Run(() => Api.RemoveContactAsync(user.Id), "Ignored.", () => LoadRequests(panel))));
                    row.Margin = new Thickness(0, 0, 0, 4);
                    panel.Children.Add(row);
                }
                foreach (var u in list.Outgoing ?? new List<HearthUser>())
                {
                    var user = u;
                    var row = Row(null, new TextBlock { Text = Name(user), Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        Ui.Text("sent by you", "#777777"),
                        Btn("Cancel", () => Run(() => Api.RemoveContactAsync(user.Id), "Request cancelled.", () => LoadRequests(panel))));
                    row.Margin = new Thickness(0, 0, 0, 4);
                    panel.Children.Add(row);
                }
            }
            catch (Exception ex) { Log.Write("requests: " + ex.Message); }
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
                    var row = Row(null, new TextBlock { Text = string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName, Width = 150, VerticalAlignment = VerticalAlignment.Center },
                        Btn("Unblock", () => Run(() => Api.UnblockAsync(user.Id), "Unblocked.", () => LoadBlocked(panel))));
                    row.Margin = new Thickness(0, 0, 0, 4);
                    panel.Children.Add(row);
                }
            }
            catch (Exception ex) { Log.Write("blocked: " + ex.Message); }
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
            host.Children.Add(EncryptionGroup());
        }

        private Control EncryptionGroup()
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
                        actions.Children.Add(Btn("Check again", () => Run(() => e2ee.InitAsync(false), null, refresh)));
                        break;
                    default:
                        state.Text = "Encryption is not set up on this account yet.";
                        actions.Children.Add(Btn("Set up on this PC…", () => Run(() => e2ee.InitAsync(true), "Encryption is ready on this PC.", refresh)));
                        break;
                }
            };
            if (e2ee != null) Run(() => e2ee.InitAsync(false), null, refresh);
            refresh();
            return Group("Encrypted chats", Row(null, state), actions);
        }

        // ------------------------------------------------------------------ 5. Notifications & sounds

        private void NotificationsPage(StackPanel host)
        {
            host.Children.Add(Group("On this PC",
                Check("Play sounds", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v, DeviceTag),
                Check("Show a notification when a message arrives", _settings.Toasts, v => _settings.Toasts = v, DeviceTag),
                Check("Keep running in the notification area when I close the window", _settings.CloseToTray, v => _settings.CloseToTray = v, DeviceTag)));
            var chats = new StackPanel();
            host.Children.Add(Group("Chats", chats));
            LoadChatNotifications(chats);
            host.Children.Add(Group("Problems",
                Check("Send a report to the server when the app crashes", _settings.CrashReports, v => _settings.CrashReports = v, DeviceTag)));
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
                var mute = new CheckBox { IsChecked = room.IsMuted(now), Content = "Mute", VerticalAlignment = VerticalAlignment.Center };
                var level = Combo(150, "All messages", "Only when named", "Nothing");
                level.SelectedIndex = room.EffectiveNotifyLevel == "mentions" ? 1 : room.EffectiveNotifyLevel == "none" ? 2 : 0;
                var other = room.Members == null ? null : room.Members.FirstOrDefault(m => m.Id != _account.Me.Id);
                var title = !string.IsNullOrWhiteSpace(room.Name) ? room.Name : other == null ? "Chat" : (string.IsNullOrWhiteSpace(other.DisplayName) ? other.Username : other.DisplayName);
                mute.IsCheckedChanged += (s, e) => Run(() => Api.SetRoomMutedAsync(room.Id, mute.IsChecked == true ? (long?)0 : null), mute.IsChecked == true ? "Muted." : "Unmuted.");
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
            host.Children.Add(Group("Calls", info));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                info.Text = s.Feature("calls") ? "This server offers voice and video calls. Start one from the Call button in a chat." : "This server does not offer calls, so the Call button is hidden.";
            });
            host.Children.Add(Group("This PC",
                Check("Play sounds, including the ringing for incoming calls", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v, DeviceTag),
                Check("Start calls with the camera off", _settings.CameraOffInCalls, v => _settings.CameraOffInCalls = v, DeviceTag)));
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
                        Width = 128, Height = 58, CornerRadius = new CornerRadius(4), Margin = new Thickness(0, 0, 12, 0), Cursor = new Cursor(StandardCursorType.Hand),
                        BorderThickness = new Thickness(2), BorderBrush = on ? Ui.Brush("#3C7FB1") : Brushes.Transparent,
                        Background = new LinearGradientBrush
                        {
                            StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative), EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                            GradientStops = { new GradientStop(p.Sky(0), 0), new GradientStop(p.Sky(1), 0.5), new GradientStop(SkinPack.C(p.Window, "#FFFFFF"), 1) },
                        },
                    };
                    swatch.PointerReleased += (s, e) => { chosen = p.Name; build(); };
                    var cell = new StackPanel { Margin = new Thickness(0, 0, 0, 6) };
                    cell.Children.Add(swatch);
                    cell.Children.Add(new TextBlock { Text = p.Name + (on ? " (selected)" : ""), Margin = new Thickness(2, 3, 0, 0) });
                    picks.Children.Add(cell);
                }
            };
            build();
            _apply.Add(() => _settings.Skin = chosen);

            var import = Btn("Import skin…", async () =>
            {
                var path = await PickFileAsync("Skin (*.json)", "*.json");
                if (path == null) return;
                try
                {
                    var text = System.IO.File.ReadAllText(path);
                    var pack = Newtonsoft.Json.JsonConvert.DeserializeObject<SkinPack>(text);
                    if (pack == null || string.IsNullOrWhiteSpace(pack.Name)) throw new InvalidOperationException("The file has no skin name.");
                    _settings.AddSkinPack(text); chosen = pack.Name; build();
                }
                catch (Exception ex) { await MessageDialog.ConfirmAsync(this, "That skin could not be read", ex.Message, "OK", "Close"); }
            });
            var export = Btn("Export skin…", async () =>
            {
                var pack = SkinPack.All().Reverse().FirstOrDefault(p => string.Equals(p.Name, chosen, StringComparison.OrdinalIgnoreCase)) ?? SkinPack.Hearth;
                var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
                {
                    Title = "Export skin", SuggestedFileName = pack.Name + ".json", DefaultExtension = "json",
                    FileTypeChoices = new[] { new FilePickerFileType("Skin (*.json)") { Patterns = new[] { "*.json" } } },
                });
                var target = file == null ? null : file.TryGetLocalPath();
                if (target != null) System.IO.File.WriteAllText(target, Newtonsoft.Json.JsonConvert.SerializeObject(pack, Newtonsoft.Json.Formatting.Indented));
            });
            host.Children.Add(Group("Skin", picks, Row(null, import, export)));

            var density = Combo(150, "Comfortable (24 px)", "Compact (20 px)");
            density.SelectedIndex = _settings.CompactList ? 1 : 0;
            _apply.Add(() => _settings.CompactList = density.SelectedIndex == 1);

            var accent = Field(_settings.Accent ?? "", 90);
            var accentSwatch = new Border { Width = 20, Height = 20, BorderBrush = Ui.Brush("#8FB6CC"), BorderThickness = new Thickness(1), VerticalAlignment = VerticalAlignment.Center };
            Action showAccent = () =>
            {
                Color c;
                accentSwatch.Background = Color.TryParse((accent.Text ?? "").Trim(), out c) ? new SolidColorBrush(c) : Ui.Brush("#349CCD");
            };
            accent.TextChanged += (s, e) => showAccent(); showAccent();
            _apply.Add(() =>
            {
                var t = (accent.Text ?? "").Trim();
                Color c;
                if (t.Length == 0) _settings.Accent = null;
                else if (Color.TryParse(t, out c)) _settings.Accent = t;
            });

            var wallpaper = Combo(150, "Sky wash", "Plain", "Picture");
            var picture = _settings.Wallpaper != "sky" && _settings.Wallpaper != "none" ? _settings.Wallpaper : null;
            wallpaper.SelectedIndex = _settings.Wallpaper == "sky" ? 0 : _settings.Wallpaper == "none" ? 1 : 2;
            var chooseWall = Btn("Choose picture…", async () =>
            {
                var path = await PickFileAsync("Pictures", "*.png", "*.jpg", "*.jpeg", "*.bmp");
                if (path != null) { picture = path; wallpaper.SelectedIndex = 2; }
            });
            _apply.Add(() => _settings.Wallpaper = wallpaper.SelectedIndex == 0 ? "sky" : wallpaper.SelectedIndex == 1 ? "none" : (picture ?? "sky"));

            var size = Combo(150, "80%", "90%", "100%", "110%", "125%", "150%");
            size.SelectedItem = _settings.TextScale + "%";
            if (size.SelectedIndex < 0) size.SelectedItem = "100%";
            _apply.Add(() => { int v; if (size.SelectedItem != null && int.TryParse(size.SelectedItem.ToString().TrimEnd('%'), out v)) _settings.TextScale = v; });

            var reset = Btn("Follow the skin again", () => { accent.Text = ""; wallpaper.SelectedIndex = 0; });
            reset.HorizontalAlignment = HorizontalAlignment.Stretch;
            reset.HorizontalContentAlignment = HorizontalAlignment.Center;

            host.Children.Add(Group("Details (start from the skin; yours wins)",
                Check("Chat bubbles", _settings.Bubbles, v => _settings.Bubbles = v, "skin"),
                Check("“name says:” lines", _settings.SaysLines, v => _settings.SaysLines = v, "skin"),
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
            host.Children.Add(Group("This server", Row("Address", Ui.Text(_account.ServerUrl)), facts));
            Run(async () =>
            {
                var s = await Api.GetServerInfoAsync();
                facts.Children.Add(Row("Software", Ui.Text((s.Name ?? s.Software ?? "Hearth") + " " + (s.Version ?? ""))));
                facts.Children.Add(Row("Registration", Ui.Text(s.Registration ?? "unknown")));
                if (s.Features != null && s.Features.Count > 0)
                    facts.Children.Add(Row("Features", new TextBlock { Text = string.Join(", ", s.Features.Where(f => f.Value).Select(f => f.Key)), TextWrapping = TextWrapping.Wrap, MaxWidth = 400 }));
                if (s.Limits != null)
                    facts.Children.Add(Row("Limits", new TextBlock { Text = string.Join(", ", s.Limits.Properties().Select(p => p.Name + " " + p.Value)), TextWrapping = TextWrapping.Wrap, MaxWidth = 400, Foreground = Ui.Brush("#777777") }));
            });
            var link = Field("", 260, true);
            host.Children.Add(Group("Invite someone",
                Row(null, Btn("Make an invite code", () => Run(async () => { link.Text = await Api.CreateInviteAsync(); }, "Invite made. Give the code to the person you want to invite.")), link,
                    Btn("Copy", async () => { try { if (link.Text.Length > 0) await Clipboard.SetTextAsync(link.Text); } catch (Exception) { } }))));
        }
    }
}
