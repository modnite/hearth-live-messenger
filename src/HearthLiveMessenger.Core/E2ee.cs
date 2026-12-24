using System;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;
using Org.BouncyCastle.Crypto.Modes;
using Org.BouncyCastle.Crypto.Parameters;
using Org.BouncyCastle.Math.EC.Rfc7748;
using Org.BouncyCastle.Security;

namespace HearthLiveMessenger.Core
{
    /// <summary>The few primitives the scheme needs, on managed code: X25519, and XChaCha20-Poly1305 built from HChaCha20 plus ChaCha20-Poly1305.</summary>
    public static class Primitives
    {
        private static readonly SecureRandom Random = new SecureRandom();

        public static byte[] RandomBytes(int count) { var b = new byte[count]; Random.NextBytes(b); return b; }

        public static byte[] PublicFromPrivate(byte[] secret)
        {
            var pub = new byte[32];
            X25519.ScalarMultBase(secret, 0, pub, 0);
            return pub;
        }

        public static byte[] SharedSecret(byte[] secret, byte[] otherPublic)
        {
            var shared = new byte[32];
            if (!X25519.CalculateAgreement(secret, 0, otherPublic, 0, shared, 0)) throw new CryptographicException("The public key is not a valid X25519 key.");
            return shared;
        }

        private static byte[] First16(byte[] b) { var r = new byte[16]; Buffer.BlockCopy(b, 0, r, 0, 16); return r; }

        private static uint Rotl(uint v, int n) { return (v << n) | (v >> (32 - n)); }

        private static void Quarter(uint[] s, int a, int b, int c, int d)
        {
            s[a] += s[b]; s[d] = Rotl(s[d] ^ s[a], 16);
            s[c] += s[d]; s[b] = Rotl(s[b] ^ s[c], 12);
            s[a] += s[b]; s[d] = Rotl(s[d] ^ s[a], 8);
            s[c] += s[d]; s[b] = Rotl(s[b] ^ s[c], 7);
        }

        /// <summary>HChaCha20: the 32-byte subkey made from a key and the first 16 bytes of an extended nonce.</summary>
        public static byte[] HChaCha20(byte[] key, byte[] nonce16)
        {
            var s = new uint[16];
            s[0] = 0x61707865; s[1] = 0x3320646e; s[2] = 0x79622d32; s[3] = 0x6b206574;
            for (var i = 0; i < 8; i++) s[4 + i] = BitConverter.ToUInt32(key, i * 4);
            for (var i = 0; i < 4; i++) s[12 + i] = BitConverter.ToUInt32(nonce16, i * 4);
            for (var i = 0; i < 10; i++)
            {
                Quarter(s, 0, 4, 8, 12); Quarter(s, 1, 5, 9, 13); Quarter(s, 2, 6, 10, 14); Quarter(s, 3, 7, 11, 15);
                Quarter(s, 0, 5, 10, 15); Quarter(s, 1, 6, 11, 12); Quarter(s, 2, 7, 8, 13); Quarter(s, 3, 4, 9, 14);
            }
            var outKey = new byte[32];
            for (var i = 0; i < 4; i++) { Buffer.BlockCopy(BitConverter.GetBytes(s[i]), 0, outKey, i * 4, 4); Buffer.BlockCopy(BitConverter.GetBytes(s[12 + i]), 0, outKey, 16 + i * 4, 4); }
            return outKey;
        }

        private static byte[] Cipher(bool encrypt, byte[] key, byte[] nonce24, byte[] aad, byte[] input)
        {
            var sub = HChaCha20(key, First16(nonce24));
            var nonce12 = new byte[12];
            Buffer.BlockCopy(nonce24, 16, nonce12, 4, 8);
            var aead = new Org.BouncyCastle.Crypto.Modes.ChaCha20Poly1305();
            aead.Init(encrypt, new AeadParameters(new KeyParameter(sub), 128, nonce12, aad));
            var output = new byte[aead.GetOutputSize(input.Length)];
            var n = aead.ProcessBytes(input, 0, input.Length, output, 0);
            n += aead.DoFinal(output, n);
            if (n == output.Length) return output;
            var trimmed = new byte[n];
            Buffer.BlockCopy(output, 0, trimmed, 0, n);
            return trimmed;
        }

