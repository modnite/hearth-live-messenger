using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// How backups are set up on this computer: where they go, how often, what they hold, how many to keep, and what the last run did.
    /// Passwords for the places are passed through <c>protect</c> and <c>unprotect</c> when written and read (DPAPI on Windows), so no secret sits in the file in the clear.
    /// </summary>
    public sealed class BackupSettings
    {
        private sealed class State
        {
            [JsonProperty("schedule")] public BackupSchedule Schedule { get; set; }
            [JsonProperty("atMinute")] public int AtMinute { get; set; } = 180;
            [JsonProperty("history")] public bool IncludeHistory { get; set; } = true;
            [JsonProperty("media")] public bool IncludeMedia { get; set; }
            [JsonProperty("fastOnly")] public bool FastConnectionOnly { get; set; } = true;
            [JsonProperty("keep")] public int Keep { get; set; } = 3;
            [JsonProperty("destinations")] public List<Destination> Destinations { get; set; } = new List<Destination>();
            [JsonProperty("runs")] public Dictionary<string, BackupRun> Runs { get; set; } = new Dictionary<string, BackupRun>();
            [JsonProperty("keyOwner")] public string KeyOwner { get; set; }
            [JsonProperty("keyB64")] public string KeyB64 { get; set; }
            [JsonProperty("keyId")] public string KeyId { get; set; }
            [JsonProperty("archiveStamp")] public string ArchiveStamp { get; set; }
            [JsonProperty("archiveAt")] public long ArchiveAt { get; set; }
            [JsonProperty("archiveBytes")] public long ArchiveBytes { get; set; }
        }

        private readonly string _path;
        private readonly Func<string, string> _protect, _unprotect;
        private State _s = new State();

        public BackupSettings(string path, Func<string, string> protect = null, Func<string, string> unprotect = null)
        {
            _path = path;
            _protect = protect ?? (x => x);
            _unprotect = unprotect ?? (x => x);
            try
            {
                if (File.Exists(path))
                {
                    var read = JsonConvert.DeserializeObject<State>(File.ReadAllText(path));
                    if (read != null) _s = read;
                }
            }
            catch (Exception) { }
            if (_s.Destinations == null) _s.Destinations = new List<Destination>();
            if (_s.Runs == null) _s.Runs = new Dictionary<string, BackupRun>();
            foreach (var d in _s.Destinations) d.Pass = string.IsNullOrEmpty(d.Pass) ? d.Pass : Safe(_unprotect, d.Pass);
            if (!string.IsNullOrEmpty(_s.KeyB64)) _s.KeyB64 = Safe(_unprotect, _s.KeyB64);
        }

        private static string Safe(Func<string, string> f, string v) { try { return f(v); } catch (Exception) { return null; } }

        public event EventHandler Changed;

        public BackupSchedule Schedule { get { return _s.Schedule; } set { _s.Schedule = value; Save(); } }
        /// <summary>Minutes after midnight when an automatic backup is due (03:00 by default).</summary>
        public int AtMinute { get { return Math.Max(0, Math.Min(24 * 60 - 1, _s.AtMinute)); } set { _s.AtMinute = value; Save(); } }
        public bool IncludeHistory { get { return _s.IncludeHistory; } set { _s.IncludeHistory = value; Save(); } }
        public bool IncludeMedia { get { return _s.IncludeMedia; } set { _s.IncludeMedia = value; Save(); } }
        public bool FastConnectionOnly { get { return _s.FastConnectionOnly; } set { _s.FastConnectionOnly = value; Save(); } }
        public int Keep { get { return Math.Max(1, Math.Min(30, _s.Keep)); } set { _s.Keep = value; Save(); } }
        public IReadOnlyList<Destination> Destinations { get { return _s.Destinations.ToList(); } }
        public IReadOnlyDictionary<string, BackupRun> LastRuns { get { return _s.Runs; } }
        public string ArchiveStamp { get { return _s.ArchiveStamp ?? ""; } set { _s.ArchiveStamp = value; Save(); } }
        public long ArchiveAt { get { return _s.ArchiveAt; } set { _s.ArchiveAt = value; Save(); } }
        public long ArchiveBytes { get { return _s.ArchiveBytes; } set { _s.ArchiveBytes = value; Save(); } }

        public void AddDestination(Destination d)
        {
            if (string.IsNullOrEmpty(d.Id)) d.Id = Guid.NewGuid().ToString("N").Substring(0, 12);
            _s.Destinations.Add(d);
            Save();
        }

        public void RemoveDestination(string id) { _s.Destinations.RemoveAll(d => d.Id == id); _s.Runs.Remove(id); Save(); }

        public void Record(string destinationId, BackupRun run) { _s.Runs[destinationId] = run; Save(); }

        public BackupKey CachedKey(string owner)
        {
            if (_s.KeyOwner != owner || string.IsNullOrEmpty(_s.KeyB64) || string.IsNullOrEmpty(_s.KeyId)) return null;
            try { return new BackupKey(Convert.FromBase64String(_s.KeyB64), _s.KeyId); } catch (Exception) { return null; }
        }

        public void CacheKey(string owner, BackupKey key) { _s.KeyOwner = owner; _s.KeyB64 = Convert.ToBase64String(key.Bytes); _s.KeyId = key.Id; Save(); }

        private void Save()
        {
            try
            {
                var copy = JsonConvert.DeserializeObject<State>(JsonConvert.SerializeObject(_s));
                foreach (var d in copy.Destinations) if (!string.IsNullOrEmpty(d.Pass)) d.Pass = _protect(d.Pass);
                if (!string.IsNullOrEmpty(copy.KeyB64)) copy.KeyB64 = _protect(copy.KeyB64);
                Directory.CreateDirectory(Path.GetDirectoryName(_path));
                File.WriteAllText(_path, JsonConvert.SerializeObject(copy, Formatting.Indented));
            }
            catch (Exception) { }
            var handler = Changed;
            if (handler != null) handler(this, EventArgs.Empty);
        }
    }

    /// <summary>What a backup or restore is doing right now, so a window can show it.</summary>
    public sealed class BackupActivity
    {
        public bool Restore { get; set; }
        public string Text { get; set; }
    }

    /// <summary>
    /// Backing up what lives only on this computer: the encryption key that opens the encrypted chats (without it a lost computer means those chats
    /// cannot be read again) and the settings, with a readable copy of the chats and their files if asked. Everything is sealed with the account's key
    /// before it leaves, so none of the places can read it. The same file format and names as Hearth Live Messenger for Android.
    /// </summary>
    public sealed class BackupService
    {
        private readonly HearthSession _session;
        private readonly Func<string> _serverUrl;
        private readonly Func<JObject> _dumpSettings;
        private readonly Action<JObject> _restoreSettings;
        private readonly SemaphoreSlim _gate = new SemaphoreSlim(1, 1);
        private CancellationTokenSource _running;

        public BackupService(HearthSession session, BackupSettings settings, Func<string> serverUrl, Func<JObject> dumpSettings, Action<JObject> restoreSettings)
        {
            _session = session; Settings = settings; _serverUrl = serverUrl; _dumpSettings = dumpSettings; _restoreSettings = restoreSettings;
        }

        public BackupSettings Settings { get; private set; }

        /// <summary>Raised with a short sentence while a backup or restore runs, and with null when it is over.</summary>
        public event Action<BackupActivity> Activity;

        private void Say(bool restore, string text)
        {
            var handler = Activity;
            if (handler != null) handler(text == null ? null : new BackupActivity { Restore = restore, Text = text });
        }

        public void Cancel() { var c = _running; if (c != null) c.Cancel(); }

        private string Owner { get { return (_serverUrl() ?? "") + "|" + (_session.Me == null ? "" : _session.Me.Id); } }

        /// <summary>The key that seals this account's backups. The server gives it to the signed-in owner; it is remembered so a scheduled backup still runs when the server cannot be reached.</summary>
        public async Task<BackupKey> KeyAsync(CancellationToken ct = default(CancellationToken))
        {
            try
            {
                var fetched = await _session.Api.GetBackupKeyAsync(ct).ConfigureAwait(false);
                var key = new BackupKey(Convert.FromBase64String(Pad(fetched.Key)), fetched.Id);
                Settings.CacheKey(Owner, key);
                return key;
            }
            catch (Exception) when (!ct.IsCancellationRequested)
            {
                var cached = Settings.CachedKey(Owner);
                if (cached != null) return cached;
                throw new BackupException("Could not get your backup key from the server. Check the connection and try again.");
            }
        }

        private static string Pad(string b64) { return b64.Length % 4 == 0 ? b64 : b64 + new string('=', 4 - b64.Length % 4); }

        private string Content()
        {
            var doc = new JObject
            {
                { "createdWith", "Hearth Live Messenger" },
                { "server", _serverUrl() },
                { "userId", _session.Me == null ? null : _session.Me.Id },
                { "settings", _dumpSettings() },
            };
            var secret = _session.E2ee == null ? null : _session.E2ee.ExportSecret();
            if (!string.IsNullOrEmpty(secret)) doc["e2eeSecret"] = secret;
            return doc.ToString(Formatting.None);
        }

        public byte[] Make(BackupKey key) { return BackupFormat.SealKeyed(Content(), key.Bytes, key.Id); }

        public IBackupTarget TargetFor(Destination d)
        {
            switch (d.Kind)
            {
                case Destination.KindServer: return new ServerTarget(_session.Api, d);
                case Destination.KindFolder: return new FolderTarget(d);
                case Destination.KindS3: return new S3Target(d);
                case Destination.KindFtp: return new FtpTarget(d);
                case Destination.KindSftp: return new SftpTarget(d);
                default: return new DavTarget(d);
            }
        }

        /// <summary>Back up now to every place. One place failing does not stop the others; each gets its own result.</summary>
        public async Task<List<KeyValuePair<Destination, BackupRun>>> RunNowAsync(bool force, CancellationToken ct = default(CancellationToken))
        {
            await _gate.WaitAsync(ct).ConfigureAwait(false);
            var cts = CancellationTokenSource.CreateLinkedTokenSource(ct);
            _running = cts;
            var work = Path.Combine(Path.GetTempPath(), "hlm-backup-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            try
            {
                var token = cts.Token;
                Say(false, "Starting…");
                var places = Settings.Destinations;
                if (places.Count == 0) throw new BackupException("Add a place to back up to first.");
                var key = await KeyAsync(token).ConfigureAwait(false);
                var now = DateTime.Now;
                Directory.CreateDirectory(work);
                Say(false, "Preparing…");
                var corePath = Path.Combine(work, BackupNames.Core(now));
                File.WriteAllBytes(corePath, Make(key));

                var stamp = ArchiveStamp();
                var unchanged = !force && Settings.IncludeHistory && stamp == Settings.ArchiveStamp && stamp.Length > 0
                    && Settings.LastRuns.Values.All(r => r.Ok);
                string archivePath = null;
                if (Settings.IncludeHistory && !unchanged)
                {
                    archivePath = Path.Combine(work, BackupNames.Archive(now));
                    await new HistoryArchive(_session).BuildAsync(archivePath, key, Settings.IncludeMedia, t => Say(false, t), token).ConfigureAwait(false);
                }

                var results = new List<KeyValuePair<Destination, BackupRun>>();
                foreach (var d in places)
                {
                    token.ThrowIfCancellationRequested();
                    BackupRun run;
                    try
                    {
                        Say(false, "Saving to " + d.Label + "…");
                        var target = TargetFor(d);
                        await target.PutAsync(Path.GetFileName(corePath), corePath, token).ConfigureAwait(false);
                        if (archivePath != null) await target.PutAsync(Path.GetFileName(archivePath), archivePath, token).ConfigureAwait(false);
                        await PruneAsync(target, token).ConfigureAwait(false);
                        run = new BackupRun
                        {
                            At = Now(), Ok = true,
                            Message = !Settings.IncludeHistory ? "Backed up key and settings only. Chat history is switched off."
                                : unchanged ? "Backed up. No chat changed since the last archive, so that one was kept." : "Backed up",
                            Bytes = new FileInfo(corePath).Length + (archivePath != null ? new FileInfo(archivePath).Length : Settings.IncludeHistory ? Settings.ArchiveBytes : 0),
                        };
                    }
                    catch (OperationCanceledException) { throw; }
                    catch (Exception e) { run = new BackupRun { At = Now(), Ok = false, Message = e.Message }; }
                    Settings.Record(d.Id, run);
                    results.Add(new KeyValuePair<Destination, BackupRun>(d, run));
                }
                if (archivePath != null && results.All(r => r.Value.Ok))
                {
                    Settings.ArchiveStamp = stamp; Settings.ArchiveAt = Now(); Settings.ArchiveBytes = new FileInfo(archivePath).Length;
                }
                return results;
            }
            finally
            {
                _running = null;
                cts.Dispose();
                Say(false, null);
                try { if (Directory.Exists(work)) Directory.Delete(work, true); } catch (Exception) { }
                _gate.Release();
            }
        }

        private static long Now() { return new DateTimeOffset(DateTime.UtcNow).ToUnixTimeMilliseconds(); }

        /// <summary>A fingerprint of the chats: each one's newest message, the week, and whether files are included. A change of any of them means a new archive.</summary>
        internal string ArchiveStamp()
        {
            var rooms = _session.Rooms.OrderBy(r => r.Id, StringComparer.Ordinal).ToList();
            var text = string.Join("|", rooms.Select(r => r.Id + ":" + (r.LastMessage == null ? "" : r.LastMessage.Id + ":" + r.LastMessage.EditedAt + ":" + r.LastMessage.DeletedAt) + ":" + (r.Members == null ? 0 : r.Members.Count)))
                + "#" + Settings.IncludeMedia + "#" + (DateTimeOffset.UtcNow.ToUnixTimeSeconds() / (7L * 24 * 3600));
            using (var sha = System.Security.Cryptography.SHA256.Create())
                return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(text))).Replace("-", "").ToLowerInvariant().Substring(0, 24);
        }

        private async Task PruneAsync(IBackupTarget target, CancellationToken ct)
        {
            var names = (await target.ListAsync(ct).ConfigureAwait(false)).Select(e => e.Name).ToList();
            foreach (var kind in new[] { names.Where(BackupNames.IsCore).ToList(), names.Where(BackupNames.IsArchive).ToList() })
                foreach (var old in BackupNames.Stale(kind, Settings.Keep))
                    try { await target.DeleteAsync(old, ct).ConfigureAwait(false); } catch (Exception) { }
        }

        /// <summary>The backups found in a place, newest first. Hearth Live Messenger for Android's own backups in a shared folder are listed too.</summary>
        public async Task<List<RemoteEntry>> BackupsInAsync(Destination d, CancellationToken ct = default(CancellationToken))
        {
            var all = await TargetFor(d).ListAsync(ct).ConfigureAwait(false);
            return all.Where(e => BackupNames.IsCore(e.Name) || BackupNames.IsSynced(e.Name)).OrderByDescending(e => e.Modified).ToList();
        }

        public async Task<string> RestoreFromAsync(Destination d, string name, string passphrase, string password, CancellationToken ct = default(CancellationToken))
        {
            Say(true, "Reading the backup from " + d.Label + "…");
            var tmp = Path.Combine(Path.GetTempPath(), "hlm-restore-" + Guid.NewGuid().ToString("N").Substring(0, 8));
            try
            {
                await TargetFor(d).GetAsync(name, tmp, ct).ConfigureAwait(false);
                return await ApplyAsync(File.ReadAllBytes(tmp), passphrase, password, ct).ConfigureAwait(false);
            }
            finally { try { File.Delete(tmp); } catch (Exception) { } Say(true, null); }
        }

        /// <summary>Put a backup back on this computer: the encryption key first, then the settings. Returns a short description of what came back.</summary>
        public async Task<string> ApplyAsync(byte[] file, string passphrase, string password, CancellationToken ct = default(CancellationToken))
        {
            BackupKey key = null;
            try { key = await KeyAsync(ct).ConfigureAwait(false); } catch (BackupException) { }
            var data = JObject.Parse(BackupFormat.Open(file, passphrase, key == null ? null : key.Bytes, key == null ? null : key.Id, password));
            var secret = (string)data["e2eeSecret"];
            if (!string.IsNullOrEmpty(secret) && _session.E2ee != null)
            {
                _session.E2ee.ImportSecret(secret);
                try { await _session.E2ee.InitAsync(false, ct).ConfigureAwait(false); } catch (Exception) { }
            }
            var settings = data["settings"] as JObject;
            if (settings != null) _restoreSettings(settings);
            return !string.IsNullOrEmpty(secret) ? "Restored your encryption key and settings." : "Restored your settings.";
        }
    }

    /// <summary>
    /// A copy of your conversations to keep: every chat's messages as readable text and, if asked, the pictures and files in them, in one zip.
    /// Each file inside is sealed with the account's key (AES-256-GCM, a fresh nonce each, nonce first), so an archive of encrypted chats is never readable
    /// without it. The layout is Hearth Live Messenger for Android's: archive.json, README.txt, chats.json and media/.
    /// </summary>
    public sealed class HistoryArchive
    {
        private const long MediaLimit = 64L * 1024 * 1024;
        private readonly HearthSession _session;
        public HistoryArchive(HearthSession session) { _session = session; }

        private static byte[] Seal(byte[] key, byte[] data)
        {
            var nonce = Primitives.RandomBytes(12);
            var ct = BackupFormat.AesGcmSeal(key, nonce, data);
            var all = new byte[12 + ct.Length];
            Buffer.BlockCopy(nonce, 0, all, 0, 12);
            Buffer.BlockCopy(ct, 0, all, 12, ct.Length);
            return all;
        }

        private static bool Compressible(string mime)
        {
            mime = mime ?? "";
            return mime.StartsWith("text/") || mime.EndsWith("json") || mime.EndsWith("xml") || mime.EndsWith("javascript")
                || mime == "image/svg+xml" || mime == "image/bmp" || mime == "audio/wav" || mime == "audio/x-wav" || mime == "application/octet-stream";
        }

        public async Task BuildAsync(string path, BackupKey key, bool withMedia, Action<string> progress, CancellationToken ct)
        {
            var rooms = _session.Rooms.ToList();
            var chats = new JArray();
            var media = new List<Tuple<Attachment, string>>();
            var skipped = new List<string>();
            for (var i = 0; i < rooms.Count; i++)
            {
                ct.ThrowIfCancellationRequested();
                var room = rooms[i];
                var title = RoomTitle(room);
                progress("Reading " + title + " (" + (i + 1) + " of " + rooms.Count + ")…");
                var messages = await AllAsync(room.Id, ct).ConfigureAwait(false);
                var list = new JArray();
                foreach (var m in messages)
                {
                    var atts = new JArray();
                    if (m.Attachments != null)
                        foreach (var a in m.Attachments)
                        {
                            atts.Add(new JObject { { "id", a.Id }, { "filename", a.Filename }, { "mime", a.RealMime }, { "size", a.Size } });
                            if (withMedia && m.DeletedAt == null) media.Add(Tuple.Create(a, room.Id));
                        }
                    var item = new JObject
                    {
                        { "id", m.Id }, { "from", m.User != null ? (m.User.DisplayName ?? m.User.Username) : "" }, { "at", m.CreatedAt },
                        { "text", m.DeletedAt != null ? "" : (m.Body ?? "") },
                    };
                    if (m.EditedAt != null) item["editedAt"] = m.EditedAt;
                    if (m.DeletedAt != null) item["deleted"] = true;
                    item["attachments"] = atts;
                    list.Add(item);
                }
                chats.Add(new JObject
                {
                    { "id", room.Id }, { "name", title }, { "kind", room.Kind }, { "encrypted", room.Encrypted },
                    { "members", new JArray((room.Members ?? new List<RoomMember>()).Select(mm => (object)(mm.DisplayName ?? mm.Username))) },
                    { "messages", list },
                });
            }
            using (var file = File.Create(path))
            using (var zip = new ZipArchive(file, ZipArchiveMode.Create))
            {
                Action<string, byte[]> put = (name, bytes) => { var e = zip.CreateEntry(name, CompressionLevel.Fastest); using (var s = e.Open()) s.Write(bytes, 0, bytes.Length); };
                put("archive.json", Encoding.UTF8.GetBytes(new JObject { { "ember_archive", 1 }, { "encrypted", true }, { "keyed", true }, { "keyId", key.Id }, { "compressed", true } }.ToString(Formatting.None)));
                put("README.txt", Encoding.UTF8.GetBytes("A Hearth Live Messenger copy of your conversations.\n\nchats.json   every chat with its messages, as text (compressed with gzip, then sealed)\nmedia/       the pictures and files in the chats, named by their id (names and types are in chats.json); a .gz name means compressed\narchive.json says how the files are sealed\n\nEach file is sealed with your account's backup key: AES-256-GCM, the 12 byte nonce first, then the sealed data.\n"));
                var done = 0;
                foreach (var pair in media)
                {
                    ct.ThrowIfCancellationRequested();
                    done++;
                    progress("Saving pictures and files (" + done + " of " + media.Count + ")…");
                    byte[] bytes = null;
                    try { bytes = await _session.DownloadAttachmentAsync(pair.Item2, pair.Item1, ct).ConfigureAwait(false); } catch (Exception) { }
                    if (bytes == null) { skipped.Add(pair.Item1.Id + ": could not be downloaded"); continue; }
                    if (bytes.Length > MediaLimit) { skipped.Add(pair.Item1.Id + ": larger than " + MediaLimit / 1024 / 1024 + " MB"); continue; }
                    if (Compressible(pair.Item1.RealMime)) put("media/" + pair.Item1.Id + ".gz", Seal(key.Bytes, BackupFormat.Gzip(bytes)));
                    else put("media/" + pair.Item1.Id, Seal(key.Bytes, bytes));
                }
                var index = new JObject { { "chats", chats }, { "skipped", new JArray(skipped) }, { "madeAt", new DateTimeOffset(DateTime.UtcNow).ToUnixTimeMilliseconds() } };
                put("chats.json", Seal(key.Bytes, BackupFormat.Gzip(Encoding.UTF8.GetBytes(index.ToString(Formatting.None)))));
            }
        }

        private string RoomTitle(Room room)
        {
            if (!string.IsNullOrEmpty(room.Name)) return room.Name;
            var me = _session.Me == null ? null : _session.Me.Id;
            var other = (room.Members ?? new List<RoomMember>()).FirstOrDefault(m => m.Id != me);
            return other == null ? "Chat" : (other.DisplayName ?? other.Username);
        }

        /// <summary>Every message of a chat, oldest first, a page at a time, readable (encrypted ones opened).</summary>
        private async Task<List<Message>> AllAsync(string roomId, CancellationToken ct)
        {
            var seen = new Dictionary<string, Message>();
            long? before = null;
            while (true)
            {
                List<Message> page;
                try { page = await _session.Api.GetMessagesAsync(roomId, before, 50, ct).ConfigureAwait(false); }
                catch (HearthException) { break; }
                if (page == null || page.Count == 0) break;
                var oldest = page.Min(m => m.CreatedAt);
                foreach (var m in page)
                {
                    if (seen.ContainsKey(m.Id)) continue;
                    m.Body = _session.Readable(roomId, m.Body);
                    seen[m.Id] = m;
                }
                if (before != null && oldest >= before.Value) break;
                before = oldest;
                if (page.Count < 50) break;
            }
            return seen.Values.OrderBy(m => m.CreatedAt).ToList();
        }
    }
}
