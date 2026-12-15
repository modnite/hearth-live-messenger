using System;
using System.IO;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// One copy per user, like the client: the first copy listens on a Unix socket
    /// in $XDG_RUNTIME_DIR, a second launch connects, asks it to show its window
    /// and exits.
    /// </summary>
    internal sealed class SingleInstance : IDisposable
    {
        private readonly string _path;
        private readonly Socket _listener;
        private readonly CancellationTokenSource _stop = new CancellationTokenSource();

        public SingleInstance()
        {
            var runtime = Environment.GetEnvironmentVariable("XDG_RUNTIME_DIR");
            if (string.IsNullOrWhiteSpace(runtime) || !Directory.Exists(runtime)) runtime = Path.GetTempPath();
            var suffix = Environment.GetEnvironmentVariable("HLM_DATA_DIR");
            var name = "hearth-live-messenger" +
                       (string.IsNullOrEmpty(suffix) ? string.Empty : "-" + StableHash(suffix)) +
                       "-" + Environment.UserName + ".sock";
            _path = Path.Combine(runtime, name);

            if (TrySignal(_path, "probe"))
            {
                IsFirstInstance = false;
                return;
            }

            try { if (File.Exists(_path)) File.Delete(_path); } catch (Exception) { }

            try
            {
                _listener = new Socket(AddressFamily.Unix, SocketType.Stream, ProtocolType.Unspecified);
                _listener.Bind(new UnixDomainSocketEndPoint(_path));
                _listener.Listen(4);
                IsFirstInstance = true;
                _ = AcceptLoopAsync();
            }
            catch (Exception ex)
            {
                // Cannot listen (read-only runtime dir): behave as a lone copy.
                Log.Write("single instance: " + ex.Message);
                IsFirstInstance = true;
            }
        }

        public bool IsFirstInstance { get; private set; }

        // string.GetHashCode is randomised per process on .NET 8, so it cannot name a shared socket.
        private static string StableHash(string value)
        {
            using (var sha = System.Security.Cryptography.SHA256.Create())
            {
                var hash = sha.ComputeHash(Encoding.UTF8.GetBytes(value));
                return BitConverter.ToString(hash, 0, 4).Replace("-", string.Empty).ToLowerInvariant();
            }
        }

        /// <summary>Raised on a thread-pool thread when a second launch asks to be shown.</summary>
        public event Action ActivationRequested;

        public void SignalRunningInstance()
        {
            TrySignal(_path, "show");
        }

        private static bool TrySignal(string path, string message)
        {
            if (!File.Exists(path)) return false;
            try
            {
                using (var socket = new Socket(AddressFamily.Unix, SocketType.Stream, ProtocolType.Unspecified))
                {
                    socket.Connect(new UnixDomainSocketEndPoint(path));
                    socket.Send(Encoding.ASCII.GetBytes(message + "\n"));
                    return true;
                }
            }
            catch (Exception)
            {
                return false;
            }
        }

        private async Task AcceptLoopAsync()
        {
            while (!_stop.IsCancellationRequested)
            {
                try
                {
                    using (var client = await _listener.AcceptAsync(_stop.Token).ConfigureAwait(false))
                    {
                        var buffer = new byte[32];
                        var read = await client.ReceiveAsync(buffer, SocketFlags.None, _stop.Token).ConfigureAwait(false);
                        var text = Encoding.ASCII.GetString(buffer, 0, read).Trim();
                        if (text == "show") ActivationRequested?.Invoke();
                    }
                }
                catch (OperationCanceledException)
                {
                    return;
                }
                catch (Exception)
                {
                    await Task.Delay(200).ConfigureAwait(false);
                }
            }
        }

        public void Dispose()
        {
            _stop.Cancel();
            try { _listener?.Dispose(); } catch (Exception) { }
            if (IsFirstInstance && _listener != null)
            {
                try { File.Delete(_path); } catch (Exception) { }
            }
        }
    }
}
