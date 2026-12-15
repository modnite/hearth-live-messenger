using System;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;

namespace HearthLiveMessenger.Core
{
    public enum AutoSignInStatus
    {
        /// <summary>No stored device or automatic sign-in is off.</summary>
        Skipped = 0,
        SignedIn,
        /// <summary>The remembered device was unusable; the sign-in panel should ask again.</summary>
        Expired,
        /// <summary>Network/server problem; the stored token is still valid.</summary>
        Failed,
    }

    public sealed class AutoSignInResult
    {
        public AutoSignInStatus Status { get; private set; }
        public HearthUser User { get; private set; }
        public Exception Error { get; private set; }

        public bool Succeeded { get { return Status == AutoSignInStatus.SignedIn; } }

        internal static AutoSignInResult Of(AutoSignInStatus status, HearthUser user, Exception error)
        {
            return new AutoSignInResult { Status = status, User = user, Error = error };
        }
    }

    /// <summary>
    /// The signed-in account and its remembered-device state. UI code only calls this;
    /// it never touches tokens, DPAPI or the HTTP client directly.
    /// </summary>
    public sealed class HearthAccount : IDisposable
    {
        private readonly HearthApiClient _api;
        private readonly HearthSession _session;
        private readonly string _statePath;
        private readonly string _deviceLabel;
        private bool _disposed;

        public HearthAccount(string serverUrl, string statePath, string deviceLabel = null)
        {
            if (string.IsNullOrWhiteSpace(serverUrl)) throw new ArgumentNullException("serverUrl");
            if (string.IsNullOrEmpty(statePath)) throw new ArgumentNullException("statePath");

            ServerUrl = NormalizeServerUrl(serverUrl);
            _statePath = statePath;
            _deviceLabel = string.IsNullOrWhiteSpace(deviceLabel)
                ? Environment.MachineName + " (Hearth Live Messenger)"
                : deviceLabel;

            _api = new HearthApiClient(ServerUrl);
            _session = new HearthSession(_api, "wlm-" + Truncate(Environment.MachineName, 60));
            Settings = SignInStore.Load(statePath);
        }

        public string ServerUrl { get; private set; }
        public SavedSignIn Settings { get; private set; }
        public HearthSession Session { get { return _session; } }
        public HearthUser Me { get { return _session.Me ?? _api.Me; } }
        public bool IsAuthenticated { get { return _api.IsAuthenticated; } }

        /// <summary>
        /// Password sign-in, then apply the remember-me choices. The token is only
        /// rotated/minted after authentication succeeded, so a failed attempt never
        /// disturbs a working remembered device.
        /// </summary>
        public async Task<HearthUser> SignInAsync(string username, string password,
            bool rememberUsername, bool rememberPassword, bool signInAutomatically,
            string code = null, CancellationToken ct = default(CancellationToken))
        {
            ThrowIfDisposed();
            username = (username ?? string.Empty).Trim();
            if (username.Length == 0) throw new ArgumentException("username is required", "username");
            if (password == null) throw new ArgumentException("password is required", "password");

            rememberUsername = rememberUsername || rememberPassword || signInAutomatically;
            rememberPassword = rememberPassword || signInAutomatically;

            var user = await _session.SignInAsync(username, password, code, ct).ConfigureAwait(false);

            var sameAccount = string.Equals(Settings.Username, username, StringComparison.OrdinalIgnoreCase)
                              && string.Equals(Settings.ServerUrl, ServerUrl, StringComparison.OrdinalIgnoreCase);
            var hadDevice = sameAccount && Settings.HasRememberedDevice;

            Settings.ServerUrl = ServerUrl;
            Settings.Username = rememberUsername ? username : null;
            Settings.RememberUsername = rememberUsername;
            Settings.RememberPassword = rememberPassword;
            Settings.SignInAutomatically = signInAutomatically;

            if (rememberPassword && !hadDevice)
            {
                try
                {
                    var device = await _session.RememberDeviceAsync(_deviceLabel, ct).ConfigureAwait(false);
                    Settings.DeviceId = device.Id;
                    Settings.ProtectedToken = SignInStore.Protect(device.Token);
                }
                catch (Exception)
                {
                    // The session is valid; only the convenience of remembering it failed.
                    Settings.DeviceId = null;
                    Settings.ProtectedToken = null;
                    Settings.SignInAutomatically = false;
                }
            }
            else if (!rememberPassword)
            {
                await ForgetDeviceOnServerAsync().ConfigureAwait(false);
                Settings.DeviceId = null;
                Settings.ProtectedToken = null;
            }

            Save();
            return user;
        }