        /// <summary>Ciphertext followed by the 16-byte tag, as libsodium and Tink return it.</summary>
        public static byte[] XChaCha20Poly1305Encrypt(byte[] key, byte[] nonce24, byte[] plaintext, byte[] aad) { return Cipher(true, key, nonce24, aad, plaintext); }

        public static byte[] XChaCha20Poly1305Decrypt(byte[] key, byte[] nonce24, byte[] ciphertextAndTag, byte[] aad) { return Cipher(false, key, nonce24, aad, ciphertextAndTag); }
    }

    /// <summary>What this device knows about encryption: no word yet, nobody has set it up, waiting to be let in, or holding the group key.</summary>
    public enum E2eeStatus { Unknown, None, Waiting, Ready }

    /// <summary>The server calls end-to-end encryption needs. <see cref="HearthApiClient"/> implements it; tests use a fake.</summary>
    public interface IE2eeApi
    {
        Task<DeviceRegistration> E2eeRegisterDeviceAsync(string deviceId, string publicKey, CancellationToken ct = default(CancellationToken));
        Task<List<E2eeDevice>> GetE2eeDevicesAsync(CancellationToken ct = default(CancellationToken));
        Task E2eeWrapAsync(string senderDevice, string recipientDevice, string keyId, WrapDto wrapped, CancellationToken ct = default(CancellationToken));
    }

    /// <summary>Where this device keeps its private key and its own id. Platform code decides how it is protected on disk.</summary>
    public interface IE2eeKeyStore
    {
        string DeviceId { get; }
        string Secret { get; set; }
    }

    /// <summary>
    /// Hearth's end-to-end encryption, version 2, byte for byte the scheme Hearth Live Messenger for Android and the web app use: every device has its own X25519 key, one random
    /// group key is handed to each device wrapped to that device's public key, and messages, files and call media are sealed with XChaCha20-Poly1305
    /// under keys derived from it with HKDF-SHA256. The server only ever sees ciphertext.
    /// </summary>
    public sealed class E2ee
    {
        private static readonly byte[] Salt = Encoding.UTF8.GetBytes("hearth-e2ee-v1");
        private readonly IE2eeApi _api;
        private readonly IE2eeKeyStore _store;
        private readonly Dictionary<string, byte[]> _keys = new Dictionary<string, byte[]>();
        private string _latest;

        public E2ee(IE2eeApi api, IE2eeKeyStore store)
        {
            if (api == null) throw new ArgumentNullException("api");
            if (store == null) throw new ArgumentNullException("store");
            _api = api;
            _store = store;
        }

        public E2eeStatus Status { get; private set; }

        /// <summary>Raised whenever keys change, so windows that show message text can redraw.</summary>
        public event EventHandler Changed;

        public bool Ready { get { return _latest != null; } }
        public string LatestKeyId { get { return _latest; } }

        private byte[] Secret()
        {
            var saved = _store.Secret;
            if (!string.IsNullOrEmpty(saved)) return Convert.FromBase64String(saved);
            var fresh = Primitives.RandomBytes(32);
            _store.Secret = Convert.ToBase64String(fresh);
            return fresh;
        }

        private byte[] PublicKey() { return Primitives.PublicFromPrivate(Secret()); }

        private static string B64(byte[] b) { return Convert.ToBase64String(b); }
        private static byte[] UnB64(string s) { return Convert.FromBase64String(s); }

        /// <summary>RFC 5869 HKDF with SHA-256, the salt fixed by the scheme, and a 32-byte result (a single block).</summary>
        public static byte[] Hkdf(byte[] ikm, string info)
        {
            byte[] prk;
            using (var extract = new HMACSHA256(Salt)) prk = extract.ComputeHash(ikm);
            var data = Encoding.UTF8.GetBytes(info);
            var block = new byte[data.Length + 1];
            Buffer.BlockCopy(data, 0, block, 0, data.Length);
            block[data.Length] = 1;
            using (var expand = new HMACSHA256(prk)) return expand.ComputeHash(block);
        }

