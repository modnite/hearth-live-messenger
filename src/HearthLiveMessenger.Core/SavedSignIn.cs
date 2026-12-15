using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Core
{
    /// <summary>
    /// What the sign-in panel remembers between runs. The password itself is never
    /// stored: "Remember my password" is fulfilled by a Hearth remember-device
    /// token, which is single-use and rotates on every sign-in.
    /// </summary>
    public sealed class SavedSignIn
    {
        [JsonProperty("serverUrl")] public string ServerUrl { get; set; }
        [JsonProperty("username")] public string Username { get; set; }
        [JsonProperty("rememberUsername")] public bool RememberUsername { get; set; }
        [JsonProperty("rememberPassword")] public bool RememberPassword { get; set; }
        [JsonProperty("signInAutomatically")] public bool SignInAutomatically { get; set; }

        /// <summary>Public id of the remember-device token (not secret).</summary>
        [JsonProperty("deviceId")] public string DeviceId { get; set; }

        /// <summary>DPAPI-protected token, base64. Never plaintext.</summary>
        [JsonProperty("protectedToken")] public string ProtectedToken { get; set; }

        public bool HasRememberedDevice
        {
            get { return !string.IsNullOrEmpty(DeviceId) && !string.IsNullOrEmpty(ProtectedToken); }
        }
    }

    /// <summary>
    /// Reads and writes <see cref="SavedSignIn"/>. The token is protected with the
    /// current Windows user's DPAPI key, so the file is useless when copied to
    /// another account or machine.
    /// </summary>
    public static class SignInStore
    {
        private static readonly byte[] Entropy = Encoding.UTF8.GetBytes("HearthLiveMessenger.SignIn");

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
                // A corrupt or unreadable file just means "nothing remembered".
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
            if (File.Exists(path))
            {
                File.Replace(temporary, path, null);
            }
            else
            {
                File.Move(temporary, path);
            }
        }

        public static string Protect(string secret)
        {
            if (string.IsNullOrEmpty(secret)) throw new ArgumentNullException("secret");
            var data = Encoding.UTF8.GetBytes(secret);
            var protectedData = ProtectedData.Protect(data, Entropy, DataProtectionScope.CurrentUser);
            return Convert.ToBase64String(protectedData);
        }

        public static string Unprotect(string protectedSecret)
        {
            if (string.IsNullOrEmpty(protectedSecret)) throw new ArgumentNullException("protectedSecret");
            var protectedData = Convert.FromBase64String(protectedSecret);
            var data = ProtectedData.Unprotect(protectedData, Entropy, DataProtectionScope.CurrentUser);
            return Encoding.UTF8.GetString(data);
        }
    }
}
