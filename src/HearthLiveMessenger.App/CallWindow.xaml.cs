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

        public CallWindow(HearthAccount account, Room room, string title, bool incoming, string callerName, bool camera = true)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (room == null) throw new ArgumentNullException("room");

            InitializeComponent();
            _account = account;
            _cameraOn = camera;
            _room = room;
            _title = string.IsNullOrWhiteSpace(title) ? "Call" : title;
            _incoming = incoming;
            _callerName = callerName ?? string.Empty;

            Title = "Call - " + _title;
            CallTitle.Text = _title;

            if (incoming)
            {
                CallStatus.Text = (_callerName.Length > 0 ? _callerName : "Someone") + " is calling.";
                PreJoinPanel.Visibility = Visibility.Collapsed;
                RingPanel.Visibility = Visibility.Visible;
            }
            else
            {
                CallStatus.Text = "Camera preview - not in the call yet";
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
                    if (!_joined) CallStatus.Text = "Camera preview - not in the call yet";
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
            CallStatus.Text = _others > 0 ? "In call - " + (_others + 1) + " people" : "Waiting for others to join...";
        }

        private void OnMediaJoined()
        {
            var first = !_mediaJoined;
            _mediaJoined = true;
            _joined = true;
            _rejoining = false;
            _rejoinAttempts = 0;
            ShowCallStatus();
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
            MicButton.Content = _micOn ? "Mute" : "Unmute";
            CameraButton.Content = _cameraOn ? "Camera" : "Camera off";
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

                var focusSelection = FocusBox.SelectedItem as ComboBoxItem;
                var focusId = focusSelection == null ? null : (string)focusSelection.Tag;

                FocusBox.Items.Clear();
                MuteBox.Items.Clear();
                foreach (var participant in othersOnly)
                {
                    FocusBox.Items.Add(new ComboBoxItem { Content = participant.Name, Tag = participant.Id });
                    MuteBox.Items.Add(new ComboBoxItem
                    {
                        Content = participant.Name + (_muted.Contains(participant.Id) ? "  (muted)" : string.Empty),
                        Tag = participant.Id,
                    });
                }
                FocusBox.SelectedIndex = focusId == null ? -1 : Math.Max(0, FocusBox.Items.Count > 0 ? 0 : -1);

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
            CameraButton.Content = _cameraOn ? "Camera" : "Camera off";
            // The page answers with what really happened (a camera can be missing or busy).
            if (_media != null) await _media.SetCameraAsync(_cameraOn).ConfigureAwait(true);
        }

        private async void OnMic(object sender, RoutedEventArgs e)
        {
            _micOn = !_micOn;
            MicButton.Content = _micOn ? "Mute" : "Unmute";
            if (_media != null) await _media.SetMicAsync(_micOn).ConfigureAwait(true);
            SendCallState();
        }

        private async void OnLayout(object sender, RoutedEventArgs e)
        {
            _focusLayout = !_focusLayout;
            LayoutButton.Content = _focusLayout ? "Focus" : "Tile";
            FocusBox.Visibility = _focusLayout ? Visibility.Visible : Visibility.Collapsed;
            var focusId = _focusLayout ? SelectedId(FocusBox) : null;
            if (_media != null) await _media.SetLayoutAsync(_focusLayout ? "focus" : "tile", focusId).ConfigureAwait(true);
        }

        private bool _sharing;

        private async void OnShare(object sender, RoutedEventArgs e)
        {
            _sharing = !_sharing;
            ShareButton.Content = _sharing ? "Stop sharing" : "Share";
            if (_media != null) await _media.SetScreenAsync(_sharing).ConfigureAwait(true);
        }

        private async void OnDevices(object sender, RoutedEventArgs e)
        {
            if (_media == null) return;
            var list = await _media.DevicesAsync().ConfigureAwait(true);
            if (list == null || list.Count == 0) return;
            var menu = new ContextMenu { PlacementTarget = DevicesButton, Placement = System.Windows.Controls.Primitives.PlacementMode.Top };
            foreach (var kind in new[] { Tuple.Create("audioinput", "Microphone"), Tuple.Create("videoinput", "Camera"), Tuple.Create("audiooutput", "Speakers") })
            {
                var group = new MenuItem { Header = kind.Item2 };
                foreach (var device in list.Where(d => d.Kind == kind.Item1))
                {
                    var chosen = device;
                    var item = new MenuItem { Header = string.IsNullOrEmpty(chosen.Label) ? "Default" : chosen.Label };
                    item.Click += async (s, a) => await _media.UseDeviceAsync(chosen.Kind, chosen.Id).ConfigureAwait(true);
                    group.Items.Add(item);
                }
                if (group.Items.Count > 0) menu.Items.Add(group);
            }
            menu.IsOpen = true;
        }

        private async void OnMuteParticipant(object sender, RoutedEventArgs e)
        {
            var id = SelectedId(MuteBox);
            if (id == null) return;

            var mute = !_muted.Contains(id);
            if (mute) _muted.Add(id); else _muted.Remove(id);
            MuteButton.Content = mute ? "Unmute" : "Mute";
            if (_media != null) await _media.SetMutedAsync(id, mute).ConfigureAwait(true);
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
                FullscreenButton.Content = "Windowed";
            }
            else
            {
                WindowStyle = _styleBeforeFullscreen;
                WindowState = _beforeFullscreen;
                FullscreenButton.Content = "Full screen";
            }
        }

        private static string SelectedId(ComboBox box)
        {
            var item = box == null ? null : box.SelectedItem as ComboBoxItem;
            return item == null ? null : (string)item.Tag;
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
                             + reason + "). Open the call in your browser for sound; the call keeps running here.";
            var open = new System.Windows.Documents.Hyperlink(
                new System.Windows.Documents.Run("Open the call in your browser"));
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
            var text = new TextBlock { FontSize = 11, Margin = new Thickness(0, 0, 0, 4) };
            text.Inlines.Add(open);
            ((Panel)AudioHint.Parent).Children.Insert(((Panel)AudioHint.Parent).Children.IndexOf(AudioHint), text);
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
                    Participants.Children.Add(new TextBlock
                    {
                        Text = name,
                        FontSize = 12,
                        Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                        Margin = new Thickness(2),
                    });
                }
            }));
        }
    }
}
