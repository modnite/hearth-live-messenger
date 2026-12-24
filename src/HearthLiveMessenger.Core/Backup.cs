using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using Org.BouncyCastle.Crypto.Generators;
using Org.BouncyCastle.Crypto.Parameters;

namespace HearthLiveMessenger.Core
{
    /// <summary>Something went wrong with a backup in a way worth telling the person. The flags say what would put it right.</summary>
    public sealed class BackupException : Exception
    {
        public BackupException(string message, bool needsPassphrase = false, bool needsKey = false, bool needsPassword = false) : base(message)
        {
            NeedsPassphrase = needsPassphrase; NeedsKey = needsKey; NeedsPassword = needsPassword;
        }
        public bool NeedsPassphrase { get; private set; }
        public bool NeedsKey { get; private set; }
        public bool NeedsPassword { get; private set; }
    }

    /// <summary>The key that seals an account's backups: 32 bytes and a short fingerprint saying which key it is (the first four bytes of its SHA-256, as the server reports it).</summary>
    public sealed class BackupKey
    {
        public BackupKey(byte[] bytes, string id) { Bytes = bytes; Id = id; }
        public byte[] Bytes { get; private set; }
        public string Id { get; private set; }

        public static BackupKey Of(byte[] bytes)
        {
            using (var sha = SHA256.Create())
                return new BackupKey(bytes, BitConverter.ToString(sha.ComputeHash(bytes), 0, 4).Replace("-", "").ToLowerInvariant());
        }

        /// <summary>The key as text, to keep somewhere safe.</summary>
        public string Text { get { return Convert.ToBase64String(Bytes).TrimEnd('='); } }
    }

    /// <summary>The backup key held under the account password (Argon2id), the scheme Hearth Live Messenger for Android uses, so a backup made on one opens on the other.</summary>
    public static class PasswordWrap
    {
        public static byte[] Derive(string password, byte[] salt, int memoryKib, int passes, int lanes)
        {
            var generator = new Argon2BytesGenerator();
            generator.Init(new Argon2Parameters.Builder(Argon2Parameters.Argon2id).WithVersion(Argon2Parameters.Version13)
                .WithMemoryAsKB(memoryKib).WithIterations(passes).WithParallelism(lanes).WithSalt(salt).Build());
            var output = new byte[32];
            generator.GenerateBytes(Encoding.UTF8.GetBytes(password), output);
            return output;
        }

        public static byte[] Unwrap(JObject envelope, string password)
        {
            if ((string)envelope["kdf"] != "argon2id") throw new BackupException("This backup uses a password scheme this version does not know.");
            try
            {
                var key = Derive(password, Convert.FromBase64String((string)envelope["salt"]),
                    Clamp((int)envelope["m"], 8, 1 << 20), Clamp((int)envelope["t"], 1, 20), Clamp((int)envelope["p"], 1, 8));
                return BackupFormat.AesGcmOpen(key, Convert.FromBase64String((string)envelope["nonce"]), Convert.FromBase64String((string)envelope["ct"]));
            }
            catch (BackupException) { throw; }
            catch (Exception) { throw new BackupException("That is not the password this backup was made under.", needsPassword: true); }
        }

        private static int Clamp(int v, int lo, int hi) { return v < lo ? lo : v > hi ? hi : v; }
    }

    /// <summary>
    /// The backup file: a small JSON document sealed with AES-256-GCM under the key that belongs to the account (version 2), or under the account password
    /// (version 3, the key wrapped inside). Older passphrase files (version 1) still open. The same bytes Hearth Live Messenger for Android writes and reads.
    /// </summary>
    public static class BackupFormat
    {
        public const int Rounds = 200000;

        public static byte[] Gzip(byte[] bytes)
        {
            using (var ms = new MemoryStream())
            {
                using (var gz = new GZipStream(ms, CompressionMode.Compress, true)) gz.Write(bytes, 0, bytes.Length);
                return ms.ToArray();
            }
        }

        public static byte[] Gunzip(byte[] bytes)
        {
            using (var gz = new GZipStream(new MemoryStream(bytes), CompressionMode.Decompress))
            using (var output = new MemoryStream())
            {
                gz.CopyTo(output);
                return output.ToArray();
            }
        }

