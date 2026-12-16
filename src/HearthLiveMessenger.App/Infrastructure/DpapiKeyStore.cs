using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Security.Cryptography;
using HearthLiveMessenger.Core;
using Newtonsoft.Json;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// This PC's end-to-end encryption identity: a device id and a private key, kept in the user's data folder.
    /// The private key is sealed with DPAPI for the signed-in Windows user, so the file is useless on any other PC or account.
    /// One identity per server, because the server hands keys to devices it knows.
    /// </summary>
    internal sealed class DpapiKeyStore : IE2eeKeyStore
    {
        private static readonly byte[] Entropy = Encoding.UTF8.GetBytes("hearth-live-messenger:e2ee");

        private sealed class Entry
        {
            [JsonProperty("deviceId")] public string DeviceId { get; set; }
            [JsonProperty("secret")] public string Secret { get; set; }
        }

        private readonly string _path;
        private readonly string _key;
        private Entry _entry;

        public DpapiKeyStore(string root, string serverUrl)
        {
            _path = Path.Combine(root, "e2ee.json");
            _key = (serverUrl ?? "").Trim().TrimEnd('/').ToLowerInvariant();
            var all = ReadAll();
            Directory.CreateDirectory(root);
            Entry found;
            if (!all.TryGetValue(_key, out found) || string.IsNullOrEmpty(found.DeviceId))
            {
                found = new Entry { DeviceId = "pc-" + Guid.NewGuid().ToString("N").Substring(0, 16) };
                all[_key] = found;
                WriteAll(all);
            }
            _entry = found;
        }

        public string DeviceId { get { return _entry.DeviceId; } }

        public string Secret
        {
            get
            {
                if (string.IsNullOrEmpty(_entry.Secret)) return null;
                try { return Encoding.UTF8.GetString(ProtectedData.Unprotect(Convert.FromBase64String(_entry.Secret), Entropy, DataProtectionScope.CurrentUser)); }
                catch (Exception) { return null; }
            }
            set
            {
                _entry.Secret = string.IsNullOrEmpty(value) ? null
                    : Convert.ToBase64String(ProtectedData.Protect(Encoding.UTF8.GetBytes(value), Entropy, DataProtectionScope.CurrentUser));
                var all = ReadAll();
                all[_key] = _entry;
                WriteAll(all);
            }
        }

        private static readonly object FileGate = new object();

        private System.Collections.Generic.Dictionary<string, Entry> ReadAll()
        {
            lock (FileGate) return ReadAllLocked();
        }

        private System.Collections.Generic.Dictionary<string, Entry> ReadAllLocked()
        {
            try
            {
                if (File.Exists(_path))
                {
                    var read = JsonConvert.DeserializeObject<System.Collections.Generic.Dictionary<string, Entry>>(File.ReadAllText(_path));
                    if (read != null) return read;
                }
            }
            catch (Exception) { }
            return new System.Collections.Generic.Dictionary<string, Entry>();
        }

        private void WriteAll(System.Collections.Generic.Dictionary<string, Entry> all)
        {
            lock (FileGate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(_path));
                var temp = _path + ".tmp";
                File.WriteAllText(temp, JsonConvert.SerializeObject(all, Formatting.Indented));
                if (File.Exists(_path)) File.Replace(temp, _path, null); else File.Move(temp, _path);
            }
        }
    }
}
