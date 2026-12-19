using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using HearthLiveMessenger.Core;
using Newtonsoft.Json;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// This device's end-to-end encryption identity: a device id and a private key kept in e2ee.json in the data folder.
    /// Linux has no DPAPI, so the private key is sealed with AES-256-GCM under the per-user key file (0600) that already
    /// protects the saved sign-in (<see cref="SignInStore"/>); the e2ee.json itself is 0600 too. One identity per server.
    /// </summary>
    internal sealed class LinuxE2eeKeyStore : IE2eeKeyStore
    {
        private sealed class Entry
        {
            [JsonProperty("deviceId")] public string DeviceId { get; set; }
            [JsonProperty("secret")] public string Secret { get; set; }
        }

        private static readonly object FileGate = new object();
        private readonly string _path;
        private readonly string _key;
        private Entry _entry;

        public LinuxE2eeKeyStore(string root, string serverUrl)
        {
            _path = Path.Combine(root, "e2ee.json");
            _key = (serverUrl ?? "").Trim().TrimEnd('/').ToLowerInvariant();
            Directory.CreateDirectory(root);
            var all = ReadAll();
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
                try { return SignInStore.Unprotect(_entry.Secret); }
                catch (Exception) { return null; }
            }
            set
            {
                _entry.Secret = string.IsNullOrEmpty(value) ? null : SignInStore.Protect(value);
                var all = ReadAll();
                all[_key] = _entry;
                WriteAll(all);
            }
        }

        private Dictionary<string, Entry> ReadAll()
        {
            lock (FileGate)
            {
                try
                {
                    if (File.Exists(_path))
                    {
                        var read = JsonConvert.DeserializeObject<Dictionary<string, Entry>>(File.ReadAllText(_path));
                        if (read != null) return read;
                    }
                }
                catch (Exception) { }
                return new Dictionary<string, Entry>();
            }
        }

        private void WriteAll(Dictionary<string, Entry> all)
        {
            lock (FileGate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(_path));
                var temp = _path + ".tmp";
                File.WriteAllText(temp, JsonConvert.SerializeObject(all, Formatting.Indented), new UTF8Encoding(false));
                try { if (!OperatingSystem.IsWindows()) File.SetUnixFileMode(temp, UnixFileMode.UserRead | UnixFileMode.UserWrite); } catch (Exception) { }
                File.Move(temp, _path, true);
            }
        }
    }
}