        // AES-GCM on managed code: net48 has no AesGcm class.
        private static byte[] Gcm(bool encrypt, byte[] key, byte[] nonce, byte[] input)
        {
            var cipher = new Org.BouncyCastle.Crypto.Modes.GcmBlockCipher(new Org.BouncyCastle.Crypto.Engines.AesEngine());
            cipher.Init(encrypt, new AeadParameters(new KeyParameter(key), 128, nonce));
            var output = new byte[cipher.GetOutputSize(input.Length)];
            var n = cipher.ProcessBytes(input, 0, input.Length, output, 0);
            n += cipher.DoFinal(output, n);
            if (n == output.Length) return output;
            var trimmed = new byte[n];
            Buffer.BlockCopy(output, 0, trimmed, 0, n);
            return trimmed;
        }

        public static byte[] AesGcmSeal(byte[] key, byte[] nonce, byte[] plain) { return Gcm(true, key, nonce, plain); }
        public static byte[] AesGcmOpen(byte[] key, byte[] nonce, byte[] sealedBytes) { return Gcm(false, key, nonce, sealedBytes); }

        /// <summary>The version 2 file: the data compressed, then sealed under the account's key.</summary>
        public static byte[] SealKeyed(string data, byte[] key, string keyId)
        {
            var nonce = Primitives.RandomBytes(12);
            var doc = new JObject
            {
                { "ember_backup", 2 }, { "encrypted", true }, { "keyed", true }, { "keyId", keyId }, { "gzip", true },
                { "nonce", Convert.ToBase64String(nonce) },
                { "data", Convert.ToBase64String(AesGcmSeal(key, nonce, Gzip(Encoding.UTF8.GetBytes(data)))) },
            };
            return Encoding.UTF8.GetBytes(doc.ToString(Formatting.None));
        }

        private static JObject Parse(byte[] file)
        {
            JObject obj = null;
            try { obj = JObject.Parse(Encoding.UTF8.GetString(file)); } catch (Exception) { }
            if (obj == null || obj["ember_backup"] == null) throw new BackupException("This is not a Hearth backup.");
            return obj;
        }

        public static string KeyIdOf(byte[] file) { return (string)Parse(file)["keyId"]; }

        /// <summary>The content of a backup, or a <see cref="BackupException"/> saying what is needed.</summary>
        public static string Open(byte[] file, string passphrase, byte[] key = null, string keyId = null, string password = null)
        {
            var obj = Parse(file);
            if ((bool?)obj["encrypted"] != true) return (string)obj["data"];
            if ((bool?)obj["keyed"] == true)
            {
                var envelope = obj["pw"] as JObject;
                var own = envelope != null && !string.IsNullOrEmpty(password) ? PasswordWrap.Unwrap(envelope, password) : null;
                var use = own ?? key;
                if (use == null)
                {
                    if (envelope != null) throw new BackupException("This backup is sealed under your account password.", needsPassword: true);
                    throw new BackupException("This backup is sealed with your account's key. Sign in first.", needsKey: true);
                }
                var sealedWith = (string)obj["keyId"];
                if (own == null && keyId != null && sealedWith != null && keyId != sealedWith)
                    throw new BackupException("This backup belongs to another account, so this one cannot open it.");
                try
                {
                    var plain = AesGcmOpen(use, Convert.FromBase64String((string)obj["nonce"]), Convert.FromBase64String((string)obj["data"]));
                    return Encoding.UTF8.GetString((bool?)obj["gzip"] == true ? Gunzip(plain) : plain);
                }
                catch (Exception) { throw new BackupException("This backup could not be opened: the key is not the one that sealed it, or the file is damaged."); }
            }
            if (string.IsNullOrEmpty(passphrase)) throw new BackupException("This backup is encrypted.", needsPassphrase: true);
            try
            {
                var salt = Convert.FromBase64String((string)obj["salt"]);
                var rounds = (int?)obj["rounds"] ?? Rounds;
                byte[] derived;
                using (var kdf = new Rfc2898DeriveBytes(passphrase, salt, rounds, HashAlgorithmName.SHA256)) derived = kdf.GetBytes(32);
                return Encoding.UTF8.GetString(AesGcmOpen(derived, Convert.FromBase64String((string)obj["nonce"]), Convert.FromBase64String((string)obj["data"])));
            }
            catch (Exception) { throw new BackupException("Wrong passphrase, or the file is damaged.", needsPassphrase: true); }
        }
    }

