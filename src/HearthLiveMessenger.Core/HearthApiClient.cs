using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// HTTP side of the Hearth contract (docs/API.md, server/src/routes.ts).
    /// Owns the hearth_session cookie, so the same instance also supplies the credential
    /// for the /ws upgrade via <see cref="SessionCookieValue"/>.
    /// </summary>
    public sealed partial class HearthApiClient : IDisposable, IE2eeApi
    {
        public static readonly TimeSpan JsonTimeout = TimeSpan.FromSeconds(100);
        public static readonly TimeSpan UploadTimeout = TimeSpan.FromMinutes(30);

        static HearthApiClient()
        {
            // Stock Windows 7 SP1 negotiates TLS 1.0 by default. call.cdsrv.com is TLS 1.2.
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            ServicePointManager.DefaultConnectionLimit = 8;
        }

        private readonly HttpClient _http;
        private readonly CookieContainer _cookies;
        private readonly Uri _base;
        private readonly string _userAgent;

        public HearthApiClient(string baseUrl, string userAgent = "HearthLiveMessenger/0.1 (net48; win7)")
        {
            if (string.IsNullOrWhiteSpace(baseUrl)) throw new ArgumentNullException("baseUrl");
            if (!baseUrl.EndsWith("/", StringComparison.Ordinal)) baseUrl += "/";
            _base = new Uri(baseUrl, UriKind.Absolute);
            _userAgent = userAgent;
            _cookies = new CookieContainer();
            var handler = new HttpClientHandler
            {
                CookieContainer = _cookies,
                UseCookies = true,
                AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate,
            };
            // Timeouts are applied per request so that a 200 MB upload is not killed at 100 s.
            _http = new HttpClient(handler) { Timeout = Timeout.InfiniteTimeSpan };
            _http.DefaultRequestHeaders.UserAgent.ParseAdd(userAgent);
            _http.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        }

        public Uri BaseUri { get { return _base; } }
        public HearthUser Me { get; private set; }
        public bool IsAuthenticated { get { return SessionCookieValue != null; } }

        public string SessionCookieValue
        {
            get
            {
                var cookie = _cookies.GetCookies(_base)["hearth_session"];
                return cookie == null ? null : cookie.Value;
            }
        }

        /// <summary>Restores a session carried over from a previous run (remember-device flows aside).</summary>
        public void SetSessionCookie(string value)
        {
            if (string.IsNullOrEmpty(value)) throw new ArgumentNullException("value");
            var cookie = new Cookie("hearth_session", value, "/", _base.Host)
            {
                HttpOnly = true,
                Secure = _base.Scheme == Uri.UriSchemeHttps,
            };
            _cookies.Add(_base, cookie);
        }

        public void ClearSession()
        {
            _cookies.SetCookies(_base, "hearth_session=; Path=/; Max-Age=0");
            Me = null;
        }

        // ---------------------------------------------------------------- server / auth

        public Task<ServerInfo> GetServerInfoAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<ServerInfo>("api/server/info", ct);
        }

        public Task<AuthConfig> GetAuthConfigAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<AuthConfig>("api/auth/config", ct);
        }

        public async Task<HearthUser> LoginAsync(string username, string password, string code = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new LoginRequest { Username = username, Password = password, Code = string.IsNullOrEmpty(code) ? null : code };
            var env = await PostJsonAsync<MeEnvelope>("api/auth/login", payload, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public async Task<HearthUser> GetMeAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<MeEnvelope>("api/auth/me", ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public async Task LogoutAsync(CancellationToken ct = default(CancellationToken))
        {
            try
            {
                await PostJsonAsync<object>("api/auth/logout", new { }, ct).ConfigureAwait(false);
            }
            finally
            {
                ClearSession();
            }
        }

        public Task<RememberedDevice> RememberDeviceAsync(string label = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = string.IsNullOrEmpty(label) ? new Dictionary<string, object>() : new Dictionary<string, object> { { "label", label } };
            return PostJsonAsync<RememberedDevice>("api/auth/remember", payload, ct);
        }

        /// <summary>Rotating single-use device token: the returned token replaces the one supplied.</summary>
        public async Task<RememberLoginResult> RememberLoginAsync(string id, string token, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "id", id }, { "token", token } };
            var result = await PostJsonAsync<RememberLoginResult>("api/auth/remember-login", payload, ct).ConfigureAwait(false);
            Me = result.User;
            return result;
        }

        public Task ForgetDeviceAsync(string id, string token = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "id", id } };
            if (!string.IsNullOrEmpty(token)) payload["token"] = token;
            return PostJsonAsync<object>("api/auth/forget", payload, ct);
        }

        /// <summary>Null arguments are omitted, so only the supplied profile fields change.</summary>
        public async Task<HearthUser> UpdateProfileAsync(string displayName = null, string statusMessage = null,
            string avatarColor = null, string wallpaper = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object>();
            if (displayName != null) payload["displayName"] = displayName;
            if (statusMessage != null) payload["statusMessage"] = statusMessage;
            if (avatarColor != null) payload["avatarColor"] = avatarColor;
            if (wallpaper != null) payload["wallpaper"] = wallpaper;

            var env = await PatchJsonAsync<MeEnvelope>("api/auth/me", payload, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public Task ChangePasswordAsync(string current, string next, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/auth/change-password", new { current = current, next = next }, ct);
        }

        public async Task<HearthUser> ChangeUsernameAsync(string password, string username, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<MeEnvelope>("api/auth/username", new { password = password, username = username }, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        // ---------------------------------------------------------------- media uploads

        public async Task<HearthUser> UploadAvatarAsync(Stream content, string fileName, string mimeType, CancellationToken ct = default(CancellationToken))
        {
            var env = await UploadAsync<MeEnvelope>("api/auth/avatar", content, fileName, mimeType, null, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public async Task<HearthUser> DeleteAvatarAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await DeleteJsonAsync<MeEnvelope>("api/auth/avatar", ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public async Task<HearthUser> UploadWallpaperAsync(Stream content, string fileName, string mimeType, CancellationToken ct = default(CancellationToken))
        {
            var env = await UploadAsync<MeEnvelope>("api/auth/wallpaper", content, fileName, mimeType, null, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        // ---------------------------------------------------------------- contacts

        public Task<ContactList> GetContactsAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<ContactList>("api/contacts", ct);
        }

        /// <summary>Always succeeds server-side, even for unknown users. Pass exactly one of username/code.</summary>
        public Task AddContactAsync(string username = null, string code = null, CancellationToken ct = default(CancellationToken))
        {
            if (string.IsNullOrEmpty(username) && string.IsNullOrEmpty(code))
                throw new ArgumentException("username or code is required");
            var payload = new Dictionary<string, object>();
            if (!string.IsNullOrEmpty(code)) payload["code"] = code;
            else payload["username"] = username;
            return PostJsonAsync<object>("api/contacts", payload, ct);
        }

        public Task AcceptContactAsync(string userId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/contacts/" + Escape(userId) + "/accept", new { }, ct);
        }

        /// <summary>Declines an incoming request, cancels an outgoing one, or unfriends.</summary>
        public Task RemoveContactAsync(string userId, CancellationToken ct = default(CancellationToken))
        {
            return DeleteJsonAsync<object>("api/contacts/" + Escape(userId), ct);
        }

        public async Task<List<HearthUser>> GetUsersAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<UsersEnvelope>("api/users", ct).ConfigureAwait(false);
            return env.Users ?? new List<HearthUser>();
        }

        /// <summary>Exact username or friend code. Rate limited to 40/min per account.</summary>
        public Task<LookupResult> LookupAsync(string query, CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<LookupResult>("api/users/lookup?q=" + Uri.EscapeDataString(query ?? string.Empty), ct);
        }

        /// <summary>LiveKit join credentials for a room call (api/rooms/:id/call/token).</summary>
        public Task<CallToken> GetCallTokenAsync(string roomId, string device = "wlm", CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<CallToken>("api/rooms/" + Escape(roomId) + "/call/token",
                new Dictionary<string, object> { { "device", device } }, ct);
        }

        public Task<FriendCode> GetFriendCodeAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<FriendCode>("api/friend-code", ct);
        }

        public Task<FriendCode> RegenerateFriendCodeAsync(CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<FriendCode>("api/friend-code", new { }, ct);
        }

        public async Task<List<UserCard>> GetBlocksAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<BlocksEnvelope>("api/blocks", ct).ConfigureAwait(false);
            return env.Blocked ?? new List<UserCard>();
        }

        public Task BlockAsync(string userId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/blocks", new { userId = userId }, ct);
        }

        public Task UnblockAsync(string userId, CancellationToken ct = default(CancellationToken))
        {
            return DeleteJsonAsync<object>("api/blocks/" + Escape(userId), ct);
        }

        public async Task<Room> OpenDirectMessageAsync(string userId, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<RoomEnvelope>("api/users/" + Escape(userId) + "/dm", new { }, ct).ConfigureAwait(false);
            return env.Room;
        }

        // ---------------------------------------------------------------- rooms

        public async Task<List<Room>> GetRoomsAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<RoomsEnvelope>("api/rooms", ct).ConfigureAwait(false);
            return env.Rooms ?? new List<Room>();
        }

        public async Task<Room> CreateRoomAsync(string name, string topic = null, IEnumerable<string> memberIds = null,
            bool? encrypted = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "name", name } };
            if (topic != null) payload["topic"] = topic;
            if (memberIds != null) payload["memberIds"] = new List<string>(memberIds);
            if (encrypted.HasValue) payload["encrypted"] = encrypted.Value;
            var env = await PostJsonAsync<RoomEnvelope>("api/rooms", payload, ct).ConfigureAwait(false);
            return env.Room;
        }

        public async Task<Room> UpdateRoomAsync(string roomId, string name = null, string topic = null,
            bool? encrypted = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object>();
            if (name != null) payload["name"] = name;
            if (topic != null) payload["topic"] = topic;
            if (encrypted.HasValue) payload["encrypted"] = encrypted.Value;
            var env = await PatchJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId), payload, ct).ConfigureAwait(false);
            return env.Room;
        }

        /// <summary>Mute a chat until the given time (milliseconds since 1970), or pass null to unmute. Stored on the server for the signed-in person.</summary>
        public async Task<Room> SetRoomMutedAsync(string roomId, long? untilMs, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "until", untilMs } };
            var env = await PostJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/mute", payload, ct).ConfigureAwait(false);
            return env.Room;
        }

        /// <summary>How much of a chat reaches me: "all", "mentions" or "none".</summary>
        public async Task<Room> SetRoomNotifyLevelAsync(string roomId, string level, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/notify", new { level = level }, ct).ConfigureAwait(false);
            return env.Room;
        }

        /// <summary>Hand a group to another member. Only its maker may.</summary>
        public async Task<Room> SetRoomOwnerAsync(string roomId, string userId, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/owner", new { userId = userId }, ct).ConfigureAwait(false);
            return env.Room;
        }

        /// <summary>A one-time invite code that lets a new person register on a server that asks for one.</summary>
        public async Task<string> CreateInviteAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<InviteEnvelope>("api/invites", new { }, ct).ConfigureAwait(false);
            return env.Code;
        }

        /// <summary>Create an account. The invite is only needed when the server's registration is by invitation.</summary>
        public async Task<HearthUser> RegisterAsync(string invite, string username, string displayName, string password, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "username", username }, { "displayName", displayName }, { "password", password } };
            if (!string.IsNullOrEmpty(invite)) payload["invite"] = invite;
            var env = await PostJsonAsync<MeEnvelope>("api/auth/register", payload, ct).ConfigureAwait(false);
            Me = env.User;
            return env.User;
        }

        public Task<TwoStepStatus> GetTwoStepAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<TwoStepStatus>("api/auth/2fa", ct);
        }

        public Task<TwoStepSetup> TwoStepSetupAsync(CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<TwoStepSetup>("api/auth/2fa/setup", new { }, ct);
        }

        public Task<TwoStepRecovery> TwoStepEnableAsync(string code, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<TwoStepRecovery>("api/auth/2fa/enable", new { code = code }, ct);
        }

        public Task TwoStepDisableAsync(string password, string code, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/auth/2fa/disable", new { password = password, code = code }, ct);
        }

        /// <summary>The page card for a link in a message, or null when the server found nothing to show.</summary>
        public async Task<LinkPreview> GetLinkPreviewAsync(string url, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<PreviewEnvelope>("api/preview", new { url = url }, ct).ConfigureAwait(false);
            return env == null ? null : env.Preview;
        }

        /// <summary>One crash report for the server's Crashes page. Sent only when the person has switched crash reports on.</summary>
        public Task SendCrashReportAsync(object report, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/crash-reports", report, ct);
        }

        // ---- end-to-end encryption: this device's key, the other devices, and the group key wrapped to each of them
        public Task<DeviceRegistration> E2eeRegisterDeviceAsync(string deviceId, string publicKey, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<DeviceRegistration>("api/e2ee/device", new { deviceId = deviceId, publicKey = publicKey }, ct);
        }

        public async Task<List<E2eeDevice>> GetE2eeDevicesAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<E2eeDevicesEnvelope>("api/e2ee/devices", ct).ConfigureAwait(false);
            return env == null || env.Devices == null ? new List<E2eeDevice>() : env.Devices;
        }

        public Task E2eeWrapAsync(string senderDevice, string recipientDevice, string keyId, WrapDto wrapped, CancellationToken ct = default(CancellationToken))
        {
            var payload = new
            {
                senderDevice = senderDevice, recipientDevice = recipientDevice, keyId = keyId,
                wrapped = new { eph = wrapped.Eph, n = wrapped.N, ct = wrapped.Ct },
            };
            return PostJsonAsync<object>("api/e2ee/wrap", payload, ct);
        }

        public Task<BackupKeyDto> GetBackupKeyAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<BackupKeyDto>("api/backup/key", ct);
        }

        public Task LeaveRoomAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/rooms/" + Escape(roomId) + "/leave", new { }, ct);
        }

        public Task<AddedMembers> AddMembersAsync(string roomId, IEnumerable<string> userIds, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<AddedMembers>("api/rooms/" + Escape(roomId) + "/members",
                new { userIds = new List<string>(userIds) }, ct);
        }

        public async Task<Room> RemoveMemberAsync(string roomId, string userId, CancellationToken ct = default(CancellationToken))
        {
            var env = await DeleteJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/members/" + Escape(userId), ct).ConfigureAwait(false);
            return env.Room;
        }

        public async Task<Room> UploadRoomAvatarAsync(string roomId, Stream content, string fileName, string mimeType,
            CancellationToken ct = default(CancellationToken))
        {
            var env = await UploadAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/avatar", content, fileName, mimeType, null, ct).ConfigureAwait(false);
            return env.Room;
        }

        public async Task<Room> DeleteRoomAvatarAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            var env = await DeleteJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/avatar", ct).ConfigureAwait(false);
            return env.Room;
        }

        public async Task<Room> ArchiveRoomAsync(string roomId, bool archived = true, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<RoomEnvelope>("api/rooms/" + Escape(roomId) + "/archive", new { archived = archived }, ct).ConfigureAwait(false);
            return env.Room;
        }

        // ---------------------------------------------------------------- messages

        public async Task<List<Message>> GetMessagesAsync(string roomId, long? before = null, int limit = 50,
            CancellationToken ct = default(CancellationToken))
        {
            var path = "api/rooms/" + Escape(roomId) + "/messages?limit=" + limit.ToString(CultureInfo.InvariantCulture);
            if (before.HasValue) path += "&before=" + before.Value.ToString(CultureInfo.InvariantCulture);
            var env = await GetJsonAsync<MessagesEnvelope>(path, ct).ConfigureAwait(false);
            return env.Messages ?? new List<Message>();
        }

        public async Task<Message> SendMessageAsync(string roomId, string body, string replyTo = null,
            CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "body", body } };
            if (!string.IsNullOrEmpty(replyTo)) payload["replyTo"] = replyTo;
            var env = await PostJsonAsync<MessageEnvelope>("api/rooms/" + Escape(roomId) + "/messages", payload, ct).ConfigureAwait(false);
            return env.Message;
        }

        public async Task<Message> EditMessageAsync(string messageId, string body, CancellationToken ct = default(CancellationToken))
        {
            var env = await PatchJsonAsync<MessageEnvelope>("api/messages/" + Escape(messageId), new { body = body }, ct).ConfigureAwait(false);
            return env.Message;
        }

        public Task DeleteMessageAsync(string messageId, CancellationToken ct = default(CancellationToken))
        {
            return DeleteJsonAsync<object>("api/messages/" + Escape(messageId), ct);
        }

        /// <summary>Toggles: posting the same emoji again removes it.</summary>
        public async Task<Message> ToggleReactionAsync(string messageId, string emoji, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<MessageEnvelope>("api/messages/" + Escape(messageId) + "/reactions", new { emoji = emoji }, ct).ConfigureAwait(false);
            return env.Message;
        }

        public async Task<List<Message>> TogglePinAsync(string messageId, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<PinsEnvelope>("api/messages/" + Escape(messageId) + "/pin", new { }, ct).ConfigureAwait(false);
            return env.Pinned ?? new List<Message>();
        }

        public async Task<Message> ForwardMessageAsync(string messageId, string roomId, CancellationToken ct = default(CancellationToken))
        {
            var env = await PostJsonAsync<MessageEnvelope>("api/messages/" + Escape(messageId) + "/forward", new { roomId = roomId }, ct).ConfigureAwait(false);
            return env.Message;
        }

        public Task MarkReadAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/rooms/" + Escape(roomId) + "/read", new { }, ct);
        }

        public Task NudgeAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<object>("api/rooms/" + Escape(roomId) + "/nudge", new { }, ct);
        }

        /// <summary>Multipart upload. The stream is left open; the request is disposed after the call.</summary>
        public async Task<Message> UploadAttachmentAsync(string roomId, Stream content, string fileName, string mimeType,
            string caption = null, bool encrypted = false, string envelope = null, CancellationToken ct = default(CancellationToken))
        {
            var fields = new Dictionary<string, string>();
            if (caption != null) fields["body"] = caption;
            if (encrypted)
            {
                fields["encrypted"] = "1";
                if (envelope != null) fields["envelope"] = envelope;
            }
            var env = await UploadAsync<MessageEnvelope>("api/rooms/" + Escape(roomId) + "/attachments",
                content, fileName, mimeType, fields, ct).ConfigureAwait(false);
            return env.Message;
        }

        /// <summary>Newest first, includes messageId/userId (unlike Message.attachments).</summary>
        public async Task<List<MediaItem>> GetMediaAsync(string roomId, long? before = null, int limit = 60,
            CancellationToken ct = default(CancellationToken))
        {
            var path = "api/rooms/" + Escape(roomId) + "/media?limit=" + limit.ToString(CultureInfo.InvariantCulture);
            if (before.HasValue) path += "&before=" + before.Value.ToString(CultureInfo.InvariantCulture);
            var env = await GetJsonAsync<MediaEnvelope>(path, ct).ConfigureAwait(false);
            return env.Media ?? new List<MediaItem>();
        }

        /// <summary>Global search across every room you belong to; server caps at 60 hits.</summary>
        public async Task<List<SearchHit>> SearchAsync(string query, CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<SearchEnvelope>("api/search?q=" + Uri.EscapeDataString(query ?? string.Empty), ct).ConfigureAwait(false);
            return env.Results ?? new List<SearchHit>();
        }

        public Task<byte[]> DownloadAttachmentAsync(string attachmentId, bool asDownload = false, CancellationToken ct = default(CancellationToken))
        {
            var path = "api/attachments/" + Escape(attachmentId);
            if (asDownload) path += "?download=1";
            return GetBytesAsync(path, ct);
        }

        public Task<byte[]> GetBytesAsync(string relativePath, CancellationToken ct = default(CancellationToken))
        {
            return GetBytesAsync(relativePath, null, ct);
        }

        /// <summary>Optional single byte range, e.g. "bytes=0-1023" for resumable downloads.</summary>
        public async Task<byte[]> GetBytesAsync(string relativePath, string rangeHeader, CancellationToken ct)
        {
            var request = new HttpRequestMessage(HttpMethod.Get, BuildUri(relativePath));
            if (!string.IsNullOrEmpty(rangeHeader))
                request.Headers.Range = RangeHeaderValue.Parse(rangeHeader);
            using (var cts = CancellationTokenSource.CreateLinkedTokenSource(ct))
            {
                cts.CancelAfter(JsonTimeout);
                using (request)
                using (var resp = await _http.SendAsync(request, cts.Token).ConfigureAwait(false))
                {
                    if (!resp.IsSuccessStatusCode)
                        throw await BuildExceptionAsync(resp).ConfigureAwait(false);
                    return await resp.Content.ReadAsByteArrayAsync().ConfigureAwait(false);
                }
            }
        }

        // ---------------------------------------------------------------- backups kept on the server

        /// <summary>The files in this person's backup folder on the server, and how much room is left.</summary>
        public async Task<ServerBackupList> ListServerBackupsAsync(CancellationToken ct = default(CancellationToken))
        {
            return await GetJsonAsync<ServerBackupList>("api/backup/files", ct).ConfigureAwait(false) ?? new ServerBackupList();
        }

        public async Task PutServerBackupAsync(string name, System.IO.Stream content, CancellationToken ct = default(CancellationToken))
        {
            var request = new HttpRequestMessage(HttpMethod.Put, BuildUri("api/backup/files/" + Escape(name)));
            request.Content = new StreamContent(content, 81920);
            request.Content.Headers.ContentType = new MediaTypeHeaderValue("application/octet-stream");
            using (request)
            using (var resp = await _http.SendAsync(request, ct).ConfigureAwait(false))
            {
                if (!resp.IsSuccessStatusCode) throw await BuildExceptionAsync(resp).ConfigureAwait(false);
            }
        }

        public async Task GetServerBackupAsync(string name, System.IO.Stream to, CancellationToken ct = default(CancellationToken))
        {
            using (var request = new HttpRequestMessage(HttpMethod.Get, BuildUri("api/backup/files/" + Escape(name))))
            using (var resp = await _http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
            {
                if (!resp.IsSuccessStatusCode) throw await BuildExceptionAsync(resp).ConfigureAwait(false);
                await (await resp.Content.ReadAsStreamAsync().ConfigureAwait(false)).CopyToAsync(to).ConfigureAwait(false);
            }
        }

        public Task DeleteServerBackupAsync(string name, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync<object>(new HttpRequestMessage(HttpMethod.Delete, BuildUri("api/backup/files/" + Escape(name))), null, ct);
        }

        // ---------------------------------------------------------------- transport

        private async Task<T> GetJsonAsync<T>(string path, CancellationToken ct)
        {
            var request = new HttpRequestMessage(HttpMethod.Get, BuildUri(path));
            return await SendAsync<T>(request, null, ct).ConfigureAwait(false);
        }

        private Task<T> PostJsonAsync<T>(string path, object payload, CancellationToken ct)
        {
            return SendAsync<T>(JsonRequest(HttpMethod.Post, path, payload), null, ct);
        }

        private Task<T> PatchJsonAsync<T>(string path, object payload, CancellationToken ct)
        {
            return SendAsync<T>(JsonRequest(new HttpMethod("PATCH"), path, payload), null, ct);
        }

        private Task<T> DeleteJsonAsync<T>(string path, CancellationToken ct)
        {
            return SendAsync<T>(new HttpRequestMessage(HttpMethod.Delete, BuildUri(path)), null, ct);
        }

        private async Task<T> UploadAsync<T>(string path, Stream content, string fileName, string mimeType,
            IDictionary<string, string> fields, CancellationToken ct)
        {
            if (content == null) throw new ArgumentNullException("content");
            var multipart = new MultipartFormDataContent();
            var file = new StreamContent(new NonClosingStream(content));
            file.Headers.ContentType = new MediaTypeHeaderValue(string.IsNullOrEmpty(mimeType) ? "application/octet-stream" : mimeType);
            multipart.Add(file, "file", string.IsNullOrEmpty(fileName) ? "upload.bin" : fileName);

            if (fields != null)
            {
                foreach (var pair in fields)
                {
                    if (pair.Value == null) continue;
                    multipart.Add(new StringContent(pair.Value, Encoding.UTF8), pair.Key);
                }
            }

            var request = new HttpRequestMessage(HttpMethod.Post, BuildUri(path)) { Content = multipart };
            return await SendAsync<T>(request, UploadTimeout, ct).ConfigureAwait(false);
        }

        private HttpRequestMessage JsonRequest(HttpMethod method, string path, object payload)
        {
            var request = new HttpRequestMessage(method, BuildUri(path));
            if (payload != null)
                request.Content = new StringContent(HearthJson.Write(payload), Encoding.UTF8, "application/json");
            return request;
        }

        private async Task<T> SendAsync<T>(HttpRequestMessage request, TimeSpan? timeout, CancellationToken ct)
        {
            using (var cts = CancellationTokenSource.CreateLinkedTokenSource(ct))
            {
                cts.CancelAfter(timeout ?? JsonTimeout);
                using (request)
                using (var response = await _http.SendAsync(request, cts.Token).ConfigureAwait(false))
                {
                    var text = response.Content == null ? string.Empty : await response.Content.ReadAsStringAsync().ConfigureAwait(false);
                    if (!response.IsSuccessStatusCode)
                        throw BuildException(response, text);

                    if (typeof(T) == typeof(object)) return default(T);
                    if (typeof(T) == typeof(string)) return (T)(object)text;
                    if (string.IsNullOrWhiteSpace(text)) return default(T);
                    return HearthJson.Read<T>(text);
                }
            }
        }

        private Uri BuildUri(string relativePath)
        {
            if (string.IsNullOrEmpty(relativePath)) return _base;
            return new Uri(_base, relativePath);
        }

        private static string Escape(string value)
        {
            return Uri.EscapeDataString(value ?? string.Empty);
        }

        private static HearthException BuildException(HttpResponseMessage response, string text)
        {
            ErrorBody body = null;
            try
            {
                if (!string.IsNullOrWhiteSpace(text)) body = HearthJson.Read<ErrorBody>(text);
            }
            catch (JsonException)
            {
                // Fastify's own failures use {statusCode,error,message}; keep the raw text.
            }
            catch (ArgumentException)
            {
            }

            var message = body != null ? body.BestMessage : null;
            if (string.IsNullOrWhiteSpace(message)) message = text;
            if (string.IsNullOrWhiteSpace(message)) message = response.ReasonPhrase;

            int? retryAfter = null;
            if (response.Headers.RetryAfter != null)
            {
                if (response.Headers.RetryAfter.Delta.HasValue)
                    retryAfter = (int)response.Headers.RetryAfter.Delta.Value.TotalSeconds;
                else if (response.Headers.RetryAfter.Date.HasValue)
                {
                    var seconds = (response.Headers.RetryAfter.Date.Value - DateTimeOffset.UtcNow).TotalSeconds;
                    retryAfter = seconds < 0 ? 0 : (int)seconds;
                }
            }

            return new HearthException(message, response.StatusCode, body, retryAfter);
        }

        private static async Task<HearthException> BuildExceptionAsync(HttpResponseMessage response)
        {
            var text = response.Content == null ? string.Empty : await response.Content.ReadAsStringAsync().ConfigureAwait(false);
            return BuildException(response, text);
        }

        public void Dispose()
        {
            _http.Dispose();
        }

        /// <summary>StreamContent disposes its stream; uploads must not close the caller's file handle.</summary>
        private sealed class NonClosingStream : Stream
        {
            private readonly Stream _inner;
            public NonClosingStream(Stream inner) { _inner = inner; }

            public override bool CanRead { get { return _inner.CanRead; } }
            public override bool CanSeek { get { return _inner.CanSeek; } }
            public override bool CanWrite { get { return _inner.CanWrite; } }
            public override long Length { get { return _inner.Length; } }
            public override long Position
            {
                get { return _inner.Position; }
                set { _inner.Position = value; }
            }

            public override void Flush() { _inner.Flush(); }
            public override int Read(byte[] buffer, int offset, int count) { return _inner.Read(buffer, offset, count); }
            public override long Seek(long offset, SeekOrigin origin) { return _inner.Seek(offset, origin); }
            public override void SetLength(long value) { _inner.SetLength(value); }
            public override void Write(byte[] buffer, int offset, int count) { _inner.Write(buffer, offset, count); }

            protected override void Dispose(bool disposing)
            {
                // Deliberately does not dispose _inner.
                base.Dispose(disposing);
            }
        }
    }

    public sealed class HearthException : Exception
    {
        public HttpStatusCode StatusCode { get; private set; }
        public bool NeedsTwoFactor { get; private set; }
        public int? RetryAfterSeconds { get; private set; }
        public ErrorBody Body { get; private set; }

        public HearthException(string message, HttpStatusCode statusCode, ErrorBody body, int? retryAfterSeconds)
            : base(message)
        {
            StatusCode = statusCode;
            Body = body;
            RetryAfterSeconds = retryAfterSeconds;
            NeedsTwoFactor = body != null && body.Needs2Fa == true;
        }

        /// <summary>Non-writable cluster node: retry against <see cref="ServingUrl"/> after RetryAfterSeconds.</summary>
        public bool IsStandby
        {
            get { return StatusCode == HttpStatusCode.ServiceUnavailable && Body != null && Body.Error == "standby"; }
        }

        public string ServingUrl { get { return Body == null ? null : Body.Serving; } }
        public string MainUrl { get { return Body == null ? null : Body.Main; } }

        public bool IsRateLimited { get { return StatusCode == (HttpStatusCode)429; } }
        public bool IsUnauthorized { get { return StatusCode == HttpStatusCode.Unauthorized; } }

        public static HearthException FromBody(HttpStatusCode code, string text)
        {
            ErrorBody body = null;
            try
            {
                if (!string.IsNullOrWhiteSpace(text)) body = HearthJson.Read<ErrorBody>(text);
            }
            catch (JsonException)
            {
            }
            catch (ArgumentException)
            {
            }
            var message = body != null ? body.BestMessage : null;
            if (string.IsNullOrWhiteSpace(message)) message = text;
            return new HearthException(message, code, body, null);
        }
    }
}