        public static string KeyIdOf(byte[] group)
        {
            byte[] hash;
            using (var sha = SHA256.Create()) hash = sha.ComputeHash(group);
            var sb = new StringBuilder();
            for (var i = 0; i < 6; i++) sb.Append(hash[i].ToString("x2"));
            return sb.ToString();
        }

        private static void Seal(byte[] key, byte[] plaintext, out byte[] nonce, out byte[] ciphertext)
        {
            nonce = Primitives.RandomBytes(24);
            ciphertext = Primitives.XChaCha20Poly1305Encrypt(key, nonce, plaintext, new byte[0]);
        }

        private static byte[] Open(byte[] key, byte[] nonce, byte[] ciphertext)
        {
            return Primitives.XChaCha20Poly1305Decrypt(key, nonce, ciphertext, new byte[0]);
        }

        private WrapDto Wrap(byte[] recipientPublic, byte[] group)
        {
            var eph = Primitives.RandomBytes(32);
            var shared = Primitives.SharedSecret(eph, recipientPublic);
            byte[] nonce, ct;
            Seal(Hkdf(shared, "hearth:wrap"), group, out nonce, out ct);
            return new WrapDto { Eph = B64(Primitives.PublicFromPrivate(eph)), N = B64(nonce), Ct = B64(ct) };
        }

        private byte[] Unwrap(WrapDto w)
        {
            try
            {
                var shared = Primitives.SharedSecret(Secret(), UnB64(w.Eph));
                return Open(Hkdf(shared, "hearth:wrap"), UnB64(w.N), UnB64(w.Ct));
            }
            catch (Exception) { return null; }
        }

        /// <summary>Tell the server about this device and learn which group keys it can open. Safe to call often.</summary>
        public async Task InitAsync(bool createIfMissing = false, CancellationToken ct = default(CancellationToken))
        {
            await _initGate.WaitAsync(ct).ConfigureAwait(false);
            try { await InitCoreAsync(createIfMissing, ct).ConfigureAwait(false); }
            finally { _initGate.Release(); }
        }

        private readonly SemaphoreSlim _initGate = new SemaphoreSlim(1, 1);

        private async Task InitCoreAsync(bool createIfMissing, CancellationToken ct)
        {
            var reg = await _api.E2eeRegisterDeviceAsync(_store.DeviceId, B64(PublicKey()), ct).ConfigureAwait(false);
            var added = false;
            if (reg != null && reg.Wraps != null)
            {
                foreach (var w in reg.Wraps)
                {
                    var key = Unwrap(w);
                    if (key == null) continue;
                    _keys[w.KeyId] = key;
                    _latest = w.KeyId;
                    added = true;
                }
            }
            var hasGroupKey = reg != null && reg.HasGroupKey;
            if (!added && createIfMissing && !hasGroupKey)
            {
                var group = Primitives.RandomBytes(32);
                var kid = KeyIdOf(group);
                await _api.E2eeWrapAsync(_store.DeviceId, _store.DeviceId, kid, Wrap(PublicKey(), group), ct).ConfigureAwait(false);
                _keys[kid] = group;
                _latest = kid;
                added = true;
            }
            Status = _keys.Count > 0 ? E2eeStatus.Ready : hasGroupKey ? E2eeStatus.Waiting : E2eeStatus.None;
            if (_keys.Count > 0) await ApproveOthersAsync(ct).ConfigureAwait(false);
            RaiseChanged();
        }

        /// <summary>Hand the key to any of this person's other devices that does not have it yet (a new device being let in).</summary>
        private async Task ApproveOthersAsync(CancellationToken ct)
        {
            if (_latest == null) return;
            byte[] group;
            if (!_keys.TryGetValue(_latest, out group)) return;
            try
            {
                foreach (var d in await _api.GetE2eeDevicesAsync(ct).ConfigureAwait(false))
                {
                    if (d.KeyIds != null && d.KeyIds.Contains(_latest)) continue;
                    await _api.E2eeWrapAsync(_store.DeviceId, d.Id, _latest, Wrap(UnB64(d.PublicKey), group), ct).ConfigureAwait(false);
                }
            }
            catch (Exception) { /* another device can be let in on the next call */ }
        }