    /// <summary>The names backups are given, and which of them to keep. Names carry the time, so the newest sort last.</summary>
    public static class BackupNames
    {
        public const string CorePrefix = "hearth-backup-", CoreSuffix = ".hbkup";
        public const string ArchivePrefix = "hearth-archive-", ArchiveSuffix = ".zip";
        // Hearth Live Messenger for Android's own names are recognised too, so a folder shared by both apps is read by both.
        private const string SyncedPrefix = "ember-backup-", SyncedSuffix = ".embkup";

        public static string Stamp(DateTime when) { return when.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture); }
        public static string Core(DateTime when) { return CorePrefix + Stamp(when) + CoreSuffix; }
        public static string Archive(DateTime when) { return ArchivePrefix + Stamp(when) + ArchiveSuffix; }
        public static bool IsCore(string name) { return name.StartsWith(CorePrefix, StringComparison.Ordinal) && name.EndsWith(CoreSuffix, StringComparison.Ordinal); }
        public static bool IsSynced(string name) { return name.StartsWith(SyncedPrefix, StringComparison.Ordinal) && name.EndsWith(SyncedSuffix, StringComparison.Ordinal); }
        public static bool IsArchive(string name) { return name.StartsWith(ArchivePrefix, StringComparison.Ordinal) && name.EndsWith(ArchiveSuffix, StringComparison.Ordinal); }

