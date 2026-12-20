using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One call, in the dark Hearth call design: title and "N connected · time" on top, an
    /// Encrypted pill, a tile per person, and a round dock at the bottom. Ringing, answering,
    /// joining and leaving go through Core's realtime call signalling like on Windows; sound
    /// and video run in the Hearth web page in the browser (the camera button opens it).
    /// </summary>
    public partial class CallWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _title;
        private readonly TextBlock _status;
        private readonly Border _statusDot;
        private readonly Grid _tiles = new Grid { Margin = new Thickness(14, 4, 14, 0) };
        private readonly StackPanel _dock = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 10 };
        private readonly DispatcherTimer _clock;
        private CallState _state;
        private bool _joined;
        private bool _ringing;
        private bool _ended;
        private bool _closing;
        private string _caller;

        public CallWindow() : this(null, null, null, false, null) { }

        public CallWindow(HearthAccount account, Room room, string title, bool incoming, string callerName)
        {
            InitializeComponent();
            _account = account;
            _room = room;
            _title = MainWindow.Displayable(string.IsNullOrWhiteSpace(title) ? "Call" : title);
            _caller = string.IsNullOrEmpty(callerName) ? "Someone" : MainWindow.Displayable(callerName);
            Title = _title + " - Call";

            // Header: title, connected line, Encrypted pill.
            var header = new Grid { ColumnDefinitions = new ColumnDefinitions("*,Auto"), Margin = new Thickness(18, 12, 18, 8) };
            var titles = new StackPanel { Spacing = 2 };
            titles.Children.Add(new TextBlock { Text = _title, FontSize = 19, FontWeight = FontWeight.SemiBold, Foreground = Brushes.White, TextTrimming = TextTrimming.CharacterEllipsis });
            var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 7 };
            _statusDot = new Border { Width = 9, Height = 9, CornerRadius = new CornerRadius(5), VerticalAlignment = VerticalAlignment.Center };
            _statusDot.Res(Border.BackgroundProperty, "Online");
            _status = new TextBlock { FontSize = 13, Foreground = new SolidColorBrush(Color.FromArgb(0xD0, 0xFF, 0xFF, 0xFF)) };
            line.Children.Add(_statusDot);
            line.Children.Add(_status);
            titles.Children.Add(line);
            header.Children.Add(titles);
            if (room != null && room.Encrypted)
            {
                var pill = new Border
                {
                    CornerRadius = new CornerRadius(13),
                    Padding = new Thickness(10, 4, 12, 4),
                    BorderThickness = new Thickness(1),
                    BorderBrush = new SolidColorBrush(Color.FromArgb(0x40, 0xFF, 0xFF, 0xFF)),
                    VerticalAlignment = VerticalAlignment.Top,
                };
                pill.Res(Border.BackgroundProperty, "CallGlass");
                var inner = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
                inner.Children.Add(WhiteGlyph(HearthParts.Glyphs.Lock, 13));
                inner.Children.Add(new TextBlock { Text = "Encrypted", FontSize = 12.5, Foreground = Brushes.White, VerticalAlignment = VerticalAlignment.Center });
                pill.Child = inner;
                Grid.SetColumn(pill, 1);
                header.Children.Add(pill);
            }

            // Dock: a rounded glass bar with round buttons and the red Leave pill.
            var dockBar = new Border
            {
                CornerRadius = new CornerRadius(34),
                Padding = new Thickness(10, 8),
                Margin = new Thickness(0, 10, 0, 14),
                HorizontalAlignment = HorizontalAlignment.Center,
                BorderThickness = new Thickness(1),
                BorderBrush = new SolidColorBrush(Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF)),
                Child = _dock,
            };
            dockBar.Res(Border.BackgroundProperty, "CallGlass");

            Root.RowDefinitions = new RowDefinitions("Auto,*,Auto");
            Grid.SetRow(_tiles, 1);
            Grid.SetRow(dockBar, 2);
            Root.Children.Add(header);
            Root.Children.Add(_tiles);
            Root.Children.Add(dockBar);

            _clock = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _clock.Tick += (s, e) => UpdateStatus();

            if (incoming)
            {
                _ringing = true;
            }
            else
            {
                _joined = true;
                Opened += (s, e) => OpenInBrowser();
            }
            KeyDown += (s, e) => { if (e.Key == Key.Escape && !_joined) Close(); };
            Closing += OnClosingWindow;
            Closed += (s, e) => _clock.Stop();
            _clock.Start();
            Rebuild();
        }

        // ---------------------------------------------------------------- pieces

        private static Avalonia.Controls.Shapes.Path WhiteGlyph(string data, double size)
        {
            return new Avalonia.Controls.Shapes.Path { Data = Geometry.Parse(data), Width = size, Height = size, Stretch = Stretch.Uniform, Fill = Brushes.White, VerticalAlignment = VerticalAlignment.Center };
        }

        /// <summary>A round dock button (46px) with a white glyph; blue when on.</summary>
        private Button Round(string glyph, string tip, Action onClick, bool on = false)
        {
            var face = new Border { Width = 46, Height = 46, CornerRadius = new CornerRadius(23), Child = WhiteGlyph(glyph, 20) };
            face.Res(Border.BackgroundProperty, on ? "Accent" : "CallButton");
            var b = new Button { Content = face, Padding = new Thickness(0), Background = Brushes.Transparent, BorderThickness = new Thickness(0), Cursor = new Cursor(StandardCursorType.Hand) };
            b.Template = new FuncControlTemplate<Button>((btn, scope) => new ContentPresenter { Name = "PART_ContentPresenter", [!ContentPresenter.ContentProperty] = btn[!Button.ContentProperty] });
            b.PointerEntered += (s, e) => { if (!on) face.Res(Border.BackgroundProperty, "CallButton.Hover"); };
            b.PointerExited += (s, e) => { if (!on) face.Res(Border.BackgroundProperty, "CallButton"); };
            ToolTip.SetTip(b, tip);
            b.Click += (s, e) => onClick();
            return b;
        }

        /// <summary>A wide pill in the dock: red Leave / Decline, green Answer, plain Close.</summary>
        private Button DockPill(string text, string glyph, string colour, Action onClick)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, HorizontalAlignment = HorizontalAlignment.Center };
            if (glyph != null) row.Children.Add(WhiteGlyph(glyph, 20));
            row.Children.Add(new TextBlock { Text = text, FontSize = 15, FontWeight = FontWeight.SemiBold, Foreground = Brushes.White, VerticalAlignment = VerticalAlignment.Center });
            var face = new Border { Height = 46, MinWidth = 120, CornerRadius = new CornerRadius(23), Padding = new Thickness(20, 0), Child = row };
            // The call window is always dark, so its red and green stay the same in every theme.
            if (colour == "Danger") face.Background = new SolidColorBrush(Color.Parse("#D9473B"));
            else if (colour == "Online") face.Background = new SolidColorBrush(Color.Parse("#2E9E4F"));
            else face.Res(Border.BackgroundProperty, colour);
            var b = new Button { Content = face, Padding = new Thickness(0), Background = Brushes.Transparent, BorderThickness = new Thickness(0), Cursor = new Cursor(StandardCursorType.Hand) };
            b.Template = new FuncControlTemplate<Button>((btn, scope) => new ContentPresenter { Name = "PART_ContentPresenter", [!ContentPresenter.ContentProperty] = btn[!Button.ContentProperty] });
            b.Click += (s, e) => onClick();
            return b;
        }

        private Control Divider()
        {
            return new Border { Width = 1, Height = 30, Margin = new Thickness(4, 0), VerticalAlignment = VerticalAlignment.Center, Background = new SolidColorBrush(Color.FromArgb(0x40, 0xFF, 0xFF, 0xFF)) };
        }

        private Control Tile(string id, string name, string avatar, bool mine)
        {
            var card = new Border { CornerRadius = new CornerRadius(12), Margin = new Thickness(5), ClipToBounds = true };
            card.Res(Border.BackgroundProperty, "CallTile");
            var grid = new Grid();
            var picture = new FramedTile(Math.Min(96, 72));
            picture.HorizontalAlignment = HorizontalAlignment.Center;
            picture.VerticalAlignment = VerticalAlignment.Center;
            picture.SetName(name);
            picture.SetStatus(PresenceStatus.Online);
            if (!string.IsNullOrEmpty(avatar) && _account != null) _ = LoadPictureAsync(picture, avatar);
            grid.Children.Add(picture);

            var label = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            CallDeviceState device = null;
            if (_state != null && _state.States != null) _state.States.TryGetValue(id, out device);
            if (device != null && !device.Mic)
            {
                var off = new Avalonia.Controls.Shapes.Path { Data = Geometry.Parse(HearthParts.Glyphs.MicOff), Width = 14, Height = 14, Stretch = Stretch.Uniform, VerticalAlignment = VerticalAlignment.Center };
                off.Res(Avalonia.Controls.Shapes.Path.FillProperty, "Danger");
                label.Children.Add(off);
            }
            label.Children.Add(new TextBlock { Text = mine ? "You" : name, FontSize = 13.5, Foreground = Brushes.White, VerticalAlignment = VerticalAlignment.Center });
            var pill = new Border
            {
                CornerRadius = new CornerRadius(13),
                Padding = new Thickness(10, 4),
                Margin = new Thickness(10),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Bottom,
                Child = label,
            };
            pill.Res(Border.BackgroundProperty, "CallGlass");
            grid.Children.Add(pill);
            card.Child = grid;
            return card;
        }

        private async Task LoadPictureAsync(FramedTile tile, string path)
        {
            try { tile.SetPicture(await AvatarCache.GetAsync(_account.Session.Api, path)); }
            catch (Exception ex) { Log.Write("call avatar " + path + ": " + ex.Message); }
        }

        // ---------------------------------------------------------------- state

        private List<string> People()
        {
            var ids = new List<string>();
            if (_state != null && _state.Participants != null) ids.AddRange(_state.Participants);
            var me = _account != null && _account.Me != null ? _account.Me.Id : null;
            if (ids.Count(i => i != me) == 0 && !_ended && _room != null && _room.Members != null)
            {
                // Before anyone else is connected, show who is being called.
                ids.AddRange(_room.Members.Where(m => m != null && m.Id != me).Select(m => m.Id).Take(4));
            }
            if (_joined && me != null && !ids.Contains(me)) ids.Add(me);
            // Others first, yourself last.
            return ids.Distinct().OrderBy(i => i == me ? 1 : 0).ToList();
        }

        private void Rebuild()
        {
            var me = _account != null && _account.Me != null ? _account.Me.Id : null;
            var members = (_room != null ? _room.Members : null) ?? new List<RoomMember>();
            var people = People();

            _tiles.Children.Clear();
            _tiles.RowDefinitions.Clear();
            _tiles.ColumnDefinitions.Clear();
            var tiles = new List<Control>();
            foreach (var id in people)
            {
                var member = members.FirstOrDefault(m => m != null && m.Id == id);
                string name, avatar;
                if (id == me && _account.Me != null)
                {
                    name = string.IsNullOrWhiteSpace(_account.Me.DisplayName) ? _account.Me.Username : _account.Me.DisplayName;
                    avatar = _account.Me.Avatar;
                }
                else
                {
                    name = member == null ? id : (string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
                    avatar = member != null ? member.Avatar : null;
                }
                tiles.Add(Tile(id, MainWindow.Displayable(name), avatar, id == me));
            }

            var n = tiles.Count;
            if (n == 3)
            {
                // One big tile and two stacked, like the mockup.
                _tiles.ColumnDefinitions = new ColumnDefinitions("3*,2*");
                _tiles.RowDefinitions = new RowDefinitions("*,*");
                Grid.SetRowSpan(tiles[0], 2);
                Grid.SetColumn(tiles[1], 1);
                Grid.SetColumn(tiles[2], 1);
                Grid.SetRow(tiles[2], 1);
            }
            else if (n > 0)
            {
                var cols = n <= 2 ? n : (int)Math.Ceiling(Math.Sqrt(n));
                var rows = (int)Math.Ceiling(n / (double)cols);
                for (var c = 0; c < cols; c++) _tiles.ColumnDefinitions.Add(new ColumnDefinition(GridLength.Star));
                for (var r = 0; r < rows; r++) _tiles.RowDefinitions.Add(new RowDefinition(GridLength.Star));
                for (var i = 0; i < n; i++)
                {
                    Grid.SetColumn(tiles[i], i % cols);
                    Grid.SetRow(tiles[i], i / cols);
                }
            }
            foreach (var t in tiles) _tiles.Children.Add(t);

            _dock.Children.Clear();
            if (_ended)
            {
                _dock.Children.Add(DockPill("Close", null, "CallButton", Close));
            }
            else if (_ringing)
            {
                _dock.Children.Add(DockPill("Answer", HearthParts.Glyphs.Phone, "Online", async () => await AnswerAsync()));
                _dock.Children.Add(DockPill("Decline", HearthParts.Glyphs.HangUp, "Danger", async () => await DeclineAsync()));
            }
            else
            {
                _dock.Children.Add(Round(HearthParts.Glyphs.Camera, "Sound and video", OpenInBrowser));
                _dock.Children.Add(Divider());
                _dock.Children.Add(DockPill("Leave", HearthParts.Glyphs.HangUp, "Danger", Close));
            }
            UpdateStatus();
        }

        private void UpdateStatus()
        {
            if (_ended) { _status.Text = "The call has ended"; _statusDot.IsVisible = false; return; }
            if (_ringing) { _status.Text = _caller + " is calling"; _statusDot.IsVisible = false; return; }
            var count = _state != null && _state.Participants != null ? _state.Participants.Count : 0;
            _statusDot.IsVisible = count > 1;
            if (count <= 1) { _status.Text = "Ringing…"; return; }
            var text = count + " connected";
            if (_state.StartedAt > 0)
            {
                var span = DateTimeOffset.UtcNow - DateTimeOffset.FromUnixTimeMilliseconds(_state.StartedAt);
                if (span < TimeSpan.Zero) span = TimeSpan.Zero;
                text += " · " + (span.TotalHours >= 1 ? span.ToString(@"h\:mm\:ss") : span.ToString(@"mm\:ss"));
            }
            _status.Text = text;
        }

        private async Task AnswerAsync()
        {
            try { await _account.Session.Realtime.CallAcceptAsync(_room.Id); }
            catch (Exception ex) { _status.Text = "Could not answer: " + ex.Message; return; }
            _ringing = false;
            _joined = true;
            Rebuild();
            OpenInBrowser();
        }

        private async Task DeclineAsync()
        {
            try { await _account.Session.Realtime.CallDeclineAsync(_room.Id); } catch (Exception) { }
            _ringing = false;
            Close();
        }

        private void OpenInBrowser()
        {
            if (_account == null || _room == null) return;
            MainWindow.Open(_account.Session.Api.BaseUri.ToString().TrimEnd('/') + "/?room=" + Uri.EscapeDataString(_room.Id));
        }

        public void ApplyState(CallState state)
        {
            if (state == null || _room == null || state.RoomId != _room.Id) return;
            _state = state;
            Rebuild();
        }

        public void NotifyEnded()
        {
            _ended = true;
            _joined = false;
            _ringing = false;
            Rebuild();
        }

        private void OnClosingWindow(object sender, WindowClosingEventArgs e)
        {
            if (_closing) return;
            _closing = true;
            if (_joined && _account != null)
            {
                try { _ = _account.Session.Realtime.CallLeaveAsync(_room.Id); } catch (Exception ex) { Log.Write("leave call: " + ex.Message); }
            }
        }
    }
}
