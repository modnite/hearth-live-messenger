using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using System.Windows.Controls;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// The media half of a call on Windows 10+: a WebView2 running our own minimal
    /// LiveKit page (`Assets\call`). The page owns camera/microphone and remote
    /// tracks; every control and every layout switch is raised from here, so the
    /// window keeps the client's native chrome.
    /// </summary>
    internal sealed class CallMediaView : IDisposable
    {
        public sealed class Participant
        {
            public string Id { get; set; }
            public string Name { get; set; }
            public bool HasVideo { get; set; }
            public bool Muted { get; set; }
            public bool Speaking { get; set; }
            public bool MicOn { get; set; }
            public bool IsLocal { get; set; }
        }

        /// <summary>What this device is really sending, as the page sees it.</summary>
        public sealed class LocalMedia
        {
            public bool Mic { get; set; }
            public bool Cam { get; set; }
            public bool MicLive { get; set; }
        }

        private WebView2 _view;
        private bool _disposed;

        public static bool IsSupported
        {
            get
            {
                if (Environment.OSVersion.Version.Major < 10) return false;
                try { return !string.IsNullOrEmpty(CoreWebView2Environment.GetAvailableBrowserVersionString()); }
                catch (Exception) { return false; }
            }
        }

        public WebView2 View { get { return _view; } }

        public event Action<bool> PreviewStateChanged;
        public event Action<string> Joined;
        public event Action Left;
        public event Action<IReadOnlyList<Participant>> ParticipantsChanged;
        public event Action<string> Failed;
        /// <summary>The page's mic/camera changed (report it to the server as call.state).</summary>
        public event Action<LocalMedia> LocalChanged;
        /// <summary>"reconnecting", "reconnected" or "connected".</summary>
        public event Action<string> ConnectionChanged;
        /// <summary>The page could not resume its connection: fetch a fresh token and join again.</summary>
        public event Action<string> RejoinNeeded;
        /// <summary>The same identity joined somewhere else and took over.</summary>
        public event Action Replaced;
        /// <summary>The page's browser process died; the page was reloaded and must be joined again.</summary>
        public event Action Crashed;
        /// <summary>The call ended from the page's side ("left", "ended", "connection lost").</summary>
        public event Action<string> LeftWithReason;

        public async Task<bool> StartAsync(ContentControl host)
        {
            if (!IsSupported || host == null) return false;

            try
            {
                var folder = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "Assets", "call");
                if (!File.Exists(Path.Combine(folder, "call.html"))) return false;

                _view = new WebView2();
                host.Content = _view;

                // A call keeps running while its window is minimised or covered: Chromium must not throttle
                // the page's timers (the microphone watchdog, the receive-stall repair, the rejoin backoff)
                // or put its renderer in the background.
                var options = new CoreWebView2EnvironmentOptions(
                    "--autoplay-policy=no-user-gesture-required " +
                    "--disable-background-timer-throttling " +
                    "--disable-renderer-backgrounding " +
                    "--disable-backgrounding-occluded-windows");
                var environment = await CoreWebView2Environment.CreateAsync(null,
                    Path.Combine(DataPaths.Root, "webview-call"), options).ConfigureAwait(true);
                await _view.EnsureCoreWebView2Async(environment).ConfigureAwait(true);

                _view.CoreWebView2.SetVirtualHostNameToFolderMapping(
                    "call.local", folder, CoreWebView2HostResourceAccessKind.Allow);
                _view.CoreWebView2.PermissionRequested += (s, e) =>
                {
                    if (e.PermissionKind == CoreWebView2PermissionKind.Camera ||
                        e.PermissionKind == CoreWebView2PermissionKind.Microphone)
                    {
                        e.State = CoreWebView2PermissionState.Allow;
                    }
                };
                _view.CoreWebView2.WebMessageReceived += OnWebMessage;
                _view.CoreWebView2.ProcessFailed += OnProcessFailed;

                var navigated = new TaskCompletionSource<bool>();
                EventHandler<CoreWebView2NavigationCompletedEventArgs> onNavigated = (s, e) => navigated.TrySetResult(e.IsSuccess);
                _view.CoreWebView2.NavigationCompleted += onNavigated;
                _view.CoreWebView2.Navigate("https://call.local/call.html");

                using (var timeout = new System.Threading.CancellationTokenSource(TimeSpan.FromSeconds(10)))
                using (timeout.Token.Register(() => navigated.TrySetResult(false)))
                {
                    await navigated.Task.ConfigureAwait(true);
                }
                _view.CoreWebView2.NavigationCompleted -= onNavigated;

                // The script defines window.hearth asynchronously; wait for it.
                for (var i = 0; i < 40; i++)
                {
                    var result = await _view.CoreWebView2.ExecuteScriptAsync("!!(window.hearth && window.hearth.join)").ConfigureAwait(true);
                    if (result == "true") return true;
                    await Task.Delay(100).ConfigureAwait(true);
                }
                return false;
            }
            catch (Exception ex)
            {
                Debug.WriteLine("call media view: " + ex.Message);
                Failed?.Invoke(ex.Message);
                Dispose();
                return false;
            }
        }

        private void OnWebMessage(object sender, CoreWebView2WebMessageReceivedEventArgs e)
        {
            try
            {
                var raw = e.TryGetWebMessageAsString();
                var message = JObject.Parse(raw);
                var type = (string)message["type"];

                switch (type)
                {
                    case "ready":
                        break;
                    case "preview":
                        PreviewStateChanged?.Invoke(true);
                        break;
                    case "joined":
                        Joined?.Invoke((string)message["identity"]);
                        break;
                    case "left":
                        LeftWithReason?.Invoke((string)message["reason"] ?? "left");
                        Left?.Invoke();
                        break;
                    case "error":
                        Failed?.Invoke((string)message["message"]);
                        break;
                    case "local":
                        LocalChanged?.Invoke(new LocalMedia
                        {
                            Mic = Flag(message["mic"]),
                            Cam = Flag(message["cam"]),
                            MicLive = Flag(message["micLive"]),
                        });
                        break;
                    case "devices":
                        var found = new List<Device>();
                        var rows = message["list"] as JArray;
                        if (rows != null)
                            foreach (var row in rows)
                                found.Add(new Device { Kind = (string)row["kind"], Id = (string)row["id"], Label = (string)row["label"] });
                        if (_devices != null) _devices.TrySetResult(found);
                        break;
                    case "connection":
                        ConnectionChanged?.Invoke((string)message["state"]);
                        break;
                    case "rejoin":
                        RejoinNeeded?.Invoke((string)message["reason"]);
                        break;
                    case "replaced":
                        Replaced?.Invoke();
                        break;
                    case "participants":
                        var list = new List<Participant>();
                        var items = message["list"] as JArray;
                        if (items != null)
                        {
                            foreach (var item in items)
                            {
                                if (item == null) continue;
                                list.Add(new Participant
                                {
                                    Id = (string)item["id"],
                                    Name = (string)item["name"],
                                    HasVideo = item["hasVideo"] != null && (bool)item["hasVideo"],
                                    Muted = item["muted"] != null && (bool)item["muted"],
                                    Speaking = item["speaking"] != null && (bool)item["speaking"],
                                    MicOn = Flag(item["micOn"]),
                                    IsLocal = Flag(item["local"]),
                                });
                            }
                        }
                        ParticipantsChanged?.Invoke(list);
                        break;
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine("call message: " + ex.Message);
            }
        }

        private static bool Flag(JToken token)
        {
            return token != null && token.Type == JTokenType.Boolean && (bool)token;
        }

        /// <summary>The page's renderer died (out of memory, a GPU reset, a crash): load it again so the call can be rejoined.</summary>
        private async void OnProcessFailed(object sender, CoreWebView2ProcessFailedEventArgs e)
        {
            Debug.WriteLine("call page process failed: " + e.ProcessFailedKind);
            if (_disposed || _view == null || _view.CoreWebView2 == null) return;
            try
            {
                if (e.ProcessFailedKind == CoreWebView2ProcessFailedKind.BrowserProcessExited)
                {
                    Failed?.Invoke("The call engine stopped. Leave and join the call again.");
                    return;
                }
                _view.CoreWebView2.Reload();
                for (var i = 0; i < 50; i++)
                {
                    await Task.Delay(100).ConfigureAwait(true);
                    if (_view == null || _view.CoreWebView2 == null) return;
                    var ready = await _view.CoreWebView2.ExecuteScriptAsync("!!(window.hearth && window.hearth.join)").ConfigureAwait(true);
                    if (ready == "true") { Crashed?.Invoke(); return; }
                }
            }
            catch (Exception ex)
            {
                Debug.WriteLine("call page reload: " + ex.Message);
            }
        }

        public Task PreviewAsync() { return InvokeAsync("preview()"); }

        public Task JoinAsync(string url, string token, bool mic = true, bool cam = true)
        {
            var args = JsonConvert.SerializeObject(new object[] { url, token, new { mic = mic, cam = cam } });
            return InvokeAsync("join(" + args.Substring(1, args.Length - 2) + ")");
        }

        public Task ResumeAudioAsync() { return InvokeAsync("resumeAudio()"); }

        public Task SetCameraAsync(bool on) { return InvokeAsync("setCamera(" + (on ? "true" : "false") + ")"); }

        public sealed class Device
        {
            public string Kind { get; set; }
            public string Id { get; set; }
            public string Label { get; set; }
        }

        private TaskCompletionSource<List<Device>> _devices;

        public Task SetScreenAsync(bool on) { return InvokeAsync("setScreen(" + (on ? "true" : "false") + ")"); }

        public async Task<List<Device>> DevicesAsync()
        {
            _devices = new TaskCompletionSource<List<Device>>();
            await InvokeAsync("devices()").ConfigureAwait(true);
            var done = await Task.WhenAny(_devices.Task, Task.Delay(3000)).ConfigureAwait(true);
            return done == _devices.Task ? _devices.Task.Result : null;
        }

        public Task UseDeviceAsync(string kind, string id)
        {
            return InvokeAsync("useDevice(" + JsonConvert.SerializeObject(kind) + "," + JsonConvert.SerializeObject(id) + ")");
        }

        public Task SetMicAsync(bool on) { return InvokeAsync("setMic(" + (on ? "true" : "false") + ")"); }

        public Task SetMutedAsync(string identity, bool on)
        {
            return InvokeAsync("setMuted(" + JsonConvert.SerializeObject(identity) + "," + (on ? "true" : "false") + ")");
        }

        public Task SetLayoutAsync(string layout, string focusId)
        {
            return InvokeAsync("setLayout(" + JsonConvert.SerializeObject(layout) + "," +
                               JsonConvert.SerializeObject(focusId) + ")");
        }

        /// <summary>
        /// Leave the media room and wait (bounded) until the page says it has left, so LiveKit sees a
        /// clean departure instead of a vanished connection it keeps for up to 20 s. A clean leave is
        /// what lets the same device rejoin straight away.
        /// </summary>
        public async Task LeaveAsync(int timeoutMs = 2000)
        {
            if (_view == null || _view.CoreWebView2 == null) return;
            var left = new TaskCompletionSource<bool>();
            Action onLeft = () => left.TrySetResult(true);
            Left += onLeft;
            try
            {
                await InvokeAsync("leave()").ConfigureAwait(true);
                await Task.WhenAny(left.Task, Task.Delay(timeoutMs)).ConfigureAwait(true);
            }
            finally
            {
                Left -= onLeft;
            }
        }

        private async Task InvokeAsync(string script)
        {
            if (_view == null || _view.CoreWebView2 == null) return;
            try
            {
                await _view.CoreWebView2.ExecuteScriptAsync("window.hearth." + script).ConfigureAwait(true);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("call invoke: " + ex.Message);
            }
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            try { _view?.Dispose(); } catch (Exception) { }
            _view = null;
        }
    }
}