        /// <summary>Of these names (all of one kind) the ones to delete so that only the newest few stay.</summary>
        public static List<string> Stale(IEnumerable<string> names, int keep)
        {
            return names.OrderByDescending(n => n, StringComparer.Ordinal).Skip(Math.Max(1, keep)).ToList();
        }
    }

    public enum BackupSchedule { Off, Daily, Weekly, Monthly }

    /// <summary>A place backups are kept. Kinds: server, folder, dav, s3, ftp, sftp.</summary>
    public sealed class Destination
    {
        public const string KindServer = "server", KindFolder = "folder", KindDav = "dav", KindS3 = "s3", KindFtp = "ftp", KindSftp = "sftp";
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("kind")] public string Kind { get; set; }
        [JsonProperty("label")] public string Label { get; set; }
        [JsonProperty("uri")] public string Uri { get; set; }
        [JsonProperty("user")] public string User { get; set; }
        [JsonProperty("pass")] public string Pass { get; set; }
        [JsonProperty("extra")] public string Extra { get; set; }
    }

    public sealed class BackupRun
    {
        [JsonProperty("at")] public long At { get; set; }
        [JsonProperty("ok")] public bool Ok { get; set; }
        [JsonProperty("message")] public string Message { get; set; }
        [JsonProperty("bytes")] public long Bytes { get; set; }
    }

    public sealed class RemoteEntry
    {
        public string Name { get; set; }
        public long Modified { get; set; }
        public long Size { get; set; }
    }

    /// <summary>A place backups can be put, listed, fetched and deleted. Each file is sealed before it gets here, so no place can read a backup.</summary>
    public interface IBackupTarget
    {
        string Label { get; }
        Task PutAsync(string name, string path, CancellationToken ct);
        Task<List<RemoteEntry>> ListAsync(CancellationToken ct);
        Task GetAsync(string name, string path, CancellationToken ct);
        Task DeleteAsync(string name, CancellationToken ct);
    }

    /// <summary>The backups kept on the Hearth server this person is signed in to.</summary>
    public sealed class ServerTarget : IBackupTarget
    {
        private readonly HearthApiClient _api;
        private readonly Destination _d;
        public ServerTarget(HearthApiClient api, Destination d) { _api = api; _d = d; }
        public string Label { get { return _d.Label; } }
        public ServerBackupQuota LastQuota { get; private set; }

        public async Task PutAsync(string name, string path, CancellationToken ct)
        {
            try { using (var f = File.OpenRead(path)) await _api.PutServerBackupAsync(name, f, ct).ConfigureAwait(false); }
            catch (HearthException ex) { throw new BackupException("The server would not keep that backup: " + ex.Message); }
        }

        public async Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            try
            {
                var list = await _api.ListServerBackupsAsync(ct).ConfigureAwait(false);
                LastQuota = list.Quota;
                return list.Files.Select(f => new RemoteEntry { Name = f.Name, Modified = f.ModifiedAt, Size = f.Size }).ToList();
            }
            catch (HearthException ex) { throw new BackupException("The server would not list your backups: " + ex.Message); }
        }

        public async Task GetAsync(string name, string path, CancellationToken ct)
        {
            try { using (var f = File.Create(path)) await _api.GetServerBackupAsync(name, f, ct).ConfigureAwait(false); }
            catch (HearthException ex) { throw new BackupException("The server would not send that backup: " + ex.Message); }
        }

        public async Task DeleteAsync(string name, CancellationToken ct)
        {
            try { await _api.DeleteServerBackupAsync(name, ct).ConfigureAwait(false); }
            catch (HearthException ex) { throw new BackupException("The server would not delete that backup: " + ex.Message); }
        }
    }

    /// <summary>A folder on this PC, a USB drive or a network share.</summary>
    public sealed class FolderTarget : IBackupTarget
    {
        private readonly Destination _d;
        public FolderTarget(Destination d) { _d = d; }
        public string Label { get { return _d.Label; } }

        private string Dir()
        {
            try { Directory.CreateDirectory(_d.Uri); }
            catch (Exception) { throw new BackupException("The folder \"" + _d.Label + "\" cannot be reached. Choose it again in Options."); }
            return _d.Uri;
        }

        public Task PutAsync(string name, string path, CancellationToken ct) { File.Copy(path, Path.Combine(Dir(), name), true); return Task.FromResult(0); }

        public Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            return Task.FromResult(new DirectoryInfo(Dir()).GetFiles().Select(f => new RemoteEntry
            {
                Name = f.Name, Size = f.Length, Modified = new DateTimeOffset(f.LastWriteTimeUtc).ToUnixTimeMilliseconds(),
            }).ToList());
        }

        public Task GetAsync(string name, string path, CancellationToken ct)
        {
            var source = Path.Combine(Dir(), name);
            if (!File.Exists(source)) throw new BackupException(name + " is not in \"" + _d.Label + "\" any more.");
            File.Copy(source, path, true);
            return Task.FromResult(0);
        }

        public Task DeleteAsync(string name, CancellationToken ct) { try { File.Delete(Path.Combine(Dir(), name)); } catch (Exception) { } return Task.FromResult(0); }
    }

    /// <summary>A WebDAV or Nextcloud folder. No cookies: the Hearth sign-in must never travel to another server.</summary>
    public sealed class DavTarget : IBackupTarget
    {
        private readonly Destination _d;
        private readonly HttpClient _http;
        public DavTarget(Destination d)
        {
            _d = d;
            _http = new HttpClient(new HttpClientHandler { UseCookies = false }) { Timeout = Timeout.InfiniteTimeSpan };
            if (!string.IsNullOrEmpty(d.User))
                _http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes(d.User + ":" + d.Pass)));
        }
        public string Label { get { return _d.Label; } }
        private string Url(string name) { return _d.Uri.TrimEnd('/') + "/" + (name == null ? "" : Uri.EscapeDataString(name)); }

        private static void Check(HttpResponseMessage r, string what)
        {
            if (r.IsSuccessStatusCode || (int)r.StatusCode == 207) return;
            throw new BackupException((int)r.StatusCode == 401 ? "The WebDAV server refused that username or password." : "Could not " + what + ": HTTP " + (int)r.StatusCode);
        }

        public async Task PutAsync(string name, string path, CancellationToken ct)
        {
            using (var f = File.OpenRead(path))
            using (var r = await _http.PutAsync(Url(name), new StreamContent(f), ct).ConfigureAwait(false)) Check(r, "keep that backup");
        }

        public async Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            var req = new HttpRequestMessage(new HttpMethod("PROPFIND"), Url(null));
            req.Headers.Add("Depth", "1");
            req.Content = new StringContent("<?xml version=\"1.0\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:getlastmodified/><d:getcontentlength/><d:resourcetype/></d:prop></d:propfind>", Encoding.UTF8, "application/xml");
            using (req)
            using (var r = await _http.SendAsync(req, ct).ConfigureAwait(false))
            {
                Check(r, "list the backups");
                var doc = System.Xml.Linq.XDocument.Parse(await r.Content.ReadAsStringAsync().ConfigureAwait(false));
                System.Xml.Linq.XNamespace dav = "DAV:";
                var entries = new List<RemoteEntry>();
                foreach (var resp in doc.Descendants(dav + "response"))
                {
                    var href = (string)resp.Element(dav + "href") ?? "";
                    if (resp.Descendants(dav + "collection").Any()) continue;
                    var name = Uri.UnescapeDataString(href.TrimEnd('/').Split('/').Last());
                    if (name.Length == 0) continue;
                    DateTimeOffset when;
                    DateTimeOffset.TryParse((string)resp.Descendants(dav + "getlastmodified").FirstOrDefault() ?? "", CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out when);
                    long size;
                    long.TryParse((string)resp.Descendants(dav + "getcontentlength").FirstOrDefault() ?? "0", out size);
                    entries.Add(new RemoteEntry { Name = name, Size = size, Modified = when == default(DateTimeOffset) ? 0 : when.ToUnixTimeMilliseconds() });
                }
                return entries;
            }
        }

        public async Task GetAsync(string name, string path, CancellationToken ct)
        {
            using (var r = await _http.GetAsync(Url(name), HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
            {
                Check(r, "fetch that backup");
                using (var f = File.Create(path)) await (await r.Content.ReadAsStreamAsync().ConfigureAwait(false)).CopyToAsync(f).ConfigureAwait(false);
            }
        }

        public async Task DeleteAsync(string name, CancellationToken ct) { using (var r = await _http.DeleteAsync(Url(name), ct).ConfigureAwait(false)) Check(r, "delete that backup"); }
    }

    /// <summary>AWS Signature Version 4, just enough to sign the four requests a backup makes.</summary>
    public static class SigV4
    {
        private static string Hex(byte[] b) { return BitConverter.ToString(b).Replace("-", "").ToLowerInvariant(); }
        private static byte[] Hmac(byte[] key, string data) { using (var h = new HMACSHA256(key)) return h.ComputeHash(Encoding.UTF8.GetBytes(data)); }
        public static string Sha256Hex(byte[] data) { using (var s = SHA256.Create()) return Hex(s.ComputeHash(data)); }

        public static Dictionary<string, string> Headers(string method, string host, string path, string query, string payloadHash, string region,
            string accessKey, string secretKey, string amzDate)
        {
            var date = amzDate.Substring(0, 8);
            var all = new SortedDictionary<string, string>(StringComparer.Ordinal)
            {
                { "host", host }, { "x-amz-content-sha256", payloadHash }, { "x-amz-date", amzDate },
            };
            var signed = string.Join(";", all.Keys);
            var canonical = string.Join("\n", new[]
            {
                method, path, query, string.Concat(all.Select(kv => kv.Key + ":" + kv.Value.Trim() + "\n")), signed, payloadHash,
            });
            var scope = date + "/" + region + "/s3/aws4_request";
            var toSign = "AWS4-HMAC-SHA256\n" + amzDate + "\n" + scope + "\n" + Sha256Hex(Encoding.UTF8.GetBytes(canonical));
            var kDate = Hmac(Encoding.UTF8.GetBytes("AWS4" + secretKey), date);
            var signature = Hex(Hmac(Hmac(Hmac(Hmac(kDate, region), "s3"), "aws4_request"), toSign));
            return new Dictionary<string, string>
            {
                { "x-amz-date", amzDate }, { "x-amz-content-sha256", payloadHash },
                { "Authorization", "AWS4-HMAC-SHA256 Credential=" + accessKey + "/" + scope + ", SignedHeaders=" + signed + ", Signature=" + signature },
            };
        }

        public static string Now() { return DateTime.UtcNow.ToString("yyyyMMdd'T'HHmmss'Z'", CultureInfo.InvariantCulture); }

        public static string EncodePath(string path)
        {
            return string.Join("/", path.Split('/').Select(p => Uri.EscapeDataString(p).Replace("!", "%21").Replace("*", "%2A").Replace("'", "%27").Replace("(", "%28").Replace(")", "%29")));
        }
    }

    /// <summary>Anything that speaks S3. uri = address, extra = "region|bucket|folder", user = access key, pass = secret.</summary>
    public sealed class S3Target : IBackupTarget
    {
        private readonly Destination _d;
        private readonly string _region, _bucket, _prefix;
        private readonly HttpClient _http = new HttpClient(new HttpClientHandler { UseCookies = false }) { Timeout = Timeout.InfiniteTimeSpan };

        public S3Target(Destination d)
        {
            _d = d;
            var parts = (d.Extra ?? "").Split('|');
            _region = parts.Length > 0 && parts[0].Length > 0 ? parts[0] : "us-east-1";
            _bucket = parts.Length > 1 ? parts[1] : "";
            var folder = parts.Length > 2 ? parts[2].Trim('/') : "";
            _prefix = folder.Length == 0 ? "" : folder + "/";
        }
        public string Label { get { return _d.Label; } }

        private HttpRequestMessage Request(HttpMethod method, string key, SortedDictionary<string, string> query, HttpContent body, string hash)
        {
            if (_bucket.Length == 0) throw new BackupException("Give the bucket name.");
            var uri = new Uri(_d.Uri.TrimEnd('/'));
            var host = uri.IsDefaultPort ? uri.Host : uri.Host + ":" + uri.Port;
            var path = SigV4.EncodePath(uri.AbsolutePath.TrimEnd('/') + "/" + _bucket + (key.Length == 0 ? "" : "/" + key));
            var q = string.Join("&", (query ?? new SortedDictionary<string, string>(StringComparer.Ordinal)).Select(kv => Uri.EscapeDataString(kv.Key) + "=" + Uri.EscapeDataString(kv.Value)));
            var headers = SigV4.Headers(method.Method, host, path, q, hash, _region, _d.User, _d.Pass, SigV4.Now());
            var req = new HttpRequestMessage(method, uri.Scheme + "://" + host + path + (q.Length == 0 ? "" : "?" + q)) { Content = body };
            foreach (var h in headers) req.Headers.TryAddWithoutValidation(h.Key, h.Value);
            return req;
        }

        private static async Task Check(HttpResponseMessage r, string what)
        {
            if (r.IsSuccessStatusCode) return;
            var text = await r.Content.ReadAsStringAsync().ConfigureAwait(false);
            var m = System.Text.RegularExpressions.Regex.Match(text, "<Code>(.*?)</Code>");
            var code = m.Success ? m.Groups[1].Value : null;
            if ((int)r.StatusCode == 403) throw new BackupException("The storage refused the access key or secret" + (code == null ? "" : " (" + code + ")") + ".");
            if ((int)r.StatusCode == 404) throw new BackupException("That bucket or folder was not found" + (code == null ? "" : " (" + code + ")") + ".");
            throw new BackupException("Could not " + what + ": " + (code ?? "HTTP " + (int)r.StatusCode));
        }

        public async Task PutAsync(string name, string path, CancellationToken ct)
        {
            using (var f = File.OpenRead(path))
            using (var req = Request(HttpMethod.Put, _prefix + name, null, new StreamContent(f), "UNSIGNED-PAYLOAD"))
            using (var r = await _http.SendAsync(req, ct).ConfigureAwait(false)) await Check(r, "keep that backup").ConfigureAwait(false);
        }

        public async Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            var q = new SortedDictionary<string, string>(StringComparer.Ordinal) { { "list-type", "2" }, { "prefix", _prefix } };
            using (var req = Request(HttpMethod.Get, "", q, null, SigV4.Sha256Hex(new byte[0])))
            using (var r = await _http.SendAsync(req, ct).ConfigureAwait(false))
            {
                await Check(r, "list the backups").ConfigureAwait(false);
                var xml = await r.Content.ReadAsStringAsync().ConfigureAwait(false);
                var list = new List<RemoteEntry>();
                foreach (System.Text.RegularExpressions.Match m in System.Text.RegularExpressions.Regex.Matches(xml, "<Contents>(.*?)</Contents>", System.Text.RegularExpressions.RegexOptions.Singleline))
                {
                    var block = m.Groups[1].Value;
                    var key = System.Text.RegularExpressions.Regex.Match(block, "<Key>(.*?)</Key>").Groups[1].Value;
                    if (key.StartsWith(_prefix, StringComparison.Ordinal)) key = key.Substring(_prefix.Length);
                    if (key.Length == 0 || key.Contains("/")) continue;
                    long size; long.TryParse(System.Text.RegularExpressions.Regex.Match(block, "<Size>(\\d+)</Size>").Groups[1].Value, out size);
                    DateTimeOffset when;
                    DateTimeOffset.TryParse(System.Text.RegularExpressions.Regex.Match(block, "<LastModified>(.*?)</LastModified>").Groups[1].Value, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal, out when);
                    list.Add(new RemoteEntry { Name = System.Net.WebUtility.HtmlDecode(key), Size = size, Modified = when == default(DateTimeOffset) ? 0 : when.ToUnixTimeMilliseconds() });
                }
                return list;
            }
        }

        public async Task GetAsync(string name, string path, CancellationToken ct)
        {
            using (var req = Request(HttpMethod.Get, _prefix + name, null, null, SigV4.Sha256Hex(new byte[0])))
            using (var r = await _http.SendAsync(req, HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
            {
                await Check(r, "fetch that backup").ConfigureAwait(false);
                using (var f = File.Create(path)) await (await r.Content.ReadAsStreamAsync().ConfigureAwait(false)).CopyToAsync(f).ConfigureAwait(false);
            }
        }

        public async Task DeleteAsync(string name, CancellationToken ct)
        {
            using (var req = Request(HttpMethod.Delete, _prefix + name, null, null, SigV4.Sha256Hex(new byte[0])))
            using (var r = await _http.SendAsync(req, ct).ConfigureAwait(false)) await Check(r, "delete that backup").ConfigureAwait(false);
        }
    }

    /// <summary>An FTP or FTPS (explicit TLS) folder. uri = ftp://host:port/folder or ftps://host:port/folder.</summary>
    public sealed class FtpTarget : IBackupTarget
    {
        private readonly Destination _d;
        public FtpTarget(Destination d) { _d = d; }
        public string Label { get { return _d.Label; } }

        private System.Net.FtpWebRequest Req(string name, string method)
        {
            var uri = new Uri(_d.Uri);
            var secure = uri.Scheme.Equals("ftps", StringComparison.OrdinalIgnoreCase);
            var path = uri.AbsolutePath.TrimEnd('/') + (name == null ? "/" : "/" + Uri.EscapeDataString(name));
            var req = (System.Net.FtpWebRequest)System.Net.WebRequest.Create("ftp://" + uri.Host + ":" + (uri.IsDefaultPort ? 21 : uri.Port) + path);
            req.Method = method; req.EnableSsl = secure; req.UsePassive = true; req.UseBinary = true; req.KeepAlive = false;
            req.Credentials = new System.Net.NetworkCredential(string.IsNullOrEmpty(_d.User) ? "anonymous" : _d.User, _d.Pass ?? "");
            return req;
        }

        private static BackupException Explain(Exception e)
        {
            var web = e as System.Net.WebException;
            var resp = web == null ? null : web.Response as System.Net.FtpWebResponse;
            if (resp != null && resp.StatusCode == System.Net.FtpStatusCode.NotLoggedIn) return new BackupException("The FTP server refused that username or password.");
            return new BackupException("Could not reach the FTP server: " + e.Message);
        }

        private async Task EnsureFolderAsync()
        {
            var uri = new Uri(_d.Uri);
            var cwd = "";
            foreach (var piece in uri.AbsolutePath.Trim('/').Split(new[] { '/' }, StringSplitOptions.RemoveEmptyEntries))
            {
                cwd += "/" + piece;
                var mk = (System.Net.FtpWebRequest)System.Net.WebRequest.Create("ftp://" + uri.Host + ":" + (uri.IsDefaultPort ? 21 : uri.Port) + cwd);
                mk.Method = System.Net.WebRequestMethods.Ftp.MakeDirectory; mk.EnableSsl = uri.Scheme.Equals("ftps", StringComparison.OrdinalIgnoreCase);
                mk.Credentials = new System.Net.NetworkCredential(string.IsNullOrEmpty(_d.User) ? "anonymous" : _d.User, _d.Pass ?? "");
                try { using (await mk.GetResponseAsync().ConfigureAwait(false)) { } } catch (System.Net.WebException) { /* already there */ }
            }
        }

        public async Task PutAsync(string name, string path, CancellationToken ct)
        {
            try
            {
                await EnsureFolderAsync().ConfigureAwait(false);
                var req = Req(name, System.Net.WebRequestMethods.Ftp.UploadFile);
                using (var f = File.OpenRead(path)) using (var s = await req.GetRequestStreamAsync().ConfigureAwait(false)) await f.CopyToAsync(s).ConfigureAwait(false);
                using (await req.GetResponseAsync().ConfigureAwait(false)) { }
            }
            catch (BackupException) { throw; }
            catch (Exception e) { throw Explain(e); }
        }

        public async Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            try
            {
                await EnsureFolderAsync().ConfigureAwait(false);
                var names = new List<string>();
                var req = Req(null, System.Net.WebRequestMethods.Ftp.ListDirectory);
                using (var resp = await req.GetResponseAsync().ConfigureAwait(false))
                using (var rd = new StreamReader(resp.GetResponseStream()))
                    while (!rd.EndOfStream) { var line = (await rd.ReadLineAsync().ConfigureAwait(false) ?? "").Trim(); if (line.Length > 0) names.Add(line.Split('/').Last()); }
                var list = new List<RemoteEntry>();
                foreach (var n in names)
                {
                    long size = 0; long when = 0;
                    try
                    {
                        var sr = Req(n, System.Net.WebRequestMethods.Ftp.GetFileSize);
                        using (var r = (System.Net.FtpWebResponse)await sr.GetResponseAsync().ConfigureAwait(false)) size = r.ContentLength;
                        var tr = Req(n, System.Net.WebRequestMethods.Ftp.GetDateTimestamp);
                        using (var r = (System.Net.FtpWebResponse)await tr.GetResponseAsync().ConfigureAwait(false)) when = new DateTimeOffset(r.LastModified.ToUniversalTime()).ToUnixTimeMilliseconds();
                    }
                    catch (Exception) { }
                    list.Add(new RemoteEntry { Name = n, Size = size, Modified = when });
                }
                return list;
            }
            catch (BackupException) { throw; }
            catch (Exception e) { throw Explain(e); }
        }

        public async Task GetAsync(string name, string path, CancellationToken ct)
        {
            try
            {
                var req = Req(name, System.Net.WebRequestMethods.Ftp.DownloadFile);
                using (var resp = await req.GetResponseAsync().ConfigureAwait(false))
                using (var f = File.Create(path)) await resp.GetResponseStream().CopyToAsync(f).ConfigureAwait(false);
            }
            catch (Exception e) { throw Explain(e); }
        }

        public async Task DeleteAsync(string name, CancellationToken ct)
        {
            try { using (await Req(name, System.Net.WebRequestMethods.Ftp.DeleteFile).GetResponseAsync().ConfigureAwait(false)) { } } catch (Exception) { }
        }
    }

    /// <summary>An SFTP (SSH) folder with a username and password. uri = sftp://host:port/folder. The server's key is accepted the first time: this is for the person's own machines.</summary>
    public sealed class SftpTarget : IBackupTarget
    {
        private readonly Destination _d;
        public SftpTarget(Destination d) { _d = d; }
        public string Label { get { return _d.Label; } }

        private T Session<T>(Func<Renci.SshNet.SftpClient, T> work)
        {
            var uri = new Uri(_d.Uri);
            using (var c = new Renci.SshNet.SftpClient(uri.Host, uri.IsDefaultPort ? 22 : uri.Port, _d.User, _d.Pass))
            {
                try
                {
                    c.ConnectionInfo.Timeout = TimeSpan.FromSeconds(15);
                    c.Connect();
                    var cwd = "";
                    foreach (var piece in uri.AbsolutePath.Trim('/').Split(new[] { '/' }, StringSplitOptions.RemoveEmptyEntries))
                    {
                        cwd += "/" + piece;
                        if (!c.Exists(cwd)) c.CreateDirectory(cwd);
                    }
                    if (cwd.Length > 0) c.ChangeDirectory(cwd);
                    return work(c);
                }
                catch (Renci.SshNet.Common.SshAuthenticationException) { throw new BackupException("The SFTP server refused that username or password."); }
                catch (BackupException) { throw; }
                catch (Exception e) { throw new BackupException("Could not reach the SFTP server: " + e.Message); }
            }
        }

        public Task PutAsync(string name, string path, CancellationToken ct)
        {
            return Task.Run(() => Session(c => { using (var f = File.OpenRead(path)) c.UploadFile(f, name, true); return 0; }), ct);
        }

        public Task<List<RemoteEntry>> ListAsync(CancellationToken ct)
        {
            return Task.Run(() => Session(c => c.ListDirectory(".").Where(f => f.IsRegularFile).Select(f => new RemoteEntry
            {
                Name = f.Name, Size = f.Length, Modified = new DateTimeOffset(f.LastWriteTimeUtc).ToUnixTimeMilliseconds(),
            }).ToList()), ct);
        }

        public Task GetAsync(string name, string path, CancellationToken ct)
        {
            return Task.Run(() => Session(c => { using (var f = File.Create(path)) c.DownloadFile(name, f); return 0; }), ct);
        }

        public Task DeleteAsync(string name, CancellationToken ct)
        {
            return Task.Run(() => Session(c => { try { c.DeleteFile(name); } catch (Exception) { } return 0; }), ct);
        }
    }
}