        /// <summary>
        /// Trades the stored single-use secret for a session. On success the rotated
        /// secret is written immediately: the old one stops working server-side.
        /// </summary>
        public async Task<AutoSignInResult> TryAutoSignInAsync(CancellationToken ct = default(CancellationToken))
        {
            ThrowIfDisposed();
            if (!Settings.SignInAutomatically || !Settings.HasRememberedDevice)
                return AutoSignInResult.Of(AutoSignInStatus.Skipped, null, null);

            string token;
            try
            {
                token = SignInStore.Unprotect(Settings.ProtectedToken);
            }
            catch (Exception ex)
            {
                ClearRememberedDevice();
                Save();
                return AutoSignInResult.Of(AutoSignInStatus.Expired, null, ex);
            }

            try
            {
                var rotated = await _session.RememberSignInAsync(Settings.DeviceId, token, ct).ConfigureAwait(false);
                Settings.ProtectedToken = SignInStore.Protect(rotated.Token);
                Save();
                return AutoSignInResult.Of(AutoSignInStatus.SignedIn, Me, null);
            }
            catch (HearthException ex) when (ex.IsUnauthorized)
            {
                // Used elsewhere, forgotten on the server, or past its 90-day life.
                ClearRememberedDevice();
                Save();
                return AutoSignInResult.Of(AutoSignInStatus.Expired, null, ex);
            }
            catch (HearthException ex) when (ex.IsRateLimited)
            {
                return AutoSignInResult.Of(AutoSignInStatus.Failed, null, ex);
            }
            catch (Exception ex)
            {
                return AutoSignInResult.Of(AutoSignInStatus.Failed, null, ex);
            }
        }

        /// <summary>Ends the session but keeps the remembered device for the next launch.</summary>
        public async Task SignOutAsync(CancellationToken ct = default(CancellationToken))
        {
            ThrowIfDisposed();
            try
            {
                await _api.LogoutAsync(ct).ConfigureAwait(false);
            }
            catch (Exception)
            {
                // The local session is gone either way.
            }
            finally
            {
                await _session.StopAsync().ConfigureAwait(false);
            }
        }

        /// <summary>Removes this device's secret locally and on the server.</summary>
        public async Task ForgetRememberedDeviceAsync(CancellationToken ct = default(CancellationToken))
        {
            ThrowIfDisposed();
            await ForgetDeviceOnServerAsync(ct).ConfigureAwait(false);
            ClearRememberedDevice();
            Save();
        }

        private async Task ForgetDeviceOnServerAsync(CancellationToken ct = default(CancellationToken))
        {
            var id = Settings.DeviceId;
            if (string.IsNullOrEmpty(id)) return;

            string token = null;
            try
            {
                if (!string.IsNullOrEmpty(Settings.ProtectedToken))
                    token = SignInStore.Unprotect(Settings.ProtectedToken);
            }
            catch (Exception)
            {
            }

            try
            {
                await _api.ForgetDeviceAsync(id, token, ct).ConfigureAwait(false);
            }
            catch (HearthException)
            {
            }
            catch (HttpRequestException)
            {
            }
            catch (OperationCanceledException)
            {
            }
        }

        private void ClearRememberedDevice()
        {
            Settings.DeviceId = null;
            Settings.ProtectedToken = null;
            Settings.RememberPassword = false;
            Settings.SignInAutomatically = false;
        }

        private void Save()
        {
            try
            {
                SignInStore.Save(_statePath, Settings);
            }
            catch (Exception)
            {
                // Remembering is best effort; never turn a successful sign-in into a failure.
            }
        }

        private static string NormalizeServerUrl(string serverUrl)
        {
            var parsed = new Uri(serverUrl, UriKind.Absolute);
            var text = parsed.GetLeftPart(UriPartial.Authority);
            var path = parsed.AbsolutePath.TrimEnd('/');
            return string.IsNullOrEmpty(path) ? text : text + path;
        }

        private static string Truncate(string value, int length)
        {
            if (string.IsNullOrEmpty(value)) return "pc";
            return value.Length <= length ? value : value.Substring(0, length);
        }

        private void ThrowIfDisposed()
        {
            if (_disposed) throw new ObjectDisposedException("HearthAccount");
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            _session.Dispose();
        }
    }
}
