using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Mobile;
using HearthLiveMessenger.Core;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One call on the phone. Ringing, answering, joining and leaving go through
    /// Core's call signalling like on Windows and Linux; sound and video run in
    /// the shared LiveKit call page inside Android's WebView, fed the call token
    /// the same way the Windows build feeds WebView2. Same API as the Linux
    /// CallWindow, so the shared MainWindow code opens and updates it unchanged.
    /// </summary>
    public partial class CallWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _title;
        private ICallSurface _surface;
        private bool _joined;
        private bool _mediaJoined;
        private bool _closing;
        private bool _micOn = true;
        private bool _cameraOn;
        private bool _speakerOn;
        private DispatcherTimer _clock;
        private DateTime _connectedAt;
        private DispatcherTimer _stateTimer;
        private bool _joinSent;
        private int _rejoinAttempts;
        private bool _rejoinPending;
        private bool _ended;
        private TaskCompletionSource<bool> _leftWait;

        public CallWindow() : this(null, null, null, false, null) { }

        public CallWindow(HearthAccount account, Room room, string title, bool incoming, string callerName)
        {
            InitializeComponent();
            _account = account;
            _room = room;
            _title = string.IsNullOrWhiteSpace(title) ? "Call" : MainWindow.Displayable(title);
            Title = _title;
            CallTitle.Text = _title;
            // A one-to-one call starts on the earpiece, a group call on the loudspeaker, like a phone.
            _speakerOn = room != null && !room.IsDirect;
            UpdateButtons();

            if (incoming)
            {
                var caller = string.IsNullOrEmpty(callerName) ? "Someone" : MainWindow.Displayable(callerName);
                CallStatus.Text = caller + " is calling.";
                RingPanel.IsVisible = true;
                // With the app in the background (or the screen off) the ring is a
                // full-screen call notification with Answer and Decline.
                if (room != null)
                {
                    Platform.NotifyIncomingCall(room.Id, caller, _title,
                        () => Dispatcher.UIThread.Post(async () => { Activate(); await AnswerAsync(); }),
                        () => Dispatcher.UIThread.Post(async () =>
                        {
                            try { await _account.Session.Realtime.CallDeclineAsync(_room.Id); } catch (Exception) { }
                            Close();
                        }));
                }
            }
            else
            {
                CallStatus.Text = "Ringing...";
                InCallPanel.IsVisible = true;
                _joined = true;
                Opened += async (s, e) => await StartMediaAsync();
            }

            AcceptButton.Click += async (s, e) => await AnswerAsync();
            DeclineButton.Click += async (s, e) =>
            {
                try { await _account.Session.Realtime.CallDeclineAsync(_room.Id); } catch (Exception) { }
                Close();
            };
            JoinButton.Click += async (s, e) => await JoinAsync();
            CancelButton.Click += (s, e) => Close();
            HangUpButton.Click += (s, e) => Close();
            MicButton.Click += (s, e) =>
            {
                _micOn = !_micOn;
                Script("setMic(" + (_micOn ? "true" : "false") + ")");
                UpdateButtons();
                SendState();
            };
            CameraButton.Click += async (s, e) =>
            {
                if (!_cameraOn && !await Platform.RequestCallPermissions(true)) return;
                _cameraOn = !_cameraOn;
                Script("setCamera(" + (_cameraOn ? "true" : "false") + ")");
                UpdateButtons();
                SendState();
            };
            SpeakerButton.Click += (s, e) =>
            {
                _speakerOn = !_speakerOn;
                Platform.SetSpeakerphone(_speakerOn);
                UpdateButtons();
            };
            Closing += OnClosingWindow;
            // Back from another app or the lock screen: WebView may have paused playback.
            Activated += (s, e) => { if (_mediaJoined) Script("resumeAudio()"); };
        }

        public Room Room { get { return _room; } }

        /// <summary>Answers a ringing call (the Answer button, or Answer on the notification).</summary>
        public async Task AnswerAsync()
        {
            if (_joined || _account == null) return;
            try { await _account.Session.Realtime.CallAcceptAsync(_room.Id); }
            catch (Exception ex)
            {
                CallStatus.Text = "Could not answer: " + ex.Message;
                return;
            }
            Platform.CancelIncomingCall(_room.Id);
            RingPanel.IsVisible = false;
            InCallPanel.IsVisible = true;
            _joined = true;
            CallStatus.Text = "Connecting...";
            await StartMediaAsync();
        }

        private async Task JoinAsync()
        {
            try
            {
                await _account.Session.Realtime.CallJoinAsync(_room.Id);
                _joined = true;
                PreJoinPanel.IsVisible = false;
                InCallPanel.IsVisible = true;
                CallStatus.Text = "Connecting...";
                await StartMediaAsync();
            }
            catch (Exception ex)
            {
                CallStatus.Text = "Could not join the call: " + ex.Message;
            }
        }

        private async Task StartMediaAsync()
        {
            if (_account == null || _room == null || _surface != null) return;
            if (!await Platform.RequestCallPermissions(_cameraOn))
            {
                CallStatus.Text = "Hearth Live Messenger needs the microphone for calls. Allow it in the phone's settings.";
                return;
            }

            Platform.CallActiveChanged(_title, true);
            Platform.SetSpeakerphone(_speakerOn);

            Platform.CallServerInsecure = (_account.ServerUrl ?? string.Empty).StartsWith("http://", StringComparison.OrdinalIgnoreCase);
            _surface = Platform.CreateCallSurface();
            if (_surface == null)
            {
                CallStatus.Text = "Calls need Android's WebView, which is missing or switched off.";
                return;
            }
            _surface.MessageReceived += json => Dispatcher.UIThread.Post(() => OnPageMessage(json));
            StageHost.Content = _surface.View;
            _surface.Load();
        }

        /// <summary>Fetches a call token for this device and (re)joins the LiveKit room in the page.</summary>
        private async Task JoinMediaAsync()
        {
            if (_surface == null || _closing || _ended) return;
            try
            {
                // The token's device must be the one the live connection uses (/ws ?device=),
                // or the server sees the call's media and its signalling as two devices.
                var token = await _account.Session.Api.GetCallTokenAsync(_room.Id, _account.Session.DeviceId);
                if (token == null || string.IsNullOrEmpty(token.Token))
                {
                    CallStatus.Text = "The server did not return call credentials.";
                    ScheduleRejoin();
                    return;
                }
                var options = "{mic:" + (_micOn ? "true" : "false") + ",cam:" + (_cameraOn ? "true" : "false") + "}";
                Script("join(" + JsonConvert.SerializeObject(token.Url) + ", " + JsonConvert.SerializeObject(token.Token) + ", " + options + ")");
            }
            catch (Exception ex)
            {
                Log.Write("call token: " + ex.Message);
                CallStatus.Text = "Reconnecting...";
                ScheduleRejoin();
            }
        }

        /// <summary>LiveKit could not resume: a fresh token and join, backing off, until the person hangs up.</summary>
        private void ScheduleRejoin()
        {
            if (_rejoinPending || _closing || _ended || _surface == null) return;
            _rejoinPending = true;
            var delay = Math.Min(15, 1 << Math.Min(_rejoinAttempts, 4));
            _rejoinAttempts++;
            DispatcherTimer.RunOnce(async () =>
            {
                _rejoinPending = false;
                await JoinMediaAsync();
            }, TimeSpan.FromSeconds(delay));
        }

        private void OnPageMessage(string json)
        {
            JObject message;
            try { message = JObject.Parse(json); }
            catch (Exception) { return; }

            switch ((string)message["type"])
            {
                case "ready":
                    // The page says so itself (v2); the host also says so when loading ends. Join once.
                    if (_joinSent) break;
                    _joinSent = true;
                    _ = JoinMediaAsync();
                    break;
                case "joined":
                    _mediaJoined = true;
                    _rejoinAttempts = 0;
                    // Every join seats this device in the server's call list, rejoins too.
                    try { _ = _account.Session.Realtime.CallJoinAsync(_room.Id); } catch (Exception) { }
                    StartClock();
                    StartStateReports();
                    break;
                case "local":
                    _micOn = (bool?)message["mic"] ?? _micOn;
                    _cameraOn = (bool?)message["cam"] ?? _cameraOn;
                    UpdateButtons();
                    SendState();
                    break;
                case "connection":
                    var state = (string)message["state"];
                    if (state == "reconnecting") CallStatus.Text = "Reconnecting...";
                    else if (_clock == null) StartClock();
                    break;
                case "rejoin":
                    CallStatus.Text = "Reconnecting...";
                    ScheduleRejoin();
                    break;
                case "replaced":
                    EndCallUi("You joined this call on another device.");
                    break;
                case "participants":
                    ShowParticipants(message["list"] as JArray);
                    break;
                case "error":
                    Log.Write("call page error: " + (string)message["message"]);
                    // A camera that won't start must be said, not swallowed: the person pressed Video and nothing happened.
                    if ((bool?)message["fatal"] != false || !_mediaJoined || ((string)message["message"] ?? "").StartsWith("Camera", StringComparison.Ordinal))
                        CallStatus.Text = (string)message["message"] ?? "The call ran into a problem.";
                    break;
                case "left":
                    _leftWait?.TrySetResult(true);
                    var reason = (string)message["reason"];
                    if (_closing) break;
                    if (reason == "ended") EndCallUi("The call has ended.");
                    else if (reason == "connection lost") EndCallUi("The connection was lost.");
                    else if (_mediaJoined) Close();
                    break;
            }
        }

        private void StartStateReports()
        {
            SendState();
            if (_stateTimer != null) return;
            _stateTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(10) };
            _stateTimer.Tick += (s, e) => SendState();
            _stateTimer.Start();
        }

        private void SendState()
        {
            if (!_mediaJoined || _account == null || _closing) return;
            try { _ = _account.Session.Realtime.CallStateAsync(_room.Id, _micOn, _cameraOn); } catch (Exception) { }
        }

        /// <summary>The call is over for this device: stop the media and offer Close.</summary>
        private void EndCallUi(string text)
        {
            _ended = true;
            StopMedia();
            if (_joined && _account != null)
            {
                try { _ = _account.Session.Realtime.CallLeaveAsync(_room.Id); } catch (Exception) { }
            }
            _joined = false;
            CallStatus.Text = text;
            RingPanel.IsVisible = false;
            InCallPanel.IsVisible = false;
            PreJoinPanel.IsVisible = true;
            JoinButton.IsVisible = false;
            CancelButton.Content = "Close";
        }

        private void ShowParticipants(JArray list)
        {
            Participants.Children.Clear();
            if (list == null) return;
            var anyVideo = list.Any(p => (bool?)p["hasVideo"] == true);
            // With pictures the call page shows the names itself.
            if (anyVideo) return;
            foreach (var person in list)
            {
                Participants.Children.Add(new TextBlock
                {
                    Text = MainWindow.Displayable((string)person["name"]) + ((bool?)person["speaking"] == true ? "  (talking)" : string.Empty),
                    FontSize = 15,
                    Foreground = new SolidColorBrush(Color.FromRgb(0xE8, 0xF4, 0xFB)),
                    HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Center,
                });
            }
            if (list.Count > 1 && _clock == null) StartClock();
        }

        private void StartClock()
        {
            if (_clock != null) return;
            _connectedAt = DateTime.UtcNow;
            _clock = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
            _clock.Tick += (s, e) =>
            {
                var t = DateTime.UtcNow - _connectedAt;
                CallStatus.Text = "Connected  " + (t.TotalHours >= 1 ? t.ToString(@"h\:mm\:ss") : t.ToString(@"m\:ss"));
            };
            _clock.Start();
            CallStatus.Text = "Connected";
        }

        private void Script(string call)
        {
            _surface?.Post("window.hearth && window.hearth." + call + ";");
        }

        private void UpdateButtons()
        {
            MicButton.Classes.Set("on", !_micOn);
            MicCaption.Text = _micOn ? "Mute" : "Unmute";
            CameraButton.Classes.Set("on", _cameraOn);
            CameraCaption.Text = _cameraOn ? "Video off" : "Video";
            SpeakerButton.Classes.Set("on", _speakerOn);
        }

        /// <summary>Linux API: the server's view of who is in the call.</summary>
        public void ApplyState(CallState state)
        {
            if (state == null || _room == null || state.RoomId != _room.Id) return;
            if (state.Participants != null && state.Participants.Count > 1 && _clock == null) StartClock();
        }

        /// <summary>Linux API: the call ended elsewhere.</summary>
        public void NotifyEnded()
        {
            Platform.CancelIncomingCall(_room?.Id);
            if (!_joined)
            {
                // Rang out or was answered on another device.
                Close();
                return;
            }
            EndCallUi("The call has ended.");
        }

        private void StopMedia()
        {
            _clock?.Stop();
            _clock = null;
            _stateTimer?.Stop();
            _stateTimer = null;
            _mediaJoined = false;
            if (_surface != null)
            {
                var surface = _surface;
                _surface = null;
                _ = LeaveThenDisposeAsync(surface);
            }
            Platform.CallActiveChanged(_title, false);
        }

        /// <summary>
        /// Leaves the LiveKit room cleanly (the page answers "left") before the WebView
        /// goes, so this device can rejoin straight away instead of waiting out a ghost.
        /// </summary>
        private async Task LeaveThenDisposeAsync(ICallSurface surface)
        {
            _leftWait = new TaskCompletionSource<bool>();
            try { surface.Post("window.hearth && window.hearth.leave();"); } catch (Exception) { }
            await Task.WhenAny(_leftWait.Task, Task.Delay(2500));
            StageHost.Content = null;
            surface.Dispose();
        }

        private void OnClosingWindow(object sender, WindowClosingEventArgs e)
        {
            if (_closing) return;
            _closing = true;
            Platform.CancelIncomingCall(_room?.Id);
            StopMedia();
            if (_joined && _account != null)
            {
                try { _ = _account.Session.Realtime.CallLeaveAsync(_room.Id); } catch (Exception ex) { Log.Write("leave call: " + ex.Message); }
            }
        }
    }
}
