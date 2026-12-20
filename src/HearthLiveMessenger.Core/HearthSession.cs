using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// Ties the HTTP and realtime halves together: session state, per-room transcripts,
    /// event fan-out, and the reconnect/backfill rule. The UI subscribes to the events here;
    /// it never talks to the socket directly.
    /// </summary>
    public sealed class HearthSession : IDisposable
    {
        private readonly HearthApiClient _api;
        private readonly Dictionary<string, MessageStore> _stores =
            new Dictionary<string, MessageStore>(StringComparer.Ordinal);
        private readonly HashSet<string> _openRooms = new HashSet<string>(StringComparer.Ordinal);
        private readonly HashSet<string> _historyLoaded = new HashSet<string>(StringComparer.Ordinal);
        private readonly object _gate = new object();
        private readonly List<Room> _rooms = new List<Room>();
        private HearthRealtime _realtime;
        private bool _disposed;
        private int _resyncing;

        public HearthSession(HearthApiClient api, string deviceId = "win7")
        {
            if (api == null) throw new ArgumentNullException("api");
            _api = api;
            DeviceId = string.IsNullOrEmpty(deviceId) ? "win7" : deviceId;
        }

        public HearthApiClient Api { get { return _api; } }

        /// <summary>End-to-end encryption for this device. Set by the client once a key store exists; null means no encryption support.</summary>
        public E2ee E2ee { get; set; }

        private Room FindRoom(string roomId)
        {
            lock (_gate) { return _rooms.Find(r => r.Id == roomId); }
        }

        /// <summary>Turns an encrypted body into readable text in place. A message this device cannot open yet says so instead of showing ciphertext.</summary>
        private void Unseal(Message message)
        {
            if (message == null || E2ee == null) return;
            if (message.ReplyTo != null && E2ee.IsEncrypted(message.ReplyTo.Body))
                message.ReplyTo.Body = E2ee.DecryptText(message.RoomId, message.ReplyTo.Body) ?? LockedText;
            if (!E2ee.IsEncrypted(message.Body)) return;
            var text = E2ee.DecryptText(message.RoomId, message.Body);
            message.Locked = text == null;
            message.Body = text ?? LockedText;
        }

        /// <summary>Sends a file. In an encrypted chat the bytes are sealed first, so the server only stores ciphertext.</summary>
        public async Task<Message> SendFileAsync(string roomId, System.IO.Stream content, string fileName, string mimeType,
            string caption = null, CancellationToken ct = default(CancellationToken))
        {
            var room = FindRoom(roomId);
            if (room == null || !room.Encrypted)
                return await _api.UploadAttachmentAsync(roomId, content, fileName, mimeType, caption, false, null, ct).ConfigureAwait(false);
            if (E2ee == null || !E2ee.Ready)
                throw new InvalidOperationException("This chat is end-to-end encrypted and this computer does not have the key yet.");
            var buffer = new System.IO.MemoryStream();
            content.CopyTo(buffer);
            string envelope;
            var sealedBytes = E2ee.SealFile(roomId, buffer.ToArray(), mimeType, out envelope);
            return await _api.UploadAttachmentAsync(roomId, new System.IO.MemoryStream(sealedBytes), fileName, "application/octet-stream",
                caption, true, envelope, ct).ConfigureAwait(false);
        }

        /// <summary>Downloads an attachment and, when it is encrypted, opens it. Returns null when this computer has no key for it.</summary>
        public async Task<byte[]> DownloadAttachmentAsync(string roomId, Attachment attachment, CancellationToken ct = default(CancellationToken))
        {
            var bytes = await _api.DownloadAttachmentAsync(attachment.Id, false, ct).ConfigureAwait(false);
            if (!attachment.IsEncrypted) return bytes;
            return E2ee == null ? null : E2ee.OpenFile(roomId, attachment.Envelope, bytes);
        }

        /// <summary>The words of a message body: decrypted when it is encrypted and this computer has the key, else the stored text (or the locked notice).</summary>
        public string Readable(string roomId, string body)
        {
            if (E2ee == null || !E2ee.IsEncrypted(body)) return body;
            return E2ee.DecryptText(roomId, body) ?? LockedText;
        }

        public const string LockedText = "Encrypted message. This computer cannot read it yet.";
        public string DeviceId { get; private set; }
        public HearthUser Me { get; private set; }
        public HearthRealtime Realtime { get { return _realtime; } }
        public RealtimeState ConnectionState { get { return _realtime == null ? RealtimeState.Idle : _realtime.State; } }

        /// <summary>Everything the server returned, including archived rooms. Filter with <see cref="VisibleRooms"/>.</summary>
        public IReadOnlyList<Room> Rooms
        {
            get { lock (_gate) { return _rooms.ToList(); } }
        }

        public IEnumerable<Room> VisibleRooms
        {
            get { return Rooms.Where(r => !r.Archived); }
        }

        /// <summary>Connected users snapshot from the last ready frame.</summary>
        public IReadOnlyList<HearthUser> Online { get; private set; }

        public IReadOnlyList<CallState> ActiveCalls { get; private set; }

        // ---------------------------------------------------------------- events

        public event Action<HearthUser, IReadOnlyList<HearthUser>, IReadOnlyList<CallState>> Ready;
        public event Action<Message> MessageAdded;
        public event Action<Message> MessageUpdated;
        public event Action<string, string> MessageRemoved;          // roomId, messageId
        public event Action<Room> RoomChanged;
        public event Action<string> RoomRemoved;                      // roomId
        public event Action<string, string> RoomEventLine;            // roomId, text
        public event Action<IReadOnlyList<Room>> RoomsReloaded;
        public event Action ContactsChanged;
        public event Action<HearthUser> PresenceChanged;
        public event Action<string, string, bool> TypingChanged;      // roomId, userId, typing
        public event Action<string, string> Nudged;                   // roomId, fromUserId
        public event Action<string, IReadOnlyList<Message>> PinsChanged;
        public event Action<string, string, long> ReadChanged;        // roomId, userId, at
        public event Action<RealtimeState> ConnectionChanged;
        public event Action<string> Demoted;
        public event Action<Exception> Faulted;
        public event Action<int> Resynced;                            // messages merged after reconnect

        // ---------------------------------------------------------------- lifecycle

        /// <summary>Sign in over HTTP, then open the socket and wait for the ready frame.</summary>
        public async Task<HearthUser> SignInAsync(string username, string password, string code = null,
            CancellationToken ct = default(CancellationToken))
        {
            var user = await _api.LoginAsync(username, password, code, ct).ConfigureAwait(false);
            Me = user;
            await StartAsync(ct).ConfigureAwait(false);
            return user;
        }

        public async Task StartAsync(CancellationToken ct = default(CancellationToken))
        {
            ThrowIfDisposed();
            if (_realtime != null) return;

            var realtime = new HearthRealtime(_api.BaseUri, () => _api.SessionCookieValue, DeviceId);
            realtime.EventReceived += OnRealtimeEvent;
            realtime.Reopened += OnReopened;
            realtime.StateChanged += OnRealtimeState;
            realtime.Demoted += reason => Raise(Demoted, reason);
            realtime.Faulted += ex => Raise(Faulted, ex);
            _realtime = realtime;

            await realtime.ConnectAsync(ct).ConfigureAwait(false);
        }

        public async Task StopAsync()
        {
            var realtime = _realtime;
            if (realtime == null) return;
            _realtime = null;
            await Task.Run(() => realtime.Dispose()).ConfigureAwait(false);
            raiseState(RealtimeState.Closed);
        }

        // ---------------------------------------------------------------- rooms and history

        public MessageStore StoreFor(string roomId)
        {
            if (string.IsNullOrEmpty(roomId)) throw new ArgumentNullException("roomId");
            lock (_gate)
            {
                MessageStore store;
                if (!_stores.TryGetValue(roomId, out store))
                {
                    store = new MessageStore();
                    _stores[roomId] = store;
                }
                return store;
            }
        }

        public async Task RefreshRoomsAsync(CancellationToken ct = default(CancellationToken))
        {
            var rooms = await _api.GetRoomsAsync(ct).ConfigureAwait(false);
            lock (_gate)
            {
                _rooms.Clear();
                _rooms.AddRange(rooms);
            }
            Raise(RoomsReloaded, (IReadOnlyList<Room>)Rooms);
        }

        /// <summary>
        /// Opens a room for the UI: subscribes (for compatibility), loads the newest page if the
        /// transcript is empty, otherwise backfills anything newer, and marks it read.
        /// </summary>
        public async Task<MessageStore> OpenRoomAsync(string roomId, CancellationToken ct = default(CancellationToken))
        {
            var store = StoreFor(roomId);
            lock (_gate) { _openRooms.Add(roomId); }

            if (_realtime != null && _realtime.IsOpen)
            {
                try { await _realtime.SubscribeAsync(roomId, ct).ConfigureAwait(false); }
                catch (InvalidOperationException) { }
            }

            // A message that arrives live for a room nobody has opened yet lands in its store too.
            // Opening the room then found the store non-empty and fetched only what was newer than
            // that message, so the chat showed it alone with none of the history before it.
            bool historyLoaded;
            lock (_gate) { historyLoaded = _historyLoaded.Contains(roomId); }
            if (store.IsEmpty || !historyLoaded)
                await LoadIntoAsync(roomId, store, null, 1, ct).ConfigureAwait(false);
            else
                await LoadIntoAsync(roomId, store, store.NewestAt, 20, ct).ConfigureAwait(false);
            lock (_gate) { _historyLoaded.Add(roomId); }

            try { await _api.MarkReadAsync(roomId, ct).ConfigureAwait(false); }
            catch (HearthException) { }
            catch (System.Net.Http.HttpRequestException) { }

            return store;
        }

        public void CloseRoom(string roomId)
        {
            lock (_gate) { _openRooms.Remove(roomId); }
        }

        /// <summary>Loads one page forward of an older boundary for scroll-up paging.</summary>
        public async Task<List<Message>> LoadOlderAsync(string roomId, int pageSize = 50,
            CancellationToken ct = default(CancellationToken))
        {
            var store = StoreFor(roomId);
            var oldest = store.OldestAt;
            var page = await _api.GetMessagesAsync(roomId, oldest, pageSize, ct).ConfigureAwait(false);
            foreach (var message in page) { Unseal(message); store.AddOrUpdate(message); }
            return page;
        }

        public async Task<Message> SendMessageAsync(string roomId, string body, string replyTo = null,
            CancellationToken ct = default(CancellationToken))
        {
            var room = FindRoom(roomId);
            var wire = room != null && room.Encrypted && E2ee != null && E2ee.Ready ? E2ee.EncryptText(roomId, body) : body;
            if (room != null && room.Encrypted && wire == body)
                throw new InvalidOperationException("This chat is end-to-end encrypted and this computer does not have the key yet.");
            var message = await _api.SendMessageAsync(roomId, wire, replyTo, ct).ConfigureAwait(false);
            if (message != null)
            {
                Unseal(message);
                bool added = StoreFor(roomId).AddOrUpdate(message);
                if (added) Raise(MessageAdded, message);
            }
            return message;
        }

        public Task SetPresenceAsync(string status, string statusMessage,
            CancellationToken ct = default(CancellationToken))
        {
            if (!PresenceStatus.IsSettable(status))
                throw new ArgumentException("status must be online, away, busy or invisible", "status");
            if (_realtime == null) throw new InvalidOperationException("realtime channel is not started");
            return _realtime.SetPresenceAsync(status, statusMessage, ct);
        }

        // ---------------------------------------------------------------- remember device

        public Task<RememberedDevice> RememberDeviceAsync(string label = null, CancellationToken ct = default(CancellationToken))
        {
            return _api.RememberDeviceAsync(label, ct);
        }

        /// <summary>Signs in with a stored device token and returns the rotated replacement.</summary>
        public async Task<RememberedDevice> RememberSignInAsync(string id, string token,
            CancellationToken ct = default(CancellationToken))
        {
            var result = await _api.RememberLoginAsync(id, token, ct).ConfigureAwait(false);
            Me = result.User;
            await StartAsync(ct).ConfigureAwait(false);
            return new RememberedDevice { Id = id, Token = result.Token };
        }

        // ---------------------------------------------------------------- realtime handling

        private void OnRealtimeEvent(RealtimeEvent ev)
        {
            switch (ev.Kind)
            {
                case RealtimeEventKind.Ready:
                {
                    var me = ev.Me;
                    if (me != null) Me = me;
                    Online = ev.Online ?? new List<HearthUser>();
                    ActiveCalls = ev.Calls ?? new List<CallState>();
                    Raise(Ready, Me, Online, ActiveCalls);
                    break;
                }

                case RealtimeEventKind.Message:
                {
                    var message = ev.Message;
                    if (message == null) break;
                    Unseal(message);
                    bool added = StoreFor(message.RoomId).AddOrUpdate(message);
                    if (added) Raise(MessageAdded, message);
                    break;
                }

                case RealtimeEventKind.MessageUpdated:
                {
                    var message = ev.Message;
                    if (message == null) break;
                    Unseal(message);
                    StoreFor(message.RoomId).AddOrUpdate(message);
                    Raise(MessageUpdated, message);
                    break;
                }

                case RealtimeEventKind.MessageDeleted:
                {
                    var roomId = ev.RoomId;
                    var id = ev.Id;
                    if (string.IsNullOrEmpty(roomId) || string.IsNullOrEmpty(id)) break;
                    StoreFor(roomId).Remove(id);
                    Raise(MessageRemoved, roomId, id);
                    break;
                }

                case RealtimeEventKind.Pins:
                {
                    var pinned = ev.Pinned ?? new List<Message>();
                    Raise(PinsChanged, ev.RoomId, (IReadOnlyList<Message>)pinned);
                    break;
                }

                case RealtimeEventKind.Read:
                {
                    Raise(ReadChanged, ev.RoomId, ev.UserId, ev.At ?? 0L);
                    break;
                }

                case RealtimeEventKind.Typing:
                {
                    Raise(TypingChanged, ev.RoomId, ev.UserId, ev.Typing ?? false);
                    break;
                }

                case RealtimeEventKind.Nudge:
                {
                    Raise(Nudged, ev.RoomId, ev.UserId);
                    break;
                }

                case RealtimeEventKind.RoomUpdated:
                {
                    var room = ev.Room;
                    if (room == null) break;
                    UpsertRoom(room);
                    Raise(RoomChanged, room);
                    break;
                }

                case RealtimeEventKind.RoomRemoved:
                {
                    var roomId = ev.RoomId;
                    if (string.IsNullOrEmpty(roomId)) break;
                    lock (_gate)
                    {
                        _rooms.RemoveAll(r => r.Id == roomId);
                        _stores.Remove(roomId);
                        _openRooms.Remove(roomId);
                        _historyLoaded.Remove(roomId);
                    }
                    Raise(RoomRemoved, roomId);
                    break;
                }

                case RealtimeEventKind.RoomEvent:
                {
                    Raise(RoomEventLine, ev.RoomId, ev.Text ?? string.Empty);
                    break;
                }

                case RealtimeEventKind.ContactsChanged:
                {
                    Raise(ContactsChanged);
                    break;
                }

                case RealtimeEventKind.StickersChanged:
                {
                    // Another device changed this account's stickers: every open picker follows.
                    var rev = ev.Raw == null ? null : ev.Raw["rev"];
                    var _ = StickerService.For(_api).OnServerChangedAsync(rev == null ? long.MaxValue : (long)rev);
                    break;
                }

                case RealtimeEventKind.Presence:
                {
                    var user = ev.User;
                    if (user == null) break;
                    ApplyPresence(user);
                    Raise(PresenceChanged, user);
                    break;
                }

                case RealtimeEventKind.CallActive:
                {
                    var call = ev.AsCallState();
                    if (call == null) break;
                    // Keep the list of calls in progress current, for "in a call · join" lines.
                    var calls = (ActiveCalls ?? new List<CallState>()).Where(c => c != null && c.RoomId != call.RoomId).ToList();
                    if (call.Participants != null && call.Participants.Count > 0) calls.Add(call);
                    ActiveCalls = calls;
                    Raise(CallStateChanged, call);
                    break;
                }

                case RealtimeEventKind.CallRing:
                {
                    var roomId = ev.Raw.Value<string>("roomId");
                    var fromId = ev.Raw.Value<string>("fromUserId");
                    var fromName = ev.Raw.Value<string>("fromName");
                    if (!string.IsNullOrEmpty(roomId))
                        Raise(IncomingCall, roomId, fromId, fromName ?? string.Empty);
                    break;
                }

                case RealtimeEventKind.CallRingStop:
                {
                    var roomId = ev.Raw.Value<string>("roomId");
                    if (!string.IsNullOrEmpty(roomId)) Raise(RingStopped, roomId);
                    break;
                }

                case RealtimeEventKind.CallAccepted:
                {
                    var roomId = ev.Raw.Value<string>("roomId");
                    var userId = ev.Raw.Value<string>("userId");
                    if (!string.IsNullOrEmpty(roomId)) Raise(CallAccepted, roomId, userId);
                    break;
                }

                case RealtimeEventKind.CallDeclined:
                {
                    var roomId = ev.Raw.Value<string>("roomId");
                    var userId = ev.Raw.Value<string>("userId");
                    if (!string.IsNullOrEmpty(roomId)) Raise(CallDeclined, roomId, userId);
                    break;
                }

                case RealtimeEventKind.CallEnd:
                {
                    var roomId = ev.Raw.Value<string>("roomId");
                    if (ActiveCalls != null && !string.IsNullOrEmpty(roomId))
                        ActiveCalls = ActiveCalls.Where(c => c != null && c.RoomId != roomId).ToList();
                    if (!string.IsNullOrEmpty(roomId)) Raise(CallEnded, roomId);
                    break;
                }
            }
        }

        public event Action<CallState> CallStateChanged;
        public event Action<string, string, string> IncomingCall;      // roomId, userId, name
        public event Action<string> RingStopped;                       // roomId
        public event Action<string, string> CallAccepted;              // roomId, userId
        public event Action<string, string> CallDeclined;              // roomId, userId
        public event Action<string> CallEnded;                         // roomId

        private void OnRealtimeState(RealtimeState state)
        {
            raiseState(state);
        }

        private void raiseState(RealtimeState state)
        {
            Raise(ConnectionChanged, state);
        }

        private void OnReopened(int attempts)
        {
            if (Interlocked.Exchange(ref _resyncing, 1) != 0) return;
            Task.Run(async () =>
            {
                try
                {
                    int merged = await ResyncAsync().ConfigureAwait(false);
                    Raise(Resynced, merged);
                }
                catch (Exception ex)
                {
                    Raise(Faulted, ex);
                }
                finally
                {
                    Interlocked.Exchange(ref _resyncing, 0);
                }
            });
        }

        /// <summary>
        /// Nothing is queued while the socket is down, so a reconnect re-reads the room list and
        /// pulls every message newer than the newest one already held, for each open room.
        /// </summary>
        public async Task<int> ResyncAsync(CancellationToken ct = default(CancellationToken))
        {
            await RefreshRoomsAsync(ct).ConfigureAwait(false);

            string[] open;
            lock (_gate) { open = _openRooms.ToArray(); }

            int merged = 0;
            foreach (var roomId in open)
            {
                var store = StoreFor(roomId);
                var newest = store.NewestAt;
                var after = await LoadIntoAsync(roomId, store, newest, 200, ct).ConfigureAwait(false);
                merged += after;
                if (_realtime != null && _realtime.IsOpen)
                {
                    try { await _realtime.SubscribeAsync(roomId, ct).ConfigureAwait(false); }
                    catch (InvalidOperationException) { }
                }
            }
            return merged;
        }

        private async Task<int> LoadIntoAsync(string roomId, MessageStore store, long? stopAfterExclusive,
            int maxPages, CancellationToken ct)
        {
            var messages = await HistoryLoader.LoadAsync(
                (before, limit, token) => _api.GetMessagesAsync(roomId, before, limit, token),
                stopAfterExclusive, 50, maxPages, ct).ConfigureAwait(false);

            int added = 0;
            foreach (var message in messages)
            {
                Unseal(message);
                if (store.AddOrUpdate(message))
                {
                    added++;
                    Raise(MessageAdded, message);
                }
            }
            return added;
        }

        private void UpsertRoom(Room room)
        {
            lock (_gate)
            {
                int index = _rooms.FindIndex(r => r.Id == room.Id);
                if (index >= 0) _rooms[index] = room;
                else _rooms.Add(room);
            }
        }

        private void ApplyPresence(HearthUser user)
        {
            lock (_gate)
            {
                foreach (var room in _rooms)
                {
                    if (room.Members == null) continue;
                    for (int i = 0; i < room.Members.Count; i++)
                    {
                        var member = room.Members[i];
                        if (member == null || member.Id != user.Id) continue;
                        member.Status = user.Status;
                        member.StatusMessage = user.StatusMessage;
                        member.DisplayName = user.DisplayName;
                        member.Avatar = user.Avatar;
                        member.Wallpaper = user.Wallpaper;
                    }
                }
            }
        }

        // ---------------------------------------------------------------- helpers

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

        private void Raise<T1, T2>(Action<T1, T2> handler, T1 a, T2 b)
        {
            if (handler == null) return;
            try { handler(a, b); }
            catch { }
        }

        private void Raise<T1, T2, T3>(Action<T1, T2, T3> handler, T1 a, T2 b, T3 c)
        {
            if (handler == null) return;
            try { handler(a, b, c); }
            catch { }
        }

        private void ThrowIfDisposed()
        {
            if (_disposed) throw new ObjectDisposedException("HearthSession");
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            var realtime = _realtime;
            _realtime = null;
            if (realtime != null)
            {
                try { realtime.Dispose(); } catch { }
            }
            _api.Dispose();
        }
    }
}
