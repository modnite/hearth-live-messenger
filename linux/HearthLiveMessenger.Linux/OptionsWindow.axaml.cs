using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options, laid out like Hearth Live Messenger for Android's settings: the same pages and names, as a searchable page list on
    /// the left and cards of rows on the right. Local switches apply at once; the profile text is sent
    /// to the server when the window closes.
    /// </summary>
    public partial class OptionsWindow : Window
    {
        private static readonly (string Name, string Hex)[] Accents =
        {
            ("Hearth blue", null), ("Blue", "#2F6FED"), ("Teal", "#0F9D8A"), ("Green", "#2E9E4F"), ("Yellow", "#E0A100"),
            ("Red", "#D93025"), ("Pink", "#D6336C"), ("Purple", "#7048E8"), ("Graphite", "#607D8B"),
        };

        private sealed class Row
        {
            public string Page;
            public string Label;
            public Func<Control> Build;
        }

        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;
        private readonly List<Row> _rows = new List<Row>();
        private readonly List<string> _pages = new List<string>();
        private readonly StackPanel _nav = new StackPanel { Spacing = 1, Margin = new Thickness(8, 4, 8, 8) };
        private readonly StackPanel _body = new StackPanel { Margin = new Thickness(18, 14, 18, 18), Spacing = 10 };
        private readonly ScrollViewer _scroll = new ScrollViewer();
        private readonly TextBox _search = new TextBox { Classes = { "search" }, Watermark = "Search settings", Margin = new Thickness(10, 12, 10, 8) };
        private string _page;
        private string _displayName;
        private string _message;
        private string _savedName;
        private string _savedMessage;
        private FramedTile _picture;

        public OptionsWindow() : this(null, null) { }

        public OptionsWindow(HearthAccount account, LocalSettings settings)
        {
            InitializeComponent();
            _account = account;
            _settings = settings;
            var me = account == null ? null : account.Me;
            _displayName = _savedName = me == null ? string.Empty : me.DisplayName ?? string.Empty;
            _message = _savedMessage = me == null ? string.Empty : me.StatusMessage ?? string.Empty;

            DefineRows();

            var left = new DockPanel { Width = 196 };
            left.Res(Panel.BackgroundProperty, "Card");
            DockPanel.SetDock(_search, Dock.Top);
            left.Children.Add(_search);
            left.Children.Add(_nav);
            var line = new Border { Width = 1, HorizontalAlignment = HorizontalAlignment.Right };
            line.Res(Border.BackgroundProperty, "Line");
            var leftHost = new Grid();
            leftHost.Children.Add(left);
            leftHost.Children.Add(line);

            _scroll.Content = _body;
            var footer = new Border { Padding = new Thickness(12, 8), BorderThickness = new Thickness(0, 1, 0, 0) };
            footer.Res(Border.BorderBrushProperty, "Line");
            var done = HearthParts.Pill("Done", Close, primary: true);
            done.HorizontalAlignment = HorizontalAlignment.Right;
            footer.Child = done;

            var right = new DockPanel();
            right.Res(Panel.BackgroundProperty, "Wall");
            DockPanel.SetDock(footer, Dock.Bottom);
            right.Children.Add(footer);
            right.Children.Add(_scroll);

            Root.ColumnDefinitions = new ColumnDefinitions("Auto,*");
            Grid.SetColumn(right, 1);
            Root.Children.Add(leftHost);
            Root.Children.Add(right);

            _search.TextChanged += (s, e) => Show();
            AddHandler(KeyDownEvent, (s, e) => { if (e.Key == Key.Escape) { e.Handled = true; Close(); } }, Avalonia.Interactivity.RoutingStrategies.Tunnel);
            Closing += async (s, e) => await SaveProfileAsync();
            Opened += (s, e) => _search.Focus();
            _page = _pages[0];
            Show();
        }

        public event Action<HearthUser> Saved;
        public event Action SignOutChosen;

        // ---------------------------------------------------------------- the rows, page by page

        private void Add(string page, string label, Func<Control> build)
        {
            if (!_pages.Contains(page)) _pages.Add(page);
            _rows.Add(new Row { Page = page, Label = label, Build = build });
        }

        private void DefineRows()
        {
            Add("Profile", "Picture", PictureRow);
            Add("Profile", "Display name", () => Field("Display name", _displayName, v => _displayName = v, 64));
            Add("Profile", "Personal message", () => Field("Personal message", _message, v => _message = v, 160));
            Add("Profile", "Friend code", FriendCodeRow);

            Add("Notifications and sounds", "Message alerts", () => Switch("Message alerts", _settings.Toasts, v => _settings.Toasts = v));
            Add("Notifications and sounds", "In-chat sounds", () => Switch("In-chat sounds", _settings.SoundsEnabled, v => { _settings.SoundsEnabled = v; Sounds.Enabled = v; }));
            Add("Notifications and sounds", "Keep running in the tray when closed", () => Switch("Keep running in the tray when closed", _settings.CloseToTray, v => _settings.CloseToTray = v));

            Add("Appearance", "Theme", () => Choice("Theme", new[] { "Light", "Dark", "Black" }, Capital(_settings.Theme), v => { _settings.Theme = v.ToLowerInvariant(); Restyle(); }));
            Add("Appearance", "Accent colour", AccentRow);
            Add("Appearance", "\u201CName says:\u201D lines", () => Switch("\u201CName says:\u201D lines", _settings.SaysLines, v => { _settings.SaysLines = v; Restyle(); }));
            Add("Appearance", "Framed picture tiles", () => Switch("Framed picture tiles", _settings.FramedTiles, v => { _settings.FramedTiles = v; Restyle(); }));
            Add("Appearance", "Density", () => Choice("Density", new[] { "Comfortable", "Compact" }, _settings.CompactList ? "Compact" : "Comfortable", v => { _settings.CompactList = v == "Compact"; Restyle(); }));
            Add("Appearance", "Reset to Hearth defaults", () => Action("Reset to Hearth defaults", () =>
            {
                _settings.Theme = "light"; _settings.Accent = null; _settings.SaysLines = true; _settings.FramedTiles = true; _settings.CompactList = false;
                Restyle();
                Show();
            }));

            Add("Chats and calls", "Show that I am writing", () => Switch("Show that I am writing", _settings.SendTyping, v => _settings.SendTyping = v));
            Add("Chats and calls", "Shake the window on a nudge", () => Switch("Shake the window on a nudge", _settings.ShakeOnNudge, v => _settings.ShakeOnNudge = v));

            Add("Privacy", "Blocked people", BlockedRow);

            Add("Username and password", "Username", () => Line("Username", _account != null && _account.Me != null ? _account.Me.Username : string.Empty));
            Add("Username and password", "Change password", PasswordRow);
            Add("Username and password", "Sign out", () => Action("Sign out", () => { Close(); SignOutChosen?.Invoke(); }, danger: true));

            var version = typeof(OptionsWindow).Assembly.GetName().Version;
            Add("About", "Hearth Live Messenger", () => Line("Hearth Live Messenger", version == null ? string.Empty : version.ToString(3)));
        }

        private static string Capital(string s)
        {
            return string.IsNullOrEmpty(s) ? "Light" : char.ToUpperInvariant(s[0]) + s.Substring(1);
        }

        private void Restyle()
        {
            HearthResources.ApplyFrom(_settings);
        }

        // ---------------------------------------------------------------- page / search view

        private void Show()
        {
            var query = (_search.Text ?? string.Empty).Trim();
            _nav.Children.Clear();
            foreach (var page in _pages)
            {
                var captured = page;
                var item = new Border { Classes = { "row" }, Padding = new Thickness(10, 7), CornerRadius = new CornerRadius(6), Cursor = new Cursor(StandardCursorType.Hand) };
                if (query.Length == 0 && page == _page) item.Classes.Add("selected");
                item.Child = HearthParts.Text(page, 13);
                item.PointerReleased += (s, e) =>
                {
                    _page = captured;
                    if (!string.IsNullOrEmpty(_search.Text)) _search.Text = string.Empty;
                    else Show();
                };
                _nav.Children.Add(item);
            }

            _body.Children.Clear();
            if (query.Length == 0)
            {
                _body.Children.Add(HearthParts.Text(_page, 19, "Section"));
                _body.Children.Add(Card(_rows.Where(r => r.Page == _page)));
            }
            else
            {
                var hits = _rows.Where(r => r.Label.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0
                                         || r.Page.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0).ToList();
                if (hits.Count == 0) _body.Children.Add(HearthParts.Text("Nothing found", 13, "TextSoft"));
                foreach (var group in hits.GroupBy(r => r.Page))
                {
                    _body.Children.Add(HearthParts.Text(group.Key, 15, "Section"));
                    _body.Children.Add(Card(group));
                }
            }
            _scroll.Offset = new Vector(0, 0);
        }

        private static Control Card(IEnumerable<Row> rows)
        {
            var card = new Border { Classes = { "card" }, Padding = new Thickness(0, 4) };
            var stack = new StackPanel();
            var first = true;
            foreach (var row in rows)
            {
                if (!first)
                {
                    var rule = new Border { Height = 1, Margin = new Thickness(14, 0) };
                    rule.Res(Border.BackgroundProperty, "Line");
                    stack.Children.Add(rule);
                }
                first = false;
                stack.Children.Add(row.Build());
            }
            card.Child = stack;
            return card;
        }

        // ---------------------------------------------------------------- row kinds

        private static Grid RowGrid()
        {
            return new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto"), Margin = new Thickness(14, 9), MinHeight = 26 };
        }

        private static Control Labelled(string label, Control right)
        {
            var g = RowGrid();
            g.Children.Add(HearthParts.Text(label, 13));
            if (right != null)
            {
                right.VerticalAlignment = VerticalAlignment.Center;
                Grid.SetColumn(right, 1);
                g.Children.Add(right);
            }
            return g;
        }

        private static Control Switch(string label, bool value, Action<bool> set)
        {
            var box = new CheckBox { Classes = { "switch" }, IsChecked = value };
            box.IsCheckedChanged += (s, e) => set(box.IsChecked == true);
            var row = Labelled(label, box);
            row.PointerReleased += (s, e) => { if (e.Source == row || e.Source is TextBlock) box.IsChecked = box.IsChecked != true; };
            return row;
        }

        private static Control Line(string label, string value)
        {
            return Labelled(label, HearthParts.Text(value, 13, "TextSoft"));
        }

        private static Control Action(string label, Action run, bool danger = false)
        {
            var g = RowGrid();
            var word = HearthParts.Word(label, run, danger);
            if (!danger) word.Classes.Add("link");
            word.HorizontalAlignment = HorizontalAlignment.Left;
            word.Padding = new Thickness(0, 2);
            g.Children.Add(word);
            return g;
        }

        private static Control Field(string label, string value, Action<string> set, int max)
        {
            var box = new TextBox { Text = value, Width = 280, MaxLength = max };
            box.TextChanged += (s, e) => set(box.Text ?? string.Empty);
            return Labelled(label, box);
        }

        /// <summary>A row of pills, the chosen one filled: Light · Dark · Black.</summary>
        private static Control Choice(string label, string[] options, string current, Action<string> set)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            var buttons = new List<Button>();
            foreach (var option in options)
            {
                var captured = option;
                Button b = null;
                b = HearthParts.Pill(option, () =>
                {
                    foreach (var other in buttons) other.Classes.Set("primary", other == b);
                    set(captured);
                });
                b.Classes.Set("primary", option == current);
                buttons.Add(b);
                row.Children.Add(b);
            }
            return Labelled(label, row);
        }

        private Control AccentRow()
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            var rings = new List<Border>();
            foreach (var accent in Accents)
            {
                var captured = accent;
                var colour = captured.Hex == null ? Color.FromUInt32(HearthPalette.LightTheme.Accent) : Color.Parse(captured.Hex);
                var dot = new Border { Width = 20, Height = 20, CornerRadius = new CornerRadius(10), Background = new SolidColorBrush(colour) };
                var ring = new Border { Width = 28, Height = 28, CornerRadius = new CornerRadius(14), BorderThickness = new Thickness(2), Child = dot, Cursor = new Cursor(StandardCursorType.Hand), Background = Brushes.Transparent };
                var chosen = string.Equals(_settings.Accent ?? string.Empty, captured.Hex ?? string.Empty, StringComparison.OrdinalIgnoreCase);
                ring.BorderBrush = chosen ? new SolidColorBrush(colour) : Brushes.Transparent;
                ToolTip.SetTip(ring, captured.Name);
                ring.PointerReleased += (s, e) =>
                {
                    _settings.Accent = captured.Hex;
                    foreach (var other in rings) other.BorderBrush = Brushes.Transparent;
                    ring.BorderBrush = new SolidColorBrush(colour);
                    Restyle();
                };
                rings.Add(ring);
                row.Children.Add(ring);
            }
            return Labelled("Accent colour", row);
        }

        private Control PictureRow()
        {
            var g = RowGrid();
            var left = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 12 };
            _picture = new FramedTile(64);
            var me = _account == null ? null : _account.Me;
            if (me != null)
            {
                _picture.SetName(string.IsNullOrWhiteSpace(me.DisplayName) ? me.Username : me.DisplayName);
                _picture.SetStatus(PresenceStatus.Online);
                if (!string.IsNullOrEmpty(me.Avatar)) _ = LoadPictureAsync(me.Avatar);
            }
            left.Children.Add(_picture);
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, VerticalAlignment = VerticalAlignment.Center };
            buttons.Children.Add(HearthParts.Pill("Change…", async () => await ChangePictureAsync()));
            buttons.Children.Add(HearthParts.Pill("Remove", async () => await RemovePictureAsync()));
            left.Children.Add(buttons);
            g.Children.Add(left);
            return g;
        }

        private async Task LoadPictureAsync(string path)
        {
            try { _picture.SetPicture(await AvatarCache.GetAsync(_account.Session.Api, path)); }
            catch (Exception ex) { Log.Write("options picture: " + ex.Message); }
        }

        private async Task ChangePictureAsync()
        {
            if (_account == null) return;
            var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
            {
                Title = "Choose a picture",
                AllowMultiple = false,
                FileTypeFilter = new[] { new FilePickerFileType("Pictures") { Patterns = new[] { "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp" } } },
            });
            var file = files.FirstOrDefault();
            if (file == null) return;
            try
            {
                var name = file.Name;
                var ext = Path.GetExtension(name).ToLowerInvariant();
                var mime = ext == ".png" ? "image/png" : ext == ".gif" ? "image/gif" : ext == ".webp" ? "image/webp" : "image/jpeg";
                HearthUser user;
                using (var stream = await file.OpenReadAsync()) user = await _account.Session.Api.UploadAvatarAsync(stream, name, mime);
                if (user != null && !string.IsNullOrEmpty(user.Avatar)) await LoadPictureAsync(user.Avatar);
                Saved?.Invoke(user);
            }
            catch (Exception ex)
            {
                await Dialogs.ConfirmAsync(this, "Picture", "Could not change your picture: " + ex.Message, "OK", false);
            }
        }

        private async Task RemovePictureAsync()
        {
            if (_account == null) return;
            try
            {
                var user = await _account.Session.Api.DeleteAvatarAsync();
                _picture.SetPicture(null);
                Saved?.Invoke(user);
            }
            catch (Exception ex)
            {
                Log.Write("remove picture: " + ex.Message);
            }
        }

        private Control FriendCodeRow()
        {
            var code = HearthParts.Text("…", 13, "TextSoft");
            var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            right.Children.Add(code);
            var renew = HearthParts.Word("New code", async () =>
            {
                try { var c = await _account.Session.Api.RegenerateFriendCodeAsync(); code.Text = c.Display ?? c.Code; }
                catch (Exception ex) { Log.Write("friend code: " + ex.Message); }
            });
            renew.Classes.Add("link");
            right.Children.Add(renew);
            if (_account != null)
            {
                _ = Task.Run(async () =>
                {
                    try
                    {
                        var c = await _account.Session.Api.GetFriendCodeAsync();
                        Avalonia.Threading.Dispatcher.UIThread.Post(() => code.Text = c == null ? string.Empty : c.Display ?? c.Code);
                    }
                    catch (Exception) { Avalonia.Threading.Dispatcher.UIThread.Post(() => code.Text = string.Empty); }
                });
            }
            return Labelled("Friend code", right);
        }

        private Control BlockedRow()
        {
            var stack = new StackPanel { Margin = new Thickness(14, 9) };
            stack.Children.Add(HearthParts.Text("Blocked people", 13));
            var list = new StackPanel { Margin = new Thickness(0, 6, 0, 0), Spacing = 2 };
            stack.Children.Add(list);
            if (_account != null) _ = FillBlockedAsync(list);
            return stack;
        }

        private async Task FillBlockedAsync(StackPanel list)
        {
            List<UserCard> blocked;
            try { blocked = await _account.Session.Api.GetBlocksAsync() ?? new List<UserCard>(); }
            catch (Exception) { blocked = new List<UserCard>(); }
            list.Children.Clear();
            if (blocked.Count == 0) list.Children.Add(HearthParts.Text("No one", 12.5, "TextSoft"));
            foreach (var person in blocked)
            {
                var captured = person;
                var row = new DockPanel();
                Button unblock = null;
                unblock = HearthParts.Word("Unblock", async () =>
                {
                    try { await _account.Session.Api.UnblockAsync(captured.Id); list.Children.Remove(row); }
                    catch (Exception ex) { Log.Write("unblock: " + ex.Message); }
                });
                unblock.Classes.Add("link");
                DockPanel.SetDock(unblock, Dock.Right);
                row.Children.Add(unblock);
                row.Children.Add(HearthParts.Text(MainWindow.Displayable(string.IsNullOrWhiteSpace(captured.DisplayName) ? captured.Username : captured.DisplayName), 12.5));
                list.Children.Add(row);
            }
        }

        private Control PasswordRow()
        {
            var stack = new StackPanel { Margin = new Thickness(14, 9), Spacing = 6 };
            stack.Children.Add(HearthParts.Text("Change password", 13));
            var current = new TextBox { PasswordChar = '•', Watermark = "Current password", Width = 280, HorizontalAlignment = HorizontalAlignment.Left };
            var next = new TextBox { PasswordChar = '•', Watermark = "New password", Width = 280, HorizontalAlignment = HorizontalAlignment.Left };
            var result = HearthParts.Text(string.Empty, 12, "TextSoft");
            var change = HearthParts.Pill("Change password", async () =>
            {
                if (string.IsNullOrEmpty(current.Text) || string.IsNullOrEmpty(next.Text)) return;
                try
                {
                    await _account.Session.Api.ChangePasswordAsync(current.Text, next.Text);
                    current.Text = next.Text = string.Empty;
                    result.Text = "Password changed";
                }
                catch (Exception ex) { result.Text = ex.Message; }
            });
            change.HorizontalAlignment = HorizontalAlignment.Left;
            stack.Children.Add(current);
            stack.Children.Add(next);
            var bottom = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
            bottom.Children.Add(change);
            bottom.Children.Add(result);
            stack.Children.Add(bottom);
            return stack;
        }

        // ---------------------------------------------------------------- saving the profile

        private bool _saving;

        private async Task SaveProfileAsync()
        {
            if (_saving || _account == null) return;
            var name = (_displayName ?? string.Empty).Trim();
            var message = (_message ?? string.Empty).Trim();
            if (name == _savedName.Trim() && message == _savedMessage.Trim()) { Saved?.Invoke(null); return; }
            _saving = true;
            try
            {
                var user = await _account.Session.Api.UpdateProfileAsync(displayName: name, statusMessage: message);
                _savedName = name;
                _savedMessage = message;
                Saved?.Invoke(user);
            }
            catch (Exception ex)
            {
                Log.Write("save profile: " + ex.Message);
            }
            finally
            {
                _saving = false;
            }
        }
    }
}
