using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    public partial class App : Application
    {
        /// <summary>Local development default; the real server comes from --server, the environment or the saved profile.</summary>
        private const string DefaultServerUrl = "http://localhost:3000";

        private AppOptions _options;
        private SingleInstance _instance;
        private TrayIcon _tray;
        private MainWindow _window;
        private HearthAccount _account;
        private Bitmap _trayBitmap;
        private LocalSettings _settings;

        protected override void OnStartup(StartupEventArgs e)
        {
            base.OnStartup(e);

            // Never lose the whole shell to a single UI exception: log it and
            // keep the window alive (the status menu crash was one of these).
            DispatcherUnhandledException += (s, args) =>
            {
                try
                {
                    System.IO.File.AppendAllText(
                        System.IO.Path.Combine(System.IO.Path.GetTempPath(), "hlm-errors.log"),
                        DateTime.Now.ToString("s") + " unhandled: " + args.Exception + Environment.NewLine);
                }
                catch (Exception) { }
                try
                {
                    if (LocalSettings.Current.CrashReports && _account != null && _account.IsAuthenticated)
                        _ = _account.Session.Api.SendCrashReportAsync(new
                        {
                            source = "hlm", kind = "crash", appVersion = typeof(App).Assembly.GetName().Version.ToString(), platform = "windows " + Environment.OSVersion.Version,
                            device = Environment.MachineName.Length > 0 ? "pc" : "pc", message = args.Exception.Message, stack = args.Exception.ToString(),
                            at = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
                        });
                }
                catch (Exception) { }
                args.Handled = true;
            };

            _options = AppOptions.Parse(e.Args);

            // A second launch wakes the existing process instead of starting a
            // second copy, exactly like the client.
            _instance = new SingleInstance();
            if (!_instance.IsFirstInstance)
            {
                SingleInstance.SignalRunningInstance();
                Shutdown();
                return;
            }

            _instance.ActivationRequested += RestoreWindow;

            _settings = LocalSettings.Load();
            Sounds.Enabled = _settings.SoundsEnabled;
            Rendering.DpiArt.Register();

            _account = CreateAccount();

            _window = new MainWindow
            {
                TrayEnabled = _options.TrayEnabled,
                Account = _account,
                NewsOverride = _options.News,
                ToastPreview = _options.Toast,
                Settings = _settings,
                OpenOptionsOnSignIn = _options.OpenOptions,
                AttachPath = _options.Attach,
            };
            _window.HiddenToTray += OnHiddenToTray;
            _window.Closed += (s, args) => Shutdown();
            if (_options.RestorePlacement)
            {
                // Saved while the window still has valid bounds; after Close it
                // no longer reports RestoreBounds.
                _window.Closing += (s, args) =>
                {
                    if (!args.Cancel) WindowPlacement.Save(_window);
                };
            }

            if (_options.RestorePlacement) WindowPlacement.Restore(_window);

            if (_options.TrayEnabled) _tray = CreateTrayIcon();

            _window.RestoreSavedSignIn();

            MainWindow = _window;
            if (!(_options.StartMinimised && _options.TrayEnabled))
            {
                _window.Show();
            }

            if (_options.AutoSignIn) _ = TryAutoSignInAsync();
        }

        /// <summary>
        /// Resolves the server in the order the client resolves its service: explicit
        /// switch, environment, the account last used, then a local default.
        /// </summary>
        private HearthAccount CreateAccount()
        {
            var server = !string.IsNullOrWhiteSpace(_options.ServerUrl)
                ? _options.ServerUrl
                : Environment.GetEnvironmentVariable("HEARTH_URL");

            if (string.IsNullOrWhiteSpace(server)) server = ReadServerHint();
            if (string.IsNullOrWhiteSpace(server)) server = DefaultServerUrl;

            try
            {
                return new HearthAccount(server, DataPaths.SignInFile);
            }
            catch (Exception ex)
            {
                Debug.WriteLine("account setup failed: " + ex.Message);
                return null;
            }
        }

        private string ReadServerHint()
        {
            try
            {
                if (File.Exists(DataPaths.SignInFile))
                {
                    var saved = SignInStore.Load(DataPaths.SignInFile);
                    if (!string.IsNullOrWhiteSpace(saved.ServerUrl)) return saved.ServerUrl;
                }
            }
            catch (Exception)
            {
            }
            return null;
        }

        private async Task TryAutoSignInAsync()
        {
            if (_window == null || _account == null) return;
            try
            {
                await _window.TryAutoSignInAsync();
            }
            catch (Exception ex)
            {
                Debug.WriteLine("automatic sign-in failed: " + ex.Message);
            }
        }

        private TrayIcon CreateTrayIcon()
        {
            _trayBitmap = LoadTrayBitmap();
            if (_trayBitmap == null)
            {
                // Missing generated art (assets are not in version control):
                // degrade to a normal close instead of an unreachable window.
                _window.TrayEnabled = false;
                return null;
            }

            var tray = new TrayIcon(_trayBitmap, "Hearth Live Messenger");
            tray.RestoreRequested += RestoreWindow;
            tray.ExitRequested += ExitApplication;
            tray.OptionsRequested += () => { RestoreWindow(); _window.ShowOptions(); };
            tray.StatusRequested += status => _window.SetPresenceFromTray(status);
            return tray;
        }

        private static Bitmap LoadTrayBitmap()
        {
            try
            {
                var resource = GetResourceStream(new Uri("/Assets/tray.png", UriKind.Relative));
                if (resource == null) return null;
                using (var stream = resource.Stream)
                using (var loaded = new Bitmap(stream))
                {
                    return new Bitmap(loaded);
                }
            }
            catch (Exception)
            {
                return null;
            }
        }

        internal void OpenOptionsFromToast()
        {
            RestoreWindow();
            if (_window != null) _window.ShowOptions();
        }

        private void OnHiddenToTray()
        {
            _tray?.ShowStillRunningBalloon();
        }

        private void RestoreWindow()
        {
            if (_window == null) return;
            _window.ShowFromTray();
        }

        private void ExitApplication()
        {
            if (_window != null)
            {
                _window.CloseForExit();
            }
            else
            {
                Shutdown();
            }
        }

        protected override void OnExit(ExitEventArgs e)
        {
            _tray?.Dispose();
            _tray = null;
            _trayBitmap?.Dispose();
            _trayBitmap = null;

            _account?.Dispose();
            _account = null;

            _instance?.Dispose();
            _instance = null;

            base.OnExit(e);
        }
    }
}
