using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// One call. Ringing, answering, joining and leaving go through Core's realtime
    /// call signalling like on Windows; media is handed to the Hearth web page in
    /// the browser, which already has working WebRTC on every Linux desktop.
    /// </summary>
    public partial class CallWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly string _title;
        private bool _joined;
        private bool _closing;

        public CallWindow() : this(null, null, null, false, null) { }

        public CallWindow(HearthAccount account, Room room, string title, bool incoming, string callerName)
        {
            InitializeComponent();
            _account = account;
            _room = room;
            _title = string.IsNullOrWhiteSpace(title) ? "Call" : title;

            Title = "Call - " + _title;
            CallTitle.Text = _title;

            if (incoming)
            {
                CallStatus.Text = (string.IsNullOrEmpty(callerName) ? "Someone" : callerName) + " is calling.";
                PreJoinPanel.IsVisible = false;
                RingPanel.IsVisible = true;
            }
            else
            {
                CallStatus.Text = "Ringing...";
                PreJoinPanel.IsVisible = false;
                InCallPanel.IsVisible = true;
                _joined = true;
                Opened += (s, e) => OpenInBrowser();
            }

            JoinButton.Click += async (s, e) => await JoinAsync(start: true);
            CancelButton.Click += (s, e) => Close();
            AcceptButton.Click += async (s, e) =>
            {
                try { await _account.Session.Realtime.CallAcceptAsync(_room.Id); }
                catch (Exception ex) { CallStatus.Text = "Could not answer: " + ex.Message; return; }
                RingPanel.IsVisible = false;
                InCallPanel.IsVisible = true;
                _joined = true;
                CallStatus.Text = "Connected.";
                OpenInBrowser();
            };
            DeclineButton.Click += async (s, e) =>
            {
                try { await _account.Session.Realtime.CallDeclineAsync(_room.Id); } catch (Exception) { }
                Close();
            };
            HangUpButton.Click += (s, e) => Close();
            BrowserLink.PointerReleased += (s, e) => OpenInBrowser();
            Closing += OnClosingWindow;
        }

        private async System.Threading.Tasks.Task JoinAsync(bool start)
        {
            try
            {
                if (start) await _account.Session.Realtime.CallStartAsync(_room.Id);
                else await _account.Session.Realtime.CallJoinAsync(_room.Id);
                _joined = true;
                PreJoinPanel.IsVisible = false;
                InCallPanel.IsVisible = true;
                CallStatus.Text = "Connected.";
                OpenInBrowser();
            }
            catch (Exception ex)
            {
                CallStatus.Text = "Could not join the call: " + ex.Message;
            }
        }

        private void OpenInBrowser()
        {
            if (_account == null || _room == null) return;
            MainWindow.Open(_account.Session.Api.BaseUri.ToString().TrimEnd('/') + "/?room=" + Uri.EscapeDataString(_room.Id));
        }

        public void ApplyState(CallState state)
        {
            if (state == null || _room == null || state.RoomId != _room.Id) return;
            Participants.Children.Clear();
            var members = _room.Members ?? new List<RoomMember>();
            foreach (var id in state.Participants ?? new List<string>())
            {
                var member = members.FirstOrDefault(m => m != null && m.Id == id);
                var name = member == null ? id : (string.IsNullOrWhiteSpace(member.DisplayName) ? member.Username : member.DisplayName);
                Participants.Children.Add(new TextBlock
                {
                    Text = MainWindow.Displayable(name),
                    FontSize = 12,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)),
                    Margin = new Thickness(2),
                });
            }
            if (state.Participants != null && state.Participants.Count > 1) CallStatus.Text = "Connected.";
        }

        public void NotifyEnded()
        {
            CallStatus.Text = "The call has ended.";
            _joined = false;
            RingPanel.IsVisible = false;
            InCallPanel.IsVisible = false;
            PreJoinPanel.IsVisible = true;
            JoinButton.IsVisible = false;
            CancelButton.Content = "Close";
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
