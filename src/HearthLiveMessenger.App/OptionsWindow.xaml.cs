using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options, laid out like Hearth Live Messenger for Android's settings and the Linux client: a searchable page list on the left and
    /// cards of rows on the right. Switches apply at once; fields and the profile are saved when the window closes.
    /// Things the server owns (password, two-step, blocks, backups) act at once.
    /// </summary>
    public partial class OptionsWindow : Window
    {
        private static readonly string[][] Accents =
        {
            new[] { "Hearth blue", null }, new[] { "Blue", "#2F6FED" }, new[] { "Teal", "#0F9D8A" }, new[] { "Green", "#2E9E4F" }, new[] { "Yellow", "#E0A100" },
            new[] { "Red", "#D93025" }, new[] { "Pink", "#D6336C" }, new[] { "Purple", "#7048E8" }, new[] { "Graphite", "#607D8B" },
        };

        private sealed class Page
        {
            public string Title;
            public string Keywords;
            public Action<Panel> Build;
            public Border NavBox;
        }

        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;
        private readonly List<Page> _pages = new List<Page>();
        private readonly List<Action> _apply = new List<Action>();
        private Page _current;
        private bool _closing;

        public OptionsWindow(HearthAccount account, LocalSettings settings, string startPage = null)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (settings == null) throw new ArgumentNullException("settings");
            InitializeComponent();
            _account = account;
            _settings = settings;

            AddPage("Profile", "name picture avatar status message personal", PersonalPage);
            AddPage("Username and password", "password username two-step code authenticator recovery remember device sign-in away offline account security", AccountPage);
            AddPage("Privacy", "friend code requests blocked block receipts typing contacts", PrivacyPage);
            AddPage("Chats and calls", "typing nudge shake enter send encrypted e2ee key messages call camera microphone video", MessagesPage);
            AddPage("Notifications and sounds", "sound toast notification mute notify mentions tray crash report", NotificationsPage);
            AddPage("Files and backup", "backup restore folder webdav s3 ftp sftp server quota key download files photos encryption", FilesPage);
            AddPage("Appearance", "theme dark light black accent colour color density says tiles", AppearancePage);
            AddPage("About", "server version invite link registration limits features motd", ServerPage);

            foreach (var page in _pages)
            {
                var box = new Border { Style = HearthParts.S("Row"), Padding = new Thickness(10, 7, 10, 7), CornerRadius = new CornerRadius(6), Cursor = Cursors.Hand, Tag = page, Child = HearthParts.Text(page.Title, 13) };
                box.MouseLeftButtonUp += (s, e) => Show((Page)((Border)s).Tag);
                page.NavBox = box;
                NavList.Children.Add(box);
            }
            PreviewKeyDown += (s, e) => { if (e.Key == Key.Escape) { e.Handled = true; Close(); } };
            Closing += OnClosingWindow;
            Loaded += (s, e) => SearchBox.Focus();
            Show(_pages.FirstOrDefault(p => startPage != null && p.Title.StartsWith(startPage, StringComparison.OrdinalIgnoreCase)) ?? _pages[0]);
        }

        /// <summary>Raised after the profile was saved, so the header can refresh.</summary>
        public event Action<HearthUser> Saved;

        /// <summary>Raised when the local preferences were applied.</summary>
        public event Action SettingsChanged;

        /// <summary>Raised when Sign out was chosen.</summary>
        public event Action SignOutChosen;

        // ------------------------------------------------------------------ frame

        private void AddPage(string title, string keywords, Action<Panel> build)
        {
            _pages.Add(new Page { Title = title, Keywords = title.ToLowerInvariant() + " " + keywords, Build = build });
        }

        private void Show(Page page)
        {
            ApplyLocal();
            _current = page;
            foreach (var p in _pages) p.NavBox.Style = HearthParts.S(p == page ? "RowSelected" : "Row");
            PageHost.Children.Clear();
            _apply.Clear();
            _profileName = null; _profileMessage = null;
            PageHost.Children.Add(HearthParts.Text(page.Title, 19, "Section"));
            try { page.Build(PageHost); }
            catch (Exception ex) { PageHost.Children.Add(HearthParts.Text("This page could not be built: " + ex.Message, 12.5, "Danger")); }
            PageScroll.ScrollToTop();
        }

        private void OnSearchChanged(object sender, TextChangedEventArgs e)
        {
            var q = (SearchBox.Text ?? "").Trim().ToLowerInvariant();
            Page first = null;
            foreach (var p in _pages)
            {
                var hit = q.Length == 0 || q.Split(' ').All(w => p.Keywords.Contains(w));
                p.NavBox.Visibility = hit ? Visibility.Visible : Visibility.Collapsed;
                if (hit && first == null) first = p;
            }
            if (first != null && (_current == null || _current.NavBox.Visibility != Visibility.Visible)) Show(first);
        }

        private void OnOk(object sender, RoutedEventArgs e) { Close(); }

        private async void OnClosingWindow(object sender, System.ComponentModel.CancelEventArgs e)
        {
            if (_closing) return;
            e.Cancel = true;
            _closing = true;
            // Close() throws while this event is still running, which it is when the work below finishes at once.
            await System.Windows.Threading.Dispatcher.Yield();
            await ApplyAllAsync();
            Close();
        }

        /// <summary>Runs the pending field changes of the page on screen.</summary>
        private void ApplyLocal()
        {
            foreach (var a in _apply.ToList()) a();
            Infrastructure.Sounds.Enabled = _settings.SoundsEnabled;
            var handler = SettingsChanged;
            if (handler != null) handler();
        }

        private async Task<bool> ApplyAllAsync()
        {
            StatusText.Text = "";
            try
            {
                ApplyLocal();
                if (_profileName != null)
                {
                    var name = (_profileName.Text ?? "").Trim();
                    var message = (_profileMessage.Text ?? "").Trim();
                    var me = _account.Me;
                    if (me == null || name != (me.DisplayName ?? "") || message != (me.StatusMessage ?? ""))
                    {
                        var user = await _account.Session.Api.UpdateProfileAsync(displayName: name, statusMessage: message);
                        var saved = Saved;
                        if (saved != null) saved(user);
                    }
                }
                return true;
            }
            catch (HearthException ex) { StatusText.Text = ex.Message; }
            catch (Exception ex) { StatusText.Text = "Could not save: " + ex.Message; }
            return false;
        }

        /// <summary>Runs a server action, shows its result in the footer.</summary>
        private async void Run(Func<Task> work, string done = null, Action after = null)
        {
            StatusText.Res(TextBlock.ForegroundProperty, "Danger");
            StatusText.Text = "";
            try
            {
                await work().ConfigureAwait(true);
                if (done != null) { StatusText.Res(TextBlock.ForegroundProperty, "TextSoft"); StatusText.Text = done; }
                if (after != null) after();
            }
            catch (OperationCanceledException) { }
            catch (Exception ex) { StatusText.Text = ex.Message; }
        }

        private HearthApiClient Api { get { return _account.Session.Api; } }

        private void Restyle()
        {
            HearthResources.ApplyFrom(_settings);
        }

        // ------------------------------------------------------------------ row kinds (shared with the Linux client)

        /// <summary>No explainer lines in Hearth; kept so call sites stay simple.</summary>
        private static UIElement Note(string text) { return null; }

        /// <summary>A titled card of rows, with thin rules between them.</summary>
        private static FrameworkElement Group(string title, params UIElement[] rows)
        {
            var outer = new StackPanel();
            if (title != null)
            {
                var t = HearthParts.Text(title, 15, "Section");
                t.Margin = new Thickness(2, 4, 0, 6);
                outer.Children.Add(t);
            }
            var stack = new StackPanel();
            var first = true;
            foreach (var r in rows)
            {
                if (r == null) continue;
                if (!first)
                {
                    var rule = new Border { Height = 1, Margin = new Thickness(14, 0, 14, 0) };
                    rule.Res(Border.BackgroundProperty, "Line");
                    stack.Children.Add(rule);
                }
                first = false;
                var f = r as FrameworkElement;
                if (f != null && f.Margin == default(Thickness)) f.Margin = new Thickness(14, 9, 14, 9);
                stack.Children.Add(r);
            }
            outer.Children.Add(new Border { Style = HearthParts.S("CardStyle"), Padding = new Thickness(0, 4, 0, 4), Child = stack });
            return outer;
        }

        /// <summary>A label on the left, its controls on the right.</summary>
        private static FrameworkElement Row(string label, params UIElement[] items)
        {
            var g = new Grid { MinHeight = 26 };
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            g.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var right = new HStack { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
            foreach (var i in items) if (i != null) right.Children.Add(i);
            if (label != null)
            {
                var t = HearthParts.Text(label, 13);
                t.VerticalAlignment = VerticalAlignment.Center;
                t.Margin = new Thickness(0, 0, 12, 0);
                g.Children.Add(t);
                Grid.SetColumn(right, 1);
            }
            else
            {
                Grid.SetColumnSpan(right, 2);
                right.HorizontalAlignment = HorizontalAlignment.Left;
            }
            g.Children.Add(right);
            return g;
        }

        private static TextBox Field(string text, double width, bool readOnly = false)
        {
            return new TextBox { Text = text ?? "", Width = width, IsReadOnly = readOnly };
        }

        private static Button Btn(string text, RoutedEventHandler click, double minWidth = 0)
        {
            var b = new Button { Content = text.TrimEnd('…', '.'), MinWidth = minWidth };
            b.Click += click;
            return b;
        }

        /// <summary>Maps the old fixed colours of the page code onto the Hearth palette.</summary>
        private static Brush Brush(string hex)
        {
            switch ((hex ?? "").ToUpperInvariant())
            {
                case "#355A88": return HearthResources.Brush("Section");
                case "#C03535": return HearthResources.Brush("Danger");
                case "#1F7A3A": return HearthResources.Brush("Online");
                case "#2F93C4": return HearthResources.Brush("Accent");
                case "#CFE3EF": return HearthResources.Brush("Line");
                case "#EEF4F8": return HearthResources.Brush("Wall");
                default: return HearthResources.Brush("TextSoft");
            }
        }

        private static TextBlock Value(string text) { var t = HearthParts.Text(text ?? "", 13, "TextSoft"); t.VerticalAlignment = VerticalAlignment.Center; return t; }

        private const string ServerTag = null, DeviceTag = null;

        /// <summary>A switch row: label left, Hearth switch right. Applies at once.</summary>
        private FrameworkElement Check(string text, bool value, Action<bool> apply, string tag = null, UIElement extra = null)
        {
            var box = new CheckBox { IsChecked = value, Style = HearthParts.S("Switch"), VerticalAlignment = VerticalAlignment.Center };
            RoutedEventHandler changed = (s, e) => { apply(box.IsChecked == true); ApplyLocal(); };
            box.Checked += changed;
            box.Unchecked += changed;
            var row = (Grid)Row(text, extra, box);
            row.Background = Brushes.Transparent;
            row.MouseLeftButtonUp += (s, e) => { if (!(e.OriginalSource is CheckBox) && !(extra != null && extra.IsMouseOver)) box.IsChecked = box.IsChecked != true; };
            return row;
        }

        /// <summary>A row of pills, the chosen one filled: Light · Dark · Black.</summary>
        private static FrameworkElement Choice(string label, string[] options, string current, Action<string> set)
        {
            var buttons = new List<Button>();
            var pills = new List<UIElement>();
            foreach (var option in options)
            {
                var captured = option;
                Button b = null;
                b = HearthParts.Pill(option, () =>
                {
                    foreach (var other in buttons) HearthParts.SetPrimary(other, other == b);
                    set(captured);
                });
                HearthParts.SetPrimary(b, option == current);
                buttons.Add(b);
                pills.Add(b);
            }
            return Row(label, pills.ToArray());
        }

        // ------------------------------------------------------------------ 1. Personal

        private TextBox _profileName, _profileMessage;

        private void PersonalPage(Panel host)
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

        private void AccountPage(Panel host)
        {
            var me = _account.Me;
            var user = Field(me == null ? "" : me.Username, 180);
            host.Children.Add(Group("Sign-in",
                Row("Username", user, Btn("Change…", (s, e) =>
                {
                    var v = Prompt.Show(this, "Change username", null, new Prompt.Item("New username", user.Text), new Prompt.Item("Password", "", true));
                    if (v == null) return;
                    Run(async () => { var u = await Api.ChangeUsernameAsync(v[1], v[0].Trim()); var h = Saved; if (h != null) h(u); }, "Username changed.");
                })),
                Row("Password", Btn("Change password…", (s, e) =>
                {
                    var v = Prompt.Show(this, "Change password", null, new Prompt.Item("Current password", "", true), new Prompt.Item("New password", "", true), new Prompt.Item("New password again", "", true));
                    if (v == null) return;
                    if (v[1] != v[2]) { StatusText.Text = "The two new passwords are different."; return; }
                    Run(() => Api.ChangePasswordAsync(v[0], v[1]), "Password changed.");
                }))));
            host.Children.Add(TwoStepGroup());

            var saved = _account.Settings;
            host.Children.Add(Group("This computer",
                Check("Remember me", saved.RememberUsername, v => { saved.RememberUsername = v; Persist(); }),
                Check("Remember my password", saved.RememberPassword, v => { saved.RememberPassword = v; Persist(); }),
                Check("Sign me in automatically", saved.SignInAutomatically, v => { saved.SignInAutomatically = v; Persist(); }),
                Row(null, Btn("Forget this device", (s, e) => Run(() => _account.ForgetRememberedDeviceAsync(), "This device was forgotten, here and on the server.")))));

            var minutes = Field(_settings.AwayAfterMinutes.ToString(), 40);
            var idle = new StackPanel { Orientation = Orientation.Horizontal };
            idle.Children.Add(minutes);
            idle.Children.Add(new TextBlock { Text = " minutes idle", VerticalAlignment = VerticalAlignment.Center });
            host.Children.Add(Group("Presence",
                Check("Show me as Away after", _settings.AwayWhenIdle, v => _settings.AwayWhenIdle = v, DeviceTag, idle),
                Check("Appear offline when I sign in", _settings.AppearOffline, v => _settings.AppearOffline = v)));
            _apply.Add(() => { int m; if (int.TryParse(minutes.Text, out m)) _settings.AwayAfterMinutes = m; });

            host.Children.Add(Group(null, Action("Sign out", () =>
            {
                Close();
                var h = SignOutChosen;
                if (h != null) h();
            }, true)));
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
                            var v = Prompt.Show(this, "Turn off two-step sign-in", null, new Prompt.Item("Password", "", true), new Prompt.Item("Code", ""));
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
                    "Add this key to your authenticator app.",
                    new Prompt.Item("Key", setup.Secret, false, true), new Prompt.Item("Code from the app", ""));
                if (v == null) return;
                var rec = await Api.TwoStepEnableAsync(v[1].Trim());
                Prompt.Show(this, "Keep these recovery codes", "Shown only once.", new Prompt.Item("Recovery codes", string.Join("  ", rec.Recovery ?? new List<string>()), false, true));
                refresh();
            }
            catch (Exception ex) { StatusText.Foreground = Brush("#C03535"); StatusText.Text = ex.Message; }
        }

        // ------------------------------------------------------------------ 3. Privacy & contacts

        private void PrivacyPage(Panel host)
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
                Check("Send “is writing…”", _settings.SendTyping, v => _settings.SendTyping = v)));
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

        private void MessagesPage(Panel host)
        {
            host.Children.Add(Group("Typing and nudges",
                Check("Send “is writing…” to the people I am talking to", _settings.SendTyping, v => _settings.SendTyping = v),
                Check("Shake the window when someone sends a nudge", _settings.ShakeOnNudge, v => _settings.ShakeOnNudge = v)));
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

        private void NotificationsPage(Panel host)
        {
            host.Children.Add(Group("On this PC",
                Check("Play sounds", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v),
                Check("Show a notification when a message arrives", _settings.Toasts, v => _settings.Toasts = v),
                Check("Keep running in the notification area when I close the window", _settings.CloseToTray, v => _settings.CloseToTray = v),
                Note("While you are Busy, sounds and notifications stay quiet.")));
            var chats = new StackPanel();
            host.Children.Add(Group("Chats", chats, Note("Muting and the notify level are kept on the server, so they follow you to every device.")));
            LoadChatNotifications(chats);
            host.Children.Add(Group("Problems",
                Check("Send a report to the server when the app crashes", _settings.CrashReports, v => _settings.CrashReports = v),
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
                var level = new ComboBox { Width = 150, VerticalAlignment = VerticalAlignment.Center };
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

        private void CallsPage(Panel host)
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
                Check("Play sounds, including the ringing for incoming calls", _settings.SoundsEnabled, v => _settings.SoundsEnabled = v),
                Note("Choose your camera, microphone and speakers in the call window under Devices.")));
        }

        // ------------------------------------------------------------------ 8. Appearance

        private void AppearancePage(Panel host)
        {
            host.Children.Add(Group(null,
                Choice("Theme", new[] { "Light", "Dark", "Black" }, Capital(_settings.Theme), v => { _settings.Theme = v.ToLowerInvariant(); Restyle(); }),
                AccentRow(),
                Check("\u201CName says:\u201D lines", _settings.SaysLines, v => { _settings.SaysLines = v; Restyle(); }),
                Check("Framed picture tiles", _settings.FramedTiles, v => { _settings.FramedTiles = v; Restyle(); }),
                Choice("Density", new[] { "Comfortable", "Compact" }, _settings.CompactList ? "Compact" : "Comfortable", v => { _settings.CompactList = v == "Compact"; Restyle(); }),
                Check("Connection line under the list", !_settings.HideConnection, v => _settings.HideConnection = !v),
                Action("Reset to Hearth defaults", () =>
                {
                    _settings.Theme = "light"; _settings.Accent = null; _settings.SaysLines = true; _settings.FramedTiles = true; _settings.CompactList = false;
                    Restyle();
                    Show(_current);
                })));
        }

        private static string Capital(string s)
        {
            return string.IsNullOrEmpty(s) ? "Light" : char.ToUpperInvariant(s[0]) + s.Substring(1);
        }

        private static FrameworkElement Action(string label, Action run, bool danger = false)
        {
            var word = HearthParts.Word(label, run, danger, link: !danger);
            word.HorizontalAlignment = HorizontalAlignment.Left;
            word.Padding = new Thickness(0, 2, 0, 2);
            return word;
        }

        private FrameworkElement AccentRow()
        {
            var rings = new List<Border>();
            var items = new List<UIElement>();
            foreach (var accent in Accents)
            {
                var name = accent[0];
                var hex = accent[1];
                var colour = hex == null ? ColorOf(HearthPalette.LightTheme.Accent) : (Color)ColorConverter.ConvertFromString(hex);
                var dot = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = new SolidColorBrush(colour) };
                var ring = new Border { Width = 28, Height = 28, CornerRadius = new CornerRadius(14), BorderThickness = new Thickness(2), Child = dot, Cursor = Cursors.Hand, Background = Brushes.Transparent, ToolTip = name };
                var chosen = string.Equals(_settings.Accent ?? string.Empty, hex ?? string.Empty, StringComparison.OrdinalIgnoreCase);
                ring.BorderBrush = chosen ? new SolidColorBrush(colour) : Brushes.Transparent;
                ring.MouseLeftButtonUp += (s, e) =>
                {
                    _settings.Accent = hex;
                    foreach (var other in rings) other.BorderBrush = Brushes.Transparent;
                    ring.BorderBrush = new SolidColorBrush(colour);
                    Restyle();
                };
                rings.Add(ring);
                items.Add(ring);
            }
            var row = new HStack { Orientation = Orientation.Horizontal, Spacing = 6 };
            foreach (var i in items) row.Children.Add(i);
            return Row("Accent colour", row);
        }

        private static Color ColorOf(uint argb)
        {
            return Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);
        }

        // ------------------------------------------------------------------ 9. Server

        private void ServerPage(Panel host)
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
