using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One call. Native chrome around a LiveKit media surface on Windows 10+
    /// (camera preview, tiles/focus, per-participant mute, full screen). Windows 7
    /// falls back to the legacy G.711 bridge or a browser hand-off.
    /// </summary>
    public partial class CallWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _title;
        private readonly bool _incoming;
        private readonly string _callerName;

        private CallMediaView _media;
        private LegacyCallClient _bridge;
        private CallAudio _audio;
        private readonly HashSet<string> _muted = new HashSet<string>(StringComparer.Ordinal);
        private bool _joined;
        private bool _cameraOn = true;
        private bool _micOn = true;
        private bool _focusLayout;
        private bool _fullscreen;
        private bool _closing;
        private WindowState _beforeFullscreen;
        private WindowStyle _styleBeforeFullscreen;
        private bool _mediaJoined;
        private bool _leftCleanly;
        private bool _rejoining;
        private int _rejoinAttempts;
        private System.Windows.Threading.DispatcherTimer _stateTimer;
        private Action<int> _onRealtimeReopened;
        private readonly System.Windows.Threading.DispatcherTimer _clock;
        private DateTime? _since;
        private string _focusId;
        private List<Tuple<string, string>> _people = new List<Tuple<string, string>>();

        public CallWindow(HearthAccount account, Room room, string title, bool incoming, string callerName)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (room == null) throw new ArgumentNullException("room");

            InitializeComponent();
            _account = account;
            _room = room;
            _title = string.IsNullOrWhiteSpace(title) ? "Call" : title;
            _incoming = incoming;
            _callerName = callerName ?? string.Empty;

            Title = _title + " - Call";
            CallTitle.Text = _title;
            EncryptedPill.Visibility = room.Encrypted ? Visibility.Visible : Visibility.Collapsed;
            G(LockGlyph, Hearth.HearthParts.Glyphs.Lock);
            G(JoinGlyph, Hearth.HearthParts.Glyphs.Phone);
            G(AnswerGlyph, Hearth.HearthParts.Glyphs.Phone);
            G(DeclineGlyph, Hearth.HearthParts.Glyphs.HangUp);
            G(LeaveGlyph, Hearth.HearthParts.Glyphs.HangUp);
            G(PeopleGlyph, Hearth.HearthParts.Glyphs.Group);
            G(FullscreenGlyph, Hearth.HearthParts.Glyphs.Fullscreen);
            ShowToggles();
            _clock = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _clock.Tick += (s, e) => { if (_mediaJoined && !_closing && CallStatus.Text != "Reconnecting...") ShowCallStatus(); };
            Closed += (s, e) => _clock.Stop();

            if (incoming)
            {
                CallStatus.Text = (_callerName.Length > 0 ? _callerName : "Someone") + " is calling";
                PreJoinPanel.Visibility = Visibility.Collapsed;
                RingPanel.Visibility = Visibility.Visible;
            }
            else
            {
                CallStatus.Text = "Calling…";
            }

            Loaded += OnLoaded;
            Closing += OnWindowClosing;
        }

        /// <summary>
        /// Closing with the window's X: leave the media room properly first (bounded), then close. A
        /// WebView torn down mid-call leaves a ghost in LiveKit for up to 20 s, which is what used to
        /// make an immediate rejoin from the same PC fail.
        /// </summary>
        private async void OnWindowClosing(object sender, System.ComponentModel.CancelEventArgs e)
        {
            if (_leftCleanly) return;
            e.Cancel = true;
            if (_closing) return;
            _closing = true;
            // Close() throws while this event is still running, which it is when the work below finishes at once.
            await System.Windows.Threading.Dispatcher.Yield();
            await CleanupAsync().ConfigureAwait(true);
            _leftCleanly = true;
            Close();
        }

        public Room Room { get { return _room; } }

        private async void OnLoaded(object sender, RoutedEventArgs e)
        {
            if (CallMediaView.IsSupported)
            {
                var media = new CallMediaView();
                media.PreviewStateChanged += ok => Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (!_joined && _incoming) CallStatus.Text = (_callerName.Length > 0 ? _callerName : "Someone") + " is calling";
                }));
                media.Joined += identity => Dispatcher.BeginInvoke(new Action(OnMediaJoined));
                media.LeftWithReason += reason => Dispatcher.BeginInvoke(new Action(() =>
                {
                    // Our own Leave already closes the window; anything else is the call ending under us.
                    if (reason != "left" && !_closing) NotifyEnded();
                }));
                media.ParticipantsChanged += OnParticipants;
                media.Failed += message => Dispatcher.BeginInvoke(new Action(() =>
                {
                    AudioHint.Text = message;
                }));
                media.LocalChanged += local => Dispatcher.BeginInvoke(new Action(() => OnLocalMedia(local)));
                media.ConnectionChanged += state => Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (!_mediaJoined || _closing) return;
                    if (state == "reconnecting") CallStatus.Text = "Reconnecting...";
                    else if (state == "reconnected" || state == "connected") { ShowCallStatus(); AudioHint.Text = string.Empty; }
                }));
                media.RejoinNeeded += reason => Dispatcher.BeginInvoke(new Action(() => { var _ = RejoinAsync(reason); }));
                media.Crashed += () => Dispatcher.BeginInvoke(new Action(() => { if (_mediaJoined) { var _ = RejoinAsync("page reloaded"); } }));
                media.Replaced += () => Dispatcher.BeginInvoke(new Action(() =>
                {
                    CallStatus.Text = "You joined this call from another window.";
                    _mediaJoined = false;
                    NotifyEnded();
                }));

                var started = await media.StartAsync(MediaHost).ConfigureAwait(true);
                if (started)
                {
                    _media = media;
                    await media.PreviewAsync().ConfigureAwait(true);
                    // One Call button: an outgoing call goes straight in, camera on.
                    if (!_incoming) OnJoin(this, new RoutedEventArgs());
                    return;
                }
                media.Dispose();
            }

            // Windows 7 or no WebView2.
            MediaBorder.Visibility = Visibility.Collapsed;
            ParticipantsBorder.Visibility = Visibility.Visible;
            if (!_incoming) await JoinAsync().ConfigureAwait(true);
        }

        // ---------------------------------------------------------------- media (Win10+)

        private async System.Threading.Tasks.Task JoinMediaAsync()
        {
            if (_media == null) return;

            var token = await _account.Session.Api.GetCallTokenAsync(_room.Id, DeviceId()).ConfigureAwait(true);
            if (token == null || string.IsNullOrEmpty(token.Token))
            {
                AudioHint.Text = "The server did not return call credentials.";
                return;
            }

            await _media.JoinAsync(token.Url, token.Token, _micOn, _cameraOn).ConfigureAwait(true);
        }

        /// <summary>
        /// The device name used for media. It must be the same one the realtime socket uses
        /// (`?device=`), because the server matches the two to know who is in the call; a mismatch
        /// made the server treat every Windows caller as a ghost and drop them from the call's list.
        /// </summary>
        private string DeviceId()
        {
            var id = _account.Session.DeviceId;
            return string.IsNullOrEmpty(id) ? "wlm" : id.Length > 64 ? id.Substring(0, 64) : id;
        }

        /// <summary>Others in the call, from the media room; -1 until the page has reported.</summary>
        private int _others = -1;

        /// <summary>"In call" only once someone else is really in it: until then the call is still waiting for an answer.</summary>
        private void ShowCallStatus()
        {
            if (_others > 0)
            {
                if (_since == null) _since = DateTime.UtcNow;
                var t = DateTime.UtcNow - _since.Value;
                var clock = t.TotalHours >= 1 ? t.ToString(@"h\:mm\:ss") : t.ToString(@"m\:ss");
                CallStatus.Text = (_others + 1) + " connected · " + clock;
            }
            else CallStatus.Text = _incoming ? "Connecting…" : "Calling…";
        }

        private void OnMediaJoined()
        {
            var first = !_mediaJoined;
            _mediaJoined = true;
            _joined = true;
            _rejoining = false;
            _rejoinAttempts = 0;
            ShowCallStatus();
            _clock.Start();
            AudioHint.Text = string.Empty;
            // Seat this device in the server's call list (the media room is where it really is).
            try { var _ = _account.Session.Realtime.CallJoinAsync(_room.Id); } catch (Exception) { }
            SendCallState();
            if (first) StartStateReports();
        }

        private void OnLocalMedia(CallMediaView.LocalMedia local)
        {
            if (local == null) return;
            // Buttons say what is really happening, not what was last clicked.
            _micOn = local.Mic;
            _cameraOn = local.Cam;
            ShowToggles();
            if (_mediaJoined && local.Mic && !local.MicLive) AudioHint.Text = "Your microphone stopped; reconnecting it...";
            else if (AudioHint.Text.StartsWith("Your microphone stopped", StringComparison.Ordinal)) AudioHint.Text = string.Empty;
            SendCallState();
        }

        private void SendCallState()
        {
            if (!_mediaJoined || _closing) return;
            try { var _ = _account.Session.Realtime.CallStateAsync(_room.Id, _micOn, _cameraOn); } catch (Exception) { }
        }

        /// <summary>Every 10 s, and at once after the realtime socket comes back: tell the server we are still here.</summary>
        private void StartStateReports()
        {
            _stateTimer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(10) };
            _stateTimer.Tick += (s, e) => SendCallState();
            _stateTimer.Start();
            _onRealtimeReopened = attempts => Dispatcher.BeginInvoke(new Action(() =>
            {
                if (!_mediaJoined || _closing) return;
                try { var _ = _account.Session.Realtime.CallJoinAsync(_room.Id); } catch (Exception) { }
                SendCallState();
            }));
            _account.Session.Realtime.Reopened += _onRealtimeReopened;
        }

        /// <summary>
        /// The page could not resume its media connection: get a fresh token and join again, with a
        /// growing pause, for as long as the window is open. The call only ends when someone leaves
        /// or the server ends it.
        /// </summary>
        private async System.Threading.Tasks.Task RejoinAsync(string reason)
        {
            if (_media == null || _closing || _rejoining) return;
            _rejoining = true;
            try
            {
                while (_media != null && !_closing)
                {
                    _rejoinAttempts++;
                    CallStatus.Text = "Reconnecting...";
                    var wait = Math.Min(15000, 1000 * (1 << Math.Min(_rejoinAttempts - 1, 4)));
                    if (_rejoinAttempts > 1) await System.Threading.Tasks.Task.Delay(wait).ConfigureAwait(true);
                    if (_media == null || _closing) return;
                    try
                    {
                        var token = await _account.Session.Api.GetCallTokenAsync(_room.Id, DeviceId()).ConfigureAwait(true);
                        if (token != null && !string.IsNullOrEmpty(token.Token))
                        {
                            await _media.JoinAsync(token.Url, token.Token, _micOn, _cameraOn).ConfigureAwait(true);
                            return; // the page reports joined (or asks again)
                        }
                    }
                    catch (Exception ex)
                    {
                        AudioHint.Text = "Reconnecting the call (" + ex.Message + ")";
                    }
                }
            }
            finally
            {
                _rejoining = false;
            }
        }

        private void OnParticipants(IReadOnlyList<CallMediaView.Participant> list)
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (list == null) return;

                var others = list.Where(p => p != null && p.Id != null && !p.Id.StartsWith("preview", StringComparison.Ordinal)).ToList();
                var self = others.FirstOrDefault(p => p.IsLocal) ??
                           others.FirstOrDefault(p => p.Id.EndsWith(":" + DeviceId(), StringComparison.OrdinalIgnoreCase));
                var othersOnly = others.Where(p => p != self).ToList();

                _people = othersOnly.Select(p => Tuple.Create(p.Id, p.Name)).ToList();
                if (_focusId != null && !_people.Any(p => p.Item1 == _focusId)) _focusId = null;

                _others = othersOnly.Count;
                if (_media != null && _mediaJoined && CallStatus.Text != "Reconnecting...") ShowCallStatus();
            }));
        }

        // ---------------------------------------------------------------- buttons

        private async void OnJoin(object sender, RoutedEventArgs e)
        {
            PreJoinPanel.IsEnabled = false;
            try
            {
                await _account.Session.Realtime.CallStartAsync(_room.Id).ConfigureAwait(true);
                if (_media != null) await JoinMediaAsync().ConfigureAwait(true);
                else await JoinAsync().ConfigureAwait(true);
                if (!_mediaJoined) CallStatus.Text = "Calling...";

                PreJoinPanel.Visibility = Visibility.Collapsed;
                InCallPanel.Visibility = Visibility.Visible;
                _joined = true;
            }
            catch (Exception ex)
            {
                CallStatus.Text = "Could not join the call: " + ex.Message;
                PreJoinPanel.IsEnabled = true;
            }
        }

        private async void OnAccept(object sender, RoutedEventArgs e)
        {
            RingPanel.Visibility = Visibility.Collapsed;
            InCallPanel.Visibility = Visibility.Visible;
            try
            {
                await _account.Session.Realtime.CallAcceptAsync(_room.Id).ConfigureAwait(true);
                if (_media != null) await JoinMediaAsync().ConfigureAwait(true);
                else await JoinAsync().ConfigureAwait(true);
                if (!_mediaJoined) CallStatus.Text = "Connecting...";
            }
            catch (Exception ex)
            {
                CallStatus.Text = "Could not answer: " + ex.Message;
            }
        }

        private async void OnDecline(object sender, RoutedEventArgs e)
        {
            try { await _account.Session.Realtime.CallDeclineAsync(_room.Id).ConfigureAwait(true); }
            catch (Exception) { }
            Close();
        }

        private async void OnCamera(object sender, RoutedEventArgs e)
        {
            _cameraOn = !_cameraOn;
            ShowToggles();
            // The page answers with what really happened (a camera can be missing or busy).
            if (_media != null) await _media.SetCameraAsync(_cameraOn).ConfigureAwait(true);
        }

        private async void OnMic(object sender, RoutedEventArgs e)
        {
            _micOn = !_micOn;
            ShowToggles();
            if (_media != null) await _media.SetMicAsync(_micOn).ConfigureAwait(true);
            SendCallState();
        }

        private async void OnLayout(object sender, RoutedEventArgs e)
        {
            _focusLayout = !_focusLayout;
            if (_focusLayout && _focusId == null && _people.Count > 0) _focusId = _people[0].Item1;
            ShowToggles();
            if (_media != null) await _media.SetLayoutAsync(_focusLayout ? "focus" : "tile", _focusLayout ? _focusId : null).ConfigureAwait(true);
        }

        /// <summary>The People button: per person, show them large or mute them for me.</summary>
        private void OnPeople(object sender, RoutedEventArgs e)
        {
            var menu = new ContextMenu { PlacementTarget = PeopleButton, Placement = System.Windows.Controls.Primitives.PlacementMode.Top };
            if (_people.Count == 0) menu.Items.Add(new MenuItem { Header = "Nobody else yet", IsEnabled = false });
            foreach (var person in _people)
            {
                var id = person.Item1;
                var item = new MenuItem { Header = person.Item2 };
                item.Items.Add(Hearth.HearthParts.Item("Show large", async () =>
                {
                    _focusId = id;
                    _focusLayout = true;
                    ShowToggles();
                    if (_media != null) await _media.SetLayoutAsync("focus", id).ConfigureAwait(true);
                }));
                var muted = _muted.Contains(id);
                item.Items.Add(Hearth.HearthParts.Item(muted ? "Unmute for me" : "Mute for me", async () =>
                {
                    if (muted) _muted.Remove(id); else _muted.Add(id);
                    if (_media != null) await _media.SetMutedAsync(id, !muted).ConfigureAwait(true);
                }));
                menu.Items.Add(item);
            }
            menu.IsOpen = true;
        }

        private static void G(System.Windows.Shapes.Path path, string data)
        {
            path.Data = System.Windows.Media.Geometry.Parse(data);
        }

        /// <summary>Dock buttons say what is really happening: glyph and fill follow the state.</summary>
        private void ShowToggles()
        {
            G(CameraGlyph, _cameraOn ? Hearth.HearthParts.Glyphs.Camera : Hearth.HearthParts.Glyphs.CameraOff);
            G(MicGlyph, _micOn ? Hearth.HearthParts.Glyphs.Mic : Hearth.HearthParts.Glyphs.MicOff);
            G(LayoutGlyph, _focusLayout ? Hearth.HearthParts.Glyphs.Focus : Hearth.HearthParts.Glyphs.Grid);
            CameraButton.Tag = _cameraOn ? "on" : null;
            MicButton.Tag = _micOn ? "on" : null;
            CameraButton.ToolTip = _cameraOn ? "Turn camera off" : "Turn camera on";
            MicButton.ToolTip = _micOn ? "Mute microphone" : "Unmute microphone";
            LayoutButton.ToolTip = _focusLayout ? "Show everyone" : "Show one person large";
            FullscreenButton.ToolTip = _fullscreen ? "Leave full screen" : "Full screen";
        }

        private void OnFullscreen(object sender, RoutedEventArgs e)
        {
            _fullscreen = !_fullscreen;
            if (_fullscreen)
            {
                _beforeFullscreen = WindowState;
                _styleBeforeFullscreen = WindowStyle;
                WindowStyle = WindowStyle.None;
                WindowState = WindowState.Maximized;
                ShowToggles();
            }
            else
            {
                WindowStyle = _styleBeforeFullscreen;
                WindowState = _beforeFullscreen;
                ShowToggles();
            }
        }

        private void OnHangUp(object sender, RoutedEventArgs e)
        {
            Close(); // OnWindowClosing leaves properly first
        }

        /// <summary>
        /// Leave in the right order without blocking the UI thread: tell the server, then let the page
        /// disconnect from LiveKit and wait (bounded) for it, then tear the WebView down. The old code
        /// waited with Task.Wait on the UI thread, which deadlocked against WebView2 until it timed out,
        /// so the page never left and the next join from this PC collided with its ghost.
        /// </summary>
        private async System.Threading.Tasks.Task CleanupAsync()
        {
            try { _stateTimer?.Stop(); } catch (Exception) { }
            _stateTimer = null;
            if (_onRealtimeReopened != null)
            {
                try { _account.Session.Realtime.Reopened -= _onRealtimeReopened; } catch (Exception) { }
                _onRealtimeReopened = null;
            }
            try
            {
                if (_joined)
                {
                    var leave = _account.Session.Realtime.CallLeaveAsync(_room.Id);
                    await System.Threading.Tasks.Task.WhenAny(leave, System.Threading.Tasks.Task.Delay(800)).ConfigureAwait(true);
                }
            }
            catch (Exception) { }
            try { if (_media != null) await _media.LeaveAsync(2000).ConfigureAwait(true); } catch (Exception) { }
            Cleanup();
        }

        private void Cleanup()
        {
            _mediaJoined = false;
            try { _stateTimer?.Stop(); } catch (Exception) { }
            _stateTimer = null;
            try { _media?.Dispose(); } catch (Exception) { }
            _media = null;
            try { _bridge?.Dispose(); } catch (Exception) { }
            _bridge = null;
            try { _audio?.Dispose(); } catch (Exception) { }
            _audio = null;
            _joined = false;
        }

        /// <summary>The ring stopped (answered elsewhere, timed out, or the caller gave up) before this window answered.</summary>
        public void NotifyRingStopped()
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (_joined || RingPanel.Visibility != Visibility.Visible) return;
                RingPanel.Visibility = Visibility.Collapsed;
                CallStatus.Text = "Missed call" + (_callerName.Length > 0 ? " from " + _callerName : string.Empty) + ".";
                var timer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(4) };
                timer.Tick += (s, e) => { timer.Stop(); if (!_joined) Close(); };
                timer.Start();
            }));
        }

        /// <summary>Someone declined. In a one-to-one call that ends the attempt; in a group the others may still answer.</summary>
        public void NotifyDeclined(string userId)
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (!_room.IsDirect || userId == null) return;
                var me = _account.Session.Api.Me;
                if (me != null && me.Id == userId) return;
                var others = (_room.Members ?? new List<RoomMember>()).Count(m => m != null && (me == null || m.Id != me.Id));
                if (others > 1) return;
                CallStatus.Text = "The call was declined.";
                var timer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(2) };
                timer.Tick += (s, e) => { timer.Stop(); Close(); };
                timer.Start();
            }));
        }

        public void NotifyEnded()
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (CallStatus.Text != "You joined this call from another window.") CallStatus.Text = "Call ended.";
                var timer = new System.Windows.Threading.DispatcherTimer { Interval = TimeSpan.FromSeconds(1.2) };
                timer.Tick += (s, e) => { timer.Stop(); Close(); };
                timer.Start();
            }));
        }

        // ---------------------------------------------------------------- Windows 7 fallback

        private async System.Threading.Tasks.Task JoinAsync()
        {
            try
            {
                await _account.Session.Realtime.CallJoinAsync(_room.Id).ConfigureAwait(true);
                _joined = true;
                InCallPanel.Visibility = Visibility.Visible;
                PreJoinPanel.Visibility = Visibility.Collapsed;

                _bridge = new LegacyCallClient(_account.Session.Api.BaseUri,
                    () => _account.Session.Api.SessionCookieValue, "wlm");
                _audio = new CallAudio();
                if (_audio.Start()) _audio.PcmCaptured += pcm => { if (_bridge != null) _ = _bridge.SendAudioAsync(G711.EncodePcm(pcm)); };

                var hello = await _bridge.ConnectAsync(_room.Id).ConfigureAwait(true);
                if (!hello.Ok)
                {
                    CallStatus.Text = "Joined without sound";
                    OfferBrowserAudio(hello.Error);
                }
                else
                {
                    _bridge.AudioReceived += mulaw => _audio?.PlayMulaw(mulaw);
                    CallStatus.Text = "In call";
                }
            }
            catch (Exception ex)
            {
                CallStatus.Text = "Joined without sound";
                OfferBrowserAudio(ex.Message);
            }
        }

        private void OfferBrowserAudio(string reason)
        {
            // Only Windows 7/8 truly lack the built-in call engine; on 10 and 11 it failed for another reason
            // (no WebView2 runtime, or the server's call service is unreachable), so say that instead.
            var oldWindows = Environment.OSVersion.Version.Major < 10;
            AudioHint.Text = (oldWindows
                                 ? "Calls with sound are not available on this Windows version ("
                                 : "Sound and video could not start in this window (")
                             + reason + ").";
            var open = new System.Windows.Documents.Hyperlink(
                new System.Windows.Documents.Run("Open the call in your browser")) { Foreground = new SolidColorBrush(Color.FromRgb(0x9F, 0xD3, 0xF2)) };
            open.RequestNavigate += (s, e) =>
            {
                try
                {
                    System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(BrowserCallUri())
                    {
                        UseShellExecute = true,
                    });
                }
                catch (Exception) { }
                e.Handled = true;
            };
            var text = new TextBlock { FontSize = 12.5, Margin = new Thickness(0, 4, 0, 0) };
            text.Inlines.Add(open);
            ((Panel)AudioHint.Parent).Children.Insert(((Panel)AudioHint.Parent).Children.IndexOf(AudioHint) + 1, text);
        }

        private async void LoadTile(Hearth.FramedTile tile, string path)
        {
            try { tile.SetPicture(await AvatarCache.GetAsync(_account.Session.Api, path)); }
            catch (Exception) { }
        }

        private string BrowserCallUri()
        {
            return _account.Session.Api.BaseUri.ToString().TrimEnd('/') + "/?room=" +
                   Uri.EscapeDataString(_room.Id);
        }

        /// <summary>Server call-state frames keep the Win7 participant list current.</summary>
        public void ApplyState(CallState state)
        {
            if (state == null || state.RoomId != _room.Id) return;

            Dispatcher.BeginInvoke(new Action(() =>
            {
                Participants.Children.Clear();
                var members = _room.Members ?? new List<RoomMember>();
                foreach (var id in state.Participants ?? new List<string>())
                {
                    var member = members.FirstOrDefault(m => m != null && m.Id == id);
                    var name = member == null
                        ? id
                        : (string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
                    // Same tile as Linux: a dark card with the framed picture and a name pill.
                    var tile = new Hearth.FramedTile(72);
                    tile.SetName(name);
                    var avatar = member != null ? member.Avatar : (_account.Me != null && _account.Me.Id == id ? _account.Me.Avatar : null);
                    if (!string.IsNullOrEmpty(avatar)) LoadTile(tile, avatar);
                    var pill = new Border { CornerRadius = new CornerRadius(10), Padding = new Thickness(9, 2, 9, 3), Margin = new Thickness(0, 10, 0, 0), HorizontalAlignment = HorizontalAlignment.Center,
                        Child = new TextBlock { Text = name, Foreground = Brushes.White, FontSize = 12.5 } };
                    pill.SetResourceReference(Border.BackgroundProperty, "H.CallGlass");
                    var stack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
                    stack.Children.Add(tile);
                    stack.Children.Add(pill);
                    var card = new Border { Width = 200, Height = 150, CornerRadius = new CornerRadius(12), Margin = new Thickness(6), Child = stack };
                    card.SetResourceReference(Border.BackgroundProperty, "H.CallTile");
                    Participants.Children.Add(card);
                }
            }));
        }
    }
}
