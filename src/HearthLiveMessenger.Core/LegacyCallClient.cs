using System;
using System.IO;
using System.Net.WebSockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// The legacy call bridge (server/src/legacyBridge.ts): the server does WebRTC on
    /// our behalf, so a Windows 7 era client only needs 20 ms G.711 mu-law audio
    /// frames over one WebSocket. This is the whole media path.
    ///
    /// Frame: 12-byte header [type u8][0][u16 BE 0][seq u32 BE][timestamp u32 BE],
    /// then the payload. Types: 1 HELLO (JSON), 2 AUDIO, 3 VIDEO_UP, 4 TILE_DOWN,
    /// 5 STATE, 6 CONTROL.
    /// </summary>
    public sealed class LegacyCallClient : IDisposable
    {
        public const int SampleRate = 16000;
        public const int FrameSamples = 320;        // 20 ms
        public const int HeaderSize = 12;

        public const byte TypeHello = 1;
        public const byte TypeAudio = 2;
        public const byte TypeControl = 6;

        private readonly Uri _uri;
        private readonly Func<string> _cookie;
        private readonly string _device;
        private readonly object _gate = new object();
        private ClientWebSocket _socket;
        private CancellationTokenSource _lifetime;
        private Task _receive;
        private int _seq;
        private int _disposed;

        static LegacyCallClient()
        {
            // ClientWebSocket goes through HttpWebRequest; Windows 7 needs TLS 1.2 forced.
            System.Net.ServicePointManager.SecurityProtocol |= System.Net.SecurityProtocolType.Tls12;
        }

        public LegacyCallClient(Uri baseUri, Func<string> cookieProvider, string device)
        {
            if (baseUri == null) throw new ArgumentNullException("baseUri");
            if (cookieProvider == null) throw new ArgumentNullException("cookieProvider");

            var builder = new UriBuilder(baseUri)
            {
                Scheme = baseUri.Scheme == Uri.UriSchemeHttps ? "wss" : "ws",
                Path = "/legacycall",
            };
            _uri = builder.Uri;
            _cookie = cookieProvider;
            _device = string.IsNullOrEmpty(device) ? "legacy" : device;
        }

        public sealed class Hello
        {
            [JsonProperty("ok")] public bool Ok { get; set; }
            [JsonProperty("bridge")] public string Bridge { get; set; }
            [JsonProperty("identity")] public string Identity { get; set; }
            [JsonProperty("error")] public string Error { get; set; }
            [JsonProperty("need")] public string Need { get; set; }
            [JsonProperty("codecs")] public string[] Codecs { get; set; }
        }

        public event Action<byte[]> AudioReceived;
        public event Action<string> Closed;

        public Task<Hello> ConnectAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            if (string.IsNullOrEmpty(roomId)) throw new ArgumentNullException("roomId");
            return ConnectCoreAsync(roomId, ct);
        }

        private async Task<Hello> ConnectCoreAsync(string roomId, CancellationToken ct)
        {
            var socket = new ClientWebSocket();
            var cookie = _cookie();
            if (!string.IsNullOrEmpty(cookie)) socket.Options.SetRequestHeader("Cookie", "hearth_session=" + cookie);

            await socket.ConnectAsync(_uri, ct).ConfigureAwait(false);
            _socket = socket;
            _lifetime = new CancellationTokenSource();

            var hello = new TaskCompletionSource<Hello>();
            _receive = Task.Run(() => ReceiveLoopAsync(hello, _lifetime.Token));

            var payload = Encoding.UTF8.GetBytes(HearthJson.Write(new { room = roomId, device = _device }));
            await SendFrameAsync(TypeHello, payload, ct).ConfigureAwait(false);

            using (var timeout = CancellationTokenSource.CreateLinkedTokenSource(ct))
            {
                timeout.CancelAfter(TimeSpan.FromSeconds(15));
                using (timeout.Token.Register(() => hello.TrySetCanceled()))
                {
                    return await hello.Task.ConfigureAwait(false);
                }
            }
        }

        public Task SendAudioAsync(byte[] mulaw, CancellationToken ct = default(CancellationToken))
        {
            if (mulaw == null || mulaw.Length == 0) return Task.FromResult(true);
            return SendFrameAsync(TypeAudio, mulaw, ct);
        }

        public Task SendControlAsync(object control, CancellationToken ct = default(CancellationToken))
        {
            if (control == null) return Task.FromResult(true);
            return SendFrameAsync(TypeControl, Encoding.UTF8.GetBytes(HearthJson.Write(control)), ct);
        }

        private async Task SendFrameAsync(byte type, byte[] payload, CancellationToken ct)
        {
            var socket = _socket;
            if (socket == null || socket.State != WebSocketState.Open) return;

            var frame = new byte[HeaderSize + payload.Length];
            frame[0] = type;
            var seq = (uint)Interlocked.Increment(ref _seq);
            frame[4] = (byte)(seq >> 24);
            frame[5] = (byte)(seq >> 16);
            frame[6] = (byte)(seq >> 8);
            frame[7] = (byte)seq;
            var now = (uint)Environment.TickCount;
            frame[8] = (byte)(now >> 24);
            frame[9] = (byte)(now >> 16);
            frame[10] = (byte)(now >> 8);
            frame[11] = (byte)now;
            Buffer.BlockCopy(payload, 0, frame, HeaderSize, payload.Length);

            await socket.SendAsync(new ArraySegment<byte>(frame), WebSocketMessageType.Binary, true, ct)
                .ConfigureAwait(false);
        }

        private async Task ReceiveLoopAsync(TaskCompletionSource<Hello> hello, CancellationToken ct)
        {
            var buffer = new byte[64 * 1024];
            var message = new MemoryStream();

            try
            {
                while (!ct.IsCancellationRequested && _socket != null && _socket.State == WebSocketState.Open)
                {
                    message.SetLength(0);
                    WebSocketReceiveResult result;
                    do
                    {
                        result = await _socket.ReceiveAsync(new ArraySegment<byte>(buffer), ct).ConfigureAwait(false);
                        if (result.MessageType == WebSocketMessageType.Close) return;
                        message.Write(buffer, 0, result.Count);
                    }
                    while (!result.EndOfMessage);

                    if (result.MessageType != WebSocketMessageType.Binary) continue;

                    var data = message.ToArray();
                    if (data.Length < HeaderSize) continue;

                    var type = data[0];
                    var payload = new byte[data.Length - HeaderSize];
                    Buffer.BlockCopy(data, HeaderSize, payload, 0, payload.Length);

                    if (type == TypeHello)
                    {
                        Hello parsed = null;
                        try { parsed = HearthJson.Read<Hello>(Encoding.UTF8.GetString(payload)); }
                        catch (Exception) { }
                        hello.TrySetResult(parsed ?? new Hello { Ok = false, Error = "bad HELLO" });
                    }
                    else if (type == TypeAudio)
                    {
                        var handler = AudioReceived;
                        if (handler != null)
                        {
                            try { handler(payload); } catch (Exception) { }
                        }
                    }
                }
            }
            catch (OperationCanceledException)
            {
            }
            catch (Exception ex)
            {
                hello.TrySetException(ex);
                RaiseClosed(ex.Message);
            }
            finally
            {
                RaiseClosed("call bridge closed");
            }
        }

        private void RaiseClosed(string reason)
        {
            var handler = Closed;
            if (handler != null)
            {
                try { handler(reason); } catch (Exception) { }
            }
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _disposed, 1) != 0) return;
            try { _lifetime?.Cancel(); } catch (Exception) { }
            try
            {
                if (_socket != null && _socket.State == WebSocketState.Open)
                    _socket.CloseAsync(WebSocketCloseStatus.NormalClosure, "bye", CancellationToken.None)
                        .Wait(TimeSpan.FromSeconds(2));
            }
            catch (Exception)
            {
            }
            try { _socket?.Dispose(); } catch (Exception) { }
            _socket = null;
            try { _lifetime?.Dispose(); } catch (Exception) { }
            _lifetime = null;
        }
    }
}
