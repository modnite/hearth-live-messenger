using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// What the sign-in panel remembers between runs. Same shape and file format as
    /// the Windows client; only <see cref="SignInStore.Protect"/> differs.
    /// </summary>
    public sealed class SavedSignIn
    {
        [JsonProperty("serverUrl")] public string ServerUrl { get; set; }
        [JsonProperty("username")] public string Username { get; set; }
        [JsonProperty("rememberUsername")] public bool RememberUsername { get; set; }
        [JsonProperty("rememberPassword")] public bool RememberPassword { get; set; }
        [JsonProperty("signInAutomatically")] public bool SignInAutomatically { get; set; }
        [JsonProperty("deviceId")] public string DeviceId { get; set; }
        [JsonProperty("protectedToken")] public string ProtectedToken { get; set; }

        public bool HasRememberedDevice
        {
            get { return !string.IsNullOrEmpty(DeviceId) && !string.IsNullOrEmpty(ProtectedToken); }
        }
    }

    /// <summary>
    /// Linux replacement for the DPAPI store. The remember-device token is sealed
    /// with AES-256-GCM under a random per-user key kept in a 0600 file next to the
    /// profile (the same protection DPAPI gives on Windows: useless when the file is
    /// copied to another account or machine without the key).
    /// </summary>
    public static class SignInStore
    {
        private static readonly byte[] Associated = Encoding.UTF8.GetBytes("HearthLiveMessenger.SignIn");

        /// <summary>Folder that holds the key. Defaults to HLM_DATA_DIR, then ~/.local/share/HearthLiveMessenger.</summary>
        public static string KeyDirectory { get; set; }

        public static SavedSignIn Load(string path)
        {
            if (string.IsNullOrEmpty(path)) throw new ArgumentNullException("path");
            try
            {
                if (!File.Exists(path)) return new SavedSignIn();
                var text = File.ReadAllText(path);
                if (string.IsNullOrWhiteSpace(text)) return new SavedSignIn();
                return JsonConvert.DeserializeObject<SavedSignIn>(text) ?? new SavedSignIn();
            }
            catch (Exception)
            {
                return new SavedSignIn();
            }
        }

        public static void Save(string path, SavedSignIn state)
        {
            if (string.IsNullOrEmpty(path)) throw new ArgumentNullException("path");
            if (state == null) throw new ArgumentNullException("state");

            var directory = Path.GetDirectoryName(Path.GetFullPath(path));
            if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);

            var text = JsonConvert.SerializeObject(state, Formatting.Indented);
            var temporary = path + ".tmp";
            File.WriteAllText(temporary, text, new UTF8Encoding(false));
            TryRestrict(temporary);
            File.Move(temporary, path, true);
        }

        public static string Protect(string secret)
        {
            if (string.IsNullOrEmpty(secret)) throw new ArgumentNullException("secret");
            var key = LoadOrCreateKey();
            var nonce = RandomNumberGenerator.GetBytes(12);
            var plain = Encoding.UTF8.GetBytes(secret);
            var cipher = new byte[plain.Length];
            var tag = new byte[16];
            using (var gcm = new AesGcm(key, 16)) gcm.Encrypt(nonce, plain, cipher, tag, Associated);

            var blob = new byte[nonce.Length + tag.Length + cipher.Length];
            Buffer.BlockCopy(nonce, 0, blob, 0, 12);
            Buffer.BlockCopy(tag, 0, blob, 12, 16);
            Buffer.BlockCopy(cipher, 0, blob, 28, cipher.Length);
            return Convert.ToBase64String(blob);
        }

        public static string Unprotect(string protectedSecret)
        {
            if (string.IsNullOrEmpty(protectedSecret)) throw new ArgumentNullException("protectedSecret");
            byte[] blob;
            try { blob = Convert.FromBase64String(protectedSecret); }
            catch (FormatException ex) { throw new CryptographicException("The saved sign-in is damaged.", ex); }
            if (blob.Length < 28) throw new CryptographicException("The saved sign-in is damaged.");
            var nonce = new byte[12];
            var tag = new byte[16];
            var cipher = new byte[blob.Length - 28];
            Buffer.BlockCopy(blob, 0, nonce, 0, 12);
            Buffer.BlockCopy(blob, 12, tag, 0, 16);
            Buffer.BlockCopy(blob, 28, cipher, 0, cipher.Length);

            var plain = new byte[cipher.Length];
            try
            {
                using (var gcm = new AesGcm(LoadOrCreateKey(), 16)) gcm.Decrypt(nonce, cipher, tag, plain, Associated);
            }
            catch (AuthenticationTagMismatchException ex)
            {
                // Same exception type DPAPI raises, so callers treat both alike.
                throw new CryptographicException("The saved sign-in is damaged or belongs to another account.", ex);
            }
            return Encoding.UTF8.GetString(plain);
        }

        private static byte[] LoadOrCreateKey()
        {
            var directory = KeyDirectory;
            if (string.IsNullOrEmpty(directory)) directory = Environment.GetEnvironmentVariable("HLM_DATA_DIR");
            if (string.IsNullOrEmpty(directory))
                directory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HearthLiveMessenger");
            Directory.CreateDirectory(directory);
            var path = Path.Combine(directory, "device.key");

            if (File.Exists(path))
            {
                var existing = File.ReadAllBytes(path);
                if (existing.Length == 32) return existing;
            }

            var key = RandomNumberGenerator.GetBytes(32);
            var temporary = path + ".tmp";
            using (var stream = new FileStream(temporary, FileMode.Create, FileAccess.Write))
            {
                TryRestrict(temporary);
                stream.Write(key, 0, key.Length);
            }
            File.Move(temporary, path, true);
            return key;
        }

        private static void TryRestrict(string path)
        {
            try
            {
                if (!OperatingSystem.IsWindows())
                    File.SetUnixFileMode(path, UnixFileMode.UserRead | UnixFileMode.UserWrite);
            }
            catch (Exception)
            {
            }
        }
    }
}
