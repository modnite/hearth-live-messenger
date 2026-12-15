using System;
using System.Net.WebSockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace HearthLiveMessenger.Core
{
    public enum RealtimeState
    {
        Idle = 0,
        Connecting,
        Open,
        Reconnecting,
        Closed,
    }

    /// <summary>
    /// The single /ws channel (docs/API.md section 5). One socket per device.
    ///
    /// Three server behaviours drive the design:
    ///  * protocol-level ping every 25 s : ClientWebSocket answers it inside the socket and never shows
    ///    it to us, so on its own a quiet channel looks dead. We send {"t":"ping"} every 25 s; servers
    ///    from 1.2.4 answer {"t":"pong"}, and only once a pong has been seen does 75 s of silence count
    ///    as a dead channel (older servers: a failed ping send aborts the socket instead);
    ///  * nothing is queued while disconnected  : callers must backfill on Reopened;
    ///  * close 4001 means "this node is no longer main" : do not hammer it, surface Demoted.
    /// </summary>
    public sealed class HearthRealtime : IDisposable
    {
        /// <summary>Server pings every 25 s; three missed pings means the TCP connection is dead.</summary>
        public static readonly TimeSpan DefaultIdleTimeout = TimeSpan.FromSeconds(75);
        /// <summary>How often the app-level ping goes out while the channel is open.</summary>
        public static readonly TimeSpan PingInterval = TimeSpan.FromSeconds(25);
        public static readonly TimeSpan DefaultConnectTimeout = TimeSpan.FromSeconds(15);
        public static readonly TimeSpan DefaultMinBackoff = TimeSpan.FromSeconds(1);
        public static readonly TimeSpan DefaultMaxBackoff = TimeSpan.FromSeconds(30);

        private readonly Uri _wsUri;
        private readonly Func<string> _cookieProvider;
        private readonly object _gate = new object();
        private readonly SemaphoreSlim _sendLock = new SemaphoreSlim(1, 1);

        private ClientWebSocket _socket;
        private CancellationTokenSource _lifetime;
        private Task _supervisor;
        private int _disposed;
        private int _attempt;
        private RealtimeState _state = RealtimeState.Idle;

        public HearthRealtime(Uri baseUri, Func<string> cookieProvider, string deviceId = "win7")
        {
            if (baseUri == null) throw new ArgumentNullException("baseUri");
            if (cookieProvider == null) throw new ArgumentNullException("cookieProvider");

            var builder = new UriBuilder(baseUri)
            {
                Scheme = baseUri.Scheme == Uri.UriSchemeHttps ? "wss" : "ws",
                Path = "/ws",
                Query = "device=" + Uri.EscapeDataString(Truncate(deviceId ?? "win7", 64)),
            };
            _wsUri = builder.Uri;
            _cookieProvider = cookieProvider;

            AutoReconnect = true;
            IdleTimeout = DefaultIdleTimeout;
            ConnectTimeout = DefaultConnectTimeout;
            MinBackoff = DefaultMinBackoff;
            MaxBackoff = DefaultMaxBackoff;
        }

        public HearthRealtime(Uri baseUri, string sessionCookie, string deviceId = "win7")
            : this(baseUri, MakeConstant(sessionCookie), deviceId)
        {
        }

        public Uri Endpoint { get { return _wsUri; } }
        public RealtimeState State { get { return _state; } }
        public bool IsOpen { get { return _state == RealtimeState.Open; } }
        public bool AutoReconnect { get; set; }
        public TimeSpan IdleTimeout { get; set; }
        public TimeSpan ConnectTimeout { get; set; }
        public TimeSpan MinBackoff { get; set; }
        public TimeSpan MaxBackoff { get; set; }

        /// <summary>Raised on every successful connect, including reconnects.</summary>
        public event Action Opened;

        /// <summary>Raised on reconnect only; the argument is the number of failed attempts it took.</summary>
        public event Action<int> Reopened;

        public event Action<RealtimeEvent> EventReceived;
        public event Action<RealtimeState> StateChanged;

        /// <summary>Node demoted us (close 4001). Reconnecting to the same host will not help.</summary>
        public event Action<string> Demoted;

        public event Action<Exception> Faulted;

        /// <summary>Starts the socket and its reconnect supervisor, returning immediately.</summary>
        public void Start()
        {
            if (Interlocked.CompareExchange(ref _disposed, 0, 0) != 0) throw new ObjectDisposedException("HearthRealtime");
            lock (_gate)
            {
                if (_supervisor != null) return;
                _lifetime = new CancellationTokenSource();
                var token = _lifetime.Token;
                _supervisor = Task.Run(() => SuperviseAsync(token));
            }
        }

        /// <summary>Starts and waits for the first successful connect (or the first failure).</summary>
        public async Task ConnectAsync(CancellationToken cancellationToken = default(CancellationToken))
        {
            var opened = new TaskCompletionSource<bool>();

            Action onOpen = null;
            onOpen = () =>
            {
                Opened -= onOpen;
                opened.TrySetResult(true);
            };
            Opened += onOpen;

            try
            {
                Start();
                using (var linked = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken))
                {
                    linked.CancelAfter(ConnectTimeout + TimeSpan.FromSeconds(5));
                    using (linked.Token.Register(() => opened.TrySetCanceled()))
                    {
                        await opened.Task.ConfigureAwait(false);
                    }
                }
            }
            finally
            {
                Opened -= onOpen;
            }
        }

        // ---------------------------------------------------------------- outbound frames

        public Task SubscribeAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "subscribe", roomId = roomId }, ct);
        }

        public Task SetTypingAsync(string roomId, bool typing, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "typing", roomId = roomId, typing = typing }, ct);
        }

        public Task SendNudgeAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "nudge", roomId = roomId }, ct);
        }

        public Task SetPresenceAsync(string status, string statusMessage, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "presence.set", status = status, statusMessage = statusMessage ?? string.Empty }, ct);
        }

        /// <summary>Per-socket flag; only false turns it off. Default is visible.</summary>
        public Task SetVisibleAsync(bool visible, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "presence.visibility", visible = visible }, ct);
        }

        public Task CallStartAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.start", roomId = roomId }, ct);
        }

        public Task CallJoinAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.join", roomId = roomId }, ct);
        }

        public Task CallLeaveAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.leave", roomId = roomId }, ct);
        }

        public Task CallAcceptAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.accept", roomId = roomId }, ct);
        }

        public Task CallDeclineAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.decline", roomId = roomId }, ct);
        }

        /// <summary>
        /// Report this device's microphone and camera in a call (docs/API.md section 6). Sent on every
        /// change and every 10 s while in a call: the server also uses it to put this device back in
        /// the call's list after a dropped socket or a server restart.
        /// </summary>
        public Task CallStateAsync(string roomId, bool mic, bool cam, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.state", roomId = roomId, mic = mic, cam = cam, screen = false }, ct);
        }

        public Task CallEndAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync(new { t = "call.end", roomId = roomId }, ct);
        }

        public async Task SendAsync(object frame, CancellationToken ct = default(CancellationToken))
        {
            if (frame == null) throw new ArgumentNullException("frame");
            await SendRawAsync(HearthJson.Write(frame), ct).ConfigureAwait(false);
        }

        public async Task SendRawAsync(string json, CancellationToken ct = default(CancellationToken))
        {
            if (string.IsNullOrEmpty(json)) throw new ArgumentNullException("json");
            var socket = _socket;
            if (socket == null || _state != RealtimeState.Open)
                throw new InvalidOperationException("realtime channel is not open");

            var bytes = Encoding.UTF8.GetBytes(json);
            await _sendLock.WaitAsync(ct).ConfigureAwait(false);
            try
            {
                await socket.SendAsync(new ArraySegment<byte>(bytes), WebSocketMessageType.Text, true, ct).ConfigureAwait(false);
            }
            finally
            {
                _sendLock.Release();
            }
        }

        // ---------------------------------------------------------------- supervisor

        private async Task SuperviseAsync(CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                Exception failure = null;
                string demotion = null;

                SetState(_attempt == 0 ? RealtimeState.Connecting : RealtimeState.Reconnecting);

                try
                {
                    var socket = await ConnectOnceAsync(ct).ConfigureAwait(false);
                    int attempt = _attempt;
                    _attempt = 0;
                    SetState(RealtimeState.Open);
                    Raise(Opened);
                    if (attempt > 0) Raise(Reopened, attempt);

                    using (var pingStop = CancellationTokenSource.CreateLinkedTokenSource(ct))
                    {
                        var pinger = PingLoopAsync(socket, pingStop.Token);
                        try
                        {
                            demotion = await ReceiveUntilFailureAsync(socket, ct).ConfigureAwait(false);
                        }
                        finally
                        {
                            pingStop.Cancel();
                        }
                    }
                    if (demotion == null)
                        failure = new WebSocketException("realtime channel closed by peer");
                }
                catch (OperationCanceledException)
                {
                    if (ct.IsCancellationRequested) break;
                    failure = new TimeoutException("realtime connect timed out");
                }
                catch (Exception ex)
                {
                    failure = ex;
                    demotion = DemotionFrom(ex);
                }
                finally
                {
                    CloseCurrentSocket();
                }

                if (ct.IsCancellationRequested) break;

                if (demotion != null)
                {
                    SetState(RealtimeState.Closed);
                    Raise(Demoted, demotion);
                    return;
                }

                if (failure != null) Raise(Faulted, failure);

                if (!AutoReconnect)
                {
                    SetState(RealtimeState.Closed);
                    return;
                }

                var delay = Backoff.Delay(_attempt, MinBackoff, MaxBackoff, 0.2, new Random(unchecked(Environment.TickCount * 31 + _attempt)));
                _attempt++;
                try
                {
                    await Task.Delay(delay, ct).ConfigureAwait(false);
                }
                catch (OperationCanceledException)
                {
                    break;
                }
            }

            SetState(RealtimeState.Closed);
        }

        private async Task<ClientWebSocket> ConnectOnceAsync(CancellationToken ct)
        {
            var cookie = _cookieProvider();
            if (string.IsNullOrEmpty(cookie))
            {
                AutoReconnect = false;
                throw new InvalidOperationException("no hearth_session cookie available for the realtime channel");
            }

            var socket = new ClientWebSocket();
            // User-Agent is a restricted header on net48 ClientWebSocket; the cookie is all we need.
            socket.Options.SetRequestHeader("Cookie", "hearth_session=" + cookie);

            try
            {
                using (var cts = CancellationTokenSource.CreateLinkedTokenSource(ct))
                {
                    cts.CancelAfter(ConnectTimeout);
                    await socket.ConnectAsync(_wsUri, cts.Token).ConfigureAwait(false);
                }
            }
            catch
            {
                try { socket.Dispose(); } catch { }
                throw;
            }

            lock (_gate)
            {
                if (ct.IsCancellationRequested)
                {
                    try { socket.Dispose(); } catch { }
                    throw new OperationCanceledException(ct);
                }
                _socket = socket;
            }
            return socket;
        }

        /// <summary>Sends {"t":"ping"} now and every PingInterval; a failed send means the connection is gone.</summary>
        private async Task PingLoopAsync(ClientWebSocket socket, CancellationToken ct)
        {
            while (!ct.IsCancellationRequested)
            {
                try
                {
                    await SendRawAsync("{\"t\":\"ping\"}", ct).ConfigureAwait(false);
                }
                catch (OperationCanceledException)
                {
                    return;
                }
                catch (Exception)
                {
                    if (ct.IsCancellationRequested) return;
                    // The socket can no longer send: make the receive loop fail now instead of hanging.
                    try { socket.Abort(); } catch { }
                    return;
                }
                try
                {
                    await Task.Delay(PingInterval, ct).ConfigureAwait(false);
                }
                catch (OperationCanceledException)
                {
                    return;
                }
            }
        }

        /// <summary>Reads frames until failure. Returns a demotion reason, or null for a normal drop.</summary>
        private async Task<string> ReceiveUntilFailureAsync(ClientWebSocket socket, CancellationToken ct)
        {
            var buffer = new byte[32 * 1024];
            var text = new StringBuilder();
            // Silence only counts once this server has shown it answers our pings (see the class notes).
            var pongSeen = false;

            while (!ct.IsCancellationRequested)
            {
                text.Length = 0;
                WebSocketReceiveResult result;

                do
                {
                    using (var cts = CancellationTokenSource.CreateLinkedTokenSource(ct))
                    {
                        if (pongSeen) cts.CancelAfter(IdleTimeout);
                        try
                        {
                            result = await socket.ReceiveAsync(new ArraySegment<byte>(buffer), cts.Token).ConfigureAwait(false);
                        }
                        catch (OperationCanceledException)
                        {
                            if (ct.IsCancellationRequested) throw;
                            throw new TimeoutException("realtime channel went silent (no frame within " + IdleTimeout.TotalSeconds + " s)");
                        }
                    }

                    if (result.MessageType == WebSocketMessageType.Close)
                    {
                        return DemotionFrom(socket);
                    }

                    if (result.MessageType == WebSocketMessageType.Text)
                        text.Append(Encoding.UTF8.GetString(buffer, 0, result.Count));
                }
                while (!result.EndOfMessage);

                var json = text.ToString();
                if (IsPong(json))
                {
                    pongSeen = true;
                    continue;
                }
                var ev = RealtimeEvent.Parse(json);
                if (ev != null) Raise(EventReceived, ev);
            }

            return null;
        }

        private static bool IsPong(string json)
        {
            if (json == null || json.Length > 64) return false;
            var compact = json.Replace(" ", string.Empty);
            return compact == "{\"t\":\"pong\"}";
        }

        private static string DemotionFrom(ClientWebSocket socket)
        {
            try
            {
                // Custom close code 4001 does not map onto WebSocketCloseStatus, so CloseStatus is
                // null and only the description identifies the demotion.
                var description = socket == null ? null : socket.CloseStatusDescription;
                if (!string.IsNullOrEmpty(description) &&
                    description.IndexOf("no longer the main", StringComparison.OrdinalIgnoreCase) >= 0)
                    return description;
            }
            catch
            {
            }
            return null;
        }

        private static string DemotionFrom(Exception ex)
        {
            if (ex == null || ex.Message == null) return null;
            return ex.Message.IndexOf("no longer the main", StringComparison.OrdinalIgnoreCase) >= 0 ? ex.Message : null;
        }

        private void CloseCurrentSocket()
        {
            ClientWebSocket socket;
            lock (_gate)
            {
                socket = _socket;
                _socket = null;
            }
            if (socket == null) return;
            try
            {
                if (socket.State == WebSocketState.Open || socket.State == WebSocketState.CloseReceived)
                    socket.CloseAsync(WebSocketCloseStatus.NormalClosure, "bye", CancellationToken.None).Wait(1500);
            }
            catch
            {
            }
            try { socket.Abort(); } catch { }
            try { socket.Dispose(); } catch { }
        }

        private void SetState(RealtimeState state)
        {
            if (_state == state) return;
            _state = state;
            Raise(StateChanged, state);
        }

        // ---------------------------------------------------------------- events

        private void Raise(Action handler)
        {
            if (handler == null) return;
            try { handler(); }
            catch { }
        }

        private void Raise<T>(Action<T> handler, T argument)
        {
            if (handler == null) return;
            try { handler(argument); }
            catch { }
        }

        private static string Truncate(string value, int max)
        {
            if (string.IsNullOrEmpty(value) || value.Length <= max) return value;
            return value.Substring(0, max);
        }

        private static Func<string> MakeConstant(string cookie)
        {
            return () => cookie;
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _disposed, 1) != 0) return;

            try { if (_lifetime != null) _lifetime.Cancel(); } catch { }
            CloseCurrentSocket();

            var supervisor = _supervisor;
            if (supervisor != null)
            {
                try { supervisor.Wait(3000); } catch { }
            }

            try { if (_lifetime != null) _lifetime.Dispose(); } catch { }
            try { _sendLock.Dispose(); } catch { }
        }
    }
}
