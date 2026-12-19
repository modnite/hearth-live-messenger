using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using HearthLiveMessenger.Core;
using HearthLiveMessenger.App.Mobile;
using Newtonsoft.Json;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// This phone's end-to-end encryption identity: a device id and a private key in the app's private storage.
    /// The secret is sealed with the Android Keystore when the platform provides it (Platform.SealSecret),
    /// otherwise it stays in the app-private file (other apps cannot read it). One identity per server.
    /// </summary>
    internal sealed class PhoneKeyStore : IE2eeKeyStore
    {
        private sealed class Entry
        {
            [JsonProperty("deviceId")] public string DeviceId { get; set; }
            [JsonProperty("secret")] public string Secret { get; set; }
            [JsonProperty("sealed")] public bool Sealed { get; set; }
        }

        private static readonly object Gate = new object();
        private readonly string _path;
        private readonly string _key;
        private Entry _entry;

        public PhoneKeyStore(string root, string serverUrl)
        {
            _path = Path.Combine(root, "e2ee.json");
            _key = (serverUrl ?? "").Trim().TrimEnd('/').ToLowerInvariant();
            var all = ReadAll();
            Entry found;
            if (!all.TryGetValue(_key, out found) || string.IsNullOrEmpty(found.DeviceId))
            {
                found = new Entry { DeviceId = "phone-" + Guid.NewGuid().ToString("N").Substring(0, 16) };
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
                try { return _entry.Sealed ? Platform.OpenSecret(_entry.Secret) : _entry.Secret; }
                catch (Exception) { return null; }
            }
            set
            {
                if (string.IsNullOrEmpty(value)) { _entry.Secret = null; _entry.Sealed = false; }
                else
                {
                    string sealedValue = null;
                    try { sealedValue = Platform.SealSecret(value); } catch (Exception) { }
                    _entry.Sealed = sealedValue != null;
                    _entry.Secret = sealedValue ?? value;
                }
                var all = ReadAll();
                all[_key] = _entry;
                WriteAll(all);
            }
        }

        private System.Collections.Generic.Dictionary<string, Entry> ReadAll()
        {
            lock (Gate)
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
        }

        private void WriteAll(System.Collections.Generic.Dictionary<string, Entry> all)
        {
            lock (Gate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(_path));
                var temp = _path + ".tmp";
                File.WriteAllText(temp, JsonConvert.SerializeObject(all, Formatting.Indented));
                if (File.Exists(_path)) File.Delete(_path);
                File.Move(temp, _path);
            }
        }
    }

    /// <summary>What every page shares once someone is signed in: backups, encryption, the saved download folder, crash reports.</summary>
    internal static class PhoneServices
    {
        public static BackupService Backup { get; private set; }
        private static System.Threading.Timer _timer;

        /// <summary>Gives the session this phone's encryption identity and the backup service, and starts the schedule.</summary>
        public static void StartSession(HearthAccount account, LocalSettings settings)
        {
            if (account == null) return;
            try
            {
                var e2ee = new E2ee(account.Session.Api, new PhoneKeyStore(DataPaths.Root, account.ServerUrl));
                account.Session.E2ee = e2ee;
                Backup = new BackupService(account.Session,
                    new BackupSettings(Path.Combine(DataPaths.Root, "backup.json"), SignInStore.Protect, SignInStore.Unprotect),
                    () => account.ServerUrl, () => settings.Dump(), values => { settings.Restore(values); ApplyDownloadFolder(settings); });
                StartSchedule(Backup);
                _ = Task.Run(async () => { try { await e2ee.InitAsync(false).ConfigureAwait(false); } catch (Exception) { } });
            }
            catch (Exception ex) { Log.Write("encryption setup: " + ex.Message); }
        }

        private static void StartSchedule(BackupService backup)
        {
            if (_timer != null) _timer.Dispose();
            _timer = new System.Threading.Timer(async _ =>
            {
                try
                {
                    var s = backup.Settings;
                    if (s.Schedule == BackupSchedule.Off || s.Destinations.Count == 0) return;
                    var days = s.Schedule == BackupSchedule.Daily ? 1 : s.Schedule == BackupSchedule.Weekly ? 7 : 30;
                    var last = s.LastRuns.Values.Where(r => r.Ok).Select(r => r.At).DefaultIfEmpty(0).Max();
                    var due = DateTimeOffset.FromUnixTimeMilliseconds(last).LocalDateTime.Date.AddDays(days).AddMinutes(s.AtMinute);
                    if (DateTime.Now >= due) await backup.RunNowAsync(false);
                }
                catch (Exception) { }
            }, null, TimeSpan.FromMinutes(1), TimeSpan.FromMinutes(10));
        }

        public static void StopSession()
        {
            if (_timer != null) _timer.Dispose();
            _timer = null;
            Backup = null;
        }

        /// <summary>Attachments save where the person chose (the shared chat code reads XDG_DOWNLOAD_DIR).</summary>
        public static void ApplyDownloadFolder(LocalSettings settings)
        {
            var folder = settings == null ? null : settings.DownloadFolder;
            try { Environment.SetEnvironmentVariable("XDG_DOWNLOAD_DIR", string.IsNullOrWhiteSpace(folder) ? null : folder); } catch (Exception) { }
        }

        /// <summary>Unhandled errors go to the log, and to the server when "send crash reports" is on.</summary>
        public static void InstallCrashReports(Func<HearthAccount> account)
        {
            Action<Exception> report = ex =>
            {
                if (ex == null) return;
                Log.Write("unhandled: " + ex);
                try
                {
                    var a = account();
                    if (LocalSettings.Current.CrashReports && a != null && a.IsAuthenticated)
                        _ = a.Session.Api.SendCrashReportAsync(new
                        {
                            source = "hlm", kind = "crash", appVersion = typeof(PhoneServices).Assembly.GetName().Version.ToString(),
                            platform = "android", device = Platform.DeviceName, message = ex.Message, stack = ex.ToString(),
                            at = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
                        });
                }
                catch (Exception) { }
            };
            AppDomain.CurrentDomain.UnhandledException += (s, e) => report(e.ExceptionObject as Exception);
            TaskScheduler.UnobservedTaskException += (s, e) => { report(e.Exception); e.SetObserved(); };
        }
    }
}