        private byte[] RoomKey(string keyId, string roomId, string purpose)
        {
            byte[] group;
            if (!_keys.TryGetValue(keyId ?? _latest ?? "", out group)) return null;
            return Hkdf(group, "hearth:" + purpose + ":" + roomId);
        }

        public static bool IsEncrypted(string body) { return body != null && body.StartsWith("enc:v2:", StringComparison.Ordinal); }

        /// <summary>The words of a message, or null when this device cannot read them (no key yet, or an older-format message).</summary>
        public string DecryptText(string roomId, string body)
        {
            if (!IsEncrypted(body)) return null;
            var parts = body.Split(':');
            if (parts.Length != 5) return null;
            var key = RoomKey(parts[2], roomId, "chat");
            if (key == null) return null;
            try { return Encoding.UTF8.GetString(Open(key, UnB64(parts[3]), UnB64(parts[4]))); }
            catch (Exception) { return null; }
        }

        public string EncryptText(string roomId, string text)
        {
            if (_latest == null) throw new InvalidOperationException("Encryption is not set up on this device yet.");
            byte[] nonce, ct;
            Seal(RoomKey(_latest, roomId, "chat"), Encoding.UTF8.GetBytes(text), out nonce, out ct);
            return "enc:v2:" + _latest + ":" + B64(nonce) + ":" + B64(ct);
        }

        private sealed class FileEnvelope
        {
            [JsonProperty("v")] public int V { get; set; }
            [JsonProperty("kid")] public string Kid { get; set; }
            [JsonProperty("n")] public string N { get; set; }
            [JsonProperty("mime", NullValueHandling = NullValueHandling.Ignore)] public string Mime { get; set; }
        }

        /// <summary>Seal a file. Returns the envelope (base64 of JSON, sent beside the upload) and the ciphertext.</summary>
        public byte[] SealFile(string roomId, byte[] data, string mime, out string envelope)
        {
            if (_latest == null) throw new InvalidOperationException("Encryption is not set up on this device yet.");
            byte[] nonce, ct;
            Seal(RoomKey(_latest, roomId, "file"), data, out nonce, out ct);
            var json = JsonConvert.SerializeObject(new FileEnvelope { V = 2, Kid = _latest, N = B64(nonce), Mime = mime });
            envelope = B64(Encoding.UTF8.GetBytes(json));
            return ct;
        }

        public byte[] OpenFile(string roomId, string envelope, byte[] data)
        {
            try
            {
                var env = JsonConvert.DeserializeObject<FileEnvelope>(Encoding.UTF8.GetString(UnB64(envelope)));
                var key = RoomKey(env.Kid, roomId, "file");
                return key == null ? null : Open(key, UnB64(env.N), data);
            }
            catch (Exception) { return null; }
        }

        public static string MimeOf(string envelope)
        {
            try { return JsonConvert.DeserializeObject<FileEnvelope>(Encoding.UTF8.GetString(UnB64(envelope))).Mime; }
            catch (Exception) { return null; }
        }

        /// <summary>The key call media is sealed with (LiveKit end-to-end encryption), derived the same way the web app does.</summary>
        public byte[] MediaKey(string roomId) { return RoomKey(_latest, roomId, "media"); }

        /// <summary>This device's private key as text, for a backup. Null when this device has not made one yet.</summary>
        public string ExportSecret() { return _store.Secret; }

        /// <summary>Take a private key from a backup. The caller then calls <see cref="InitAsync"/> so the server's keys are read with it.</summary>
        public void ImportSecret(string secret)
        {
            if (string.IsNullOrEmpty(secret)) return;
            Convert.FromBase64String(secret);
            _store.Secret = secret;
            _keys.Clear();
            _latest = null;
        }

        public void Clear()
        {
            _keys.Clear();
            _latest = null;
            Status = E2eeStatus.Unknown;
            RaiseChanged();
        }

        private void RaiseChanged() { var h = Changed; if (h != null) h(this, EventArgs.Empty); }
    }
}
