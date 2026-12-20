using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    public partial class App : Application
    {
        private const string DefaultServerUrl = "http://localhost:3000";

        private IClassicDesktopStyleApplicationLifetime _desktop;
        private AppOptions _options;
        private SingleInstance _instance;

        /// <summary>Claimed in Program.Main before Avalonia starts.</summary>
        internal static SingleInstance Instance { get; set; }
        private TrayIcon _tray;
        private MainWindow _window;
        private HearthAccount _account;
        private LocalSettings _settings;

        public override void Initialize()
        {
            AvaloniaXamlLoader.Load(this);
        }

        public override void OnFrameworkInitializationCompleted()
        {
            _desktop = ApplicationLifetime as IClassicDesktopStyleApplicationLifetime;
            if (_desktop == null)
            {
                base.OnFrameworkInitializationCompleted();
                return;
            }

            Dispatcher.UIThread.UnhandledException += (s, args) =>
            {
                Log.Write("unhandled: " + args.Exception);
                args.Handled = true;
            };

            _options = AppOptions.Parse(_desktop.Args);
            SignInStore.KeyDirectory = DataPaths.Root;

            _instance = Instance ?? new SingleInstance();
            _instance.ActivationRequested += () => Dispatcher.UIThread.Post(RestoreWindow);

            _settings = LocalSettings.Load();
            Hearth.HearthResources.ApplyFrom(_settings);
            Sounds.Enabled = _settings.SoundsEnabled;
            _account = CreateAccount();

            _window = new MainWindow
            {
                TrayEnabled = _options.TrayEnabled && _settings.CloseToTray,
                Account = _account,
                NewsOverride = _options.News,
                ToastPreview = _options.Toast,
                Settings = _settings,
                OpenOptionsOnSignIn = _options.OpenOptions,
                AttachPath = _options.Attach,
            };
            _window.Closed += (s, e) => _desktop.Shutdown();
            if (_options.RestorePlacement)
            {
                _window.Closing += (s, e) => { if (!e.Cancel) WindowPlacement.Save(_window); };
                _window.HiddenToTray += () => WindowPlacement.Save(_window);
                WindowPlacement.Restore(_window);
            }

            if (_options.TrayEnabled) _tray = CreateTrayIcon();

            _window.RestoreSavedSignIn();
            _desktop.MainWindow = _window;
            _desktop.Exit += (s, e) => Cleanup();

            if (!(_options.StartMinimised && _options.TrayEnabled)) _window.Show();
            if (_options.AutoSignIn) _ = _window.TryAutoSignInAsync();

            base.OnFrameworkInitializationCompleted();
        }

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
                Log.Write("account setup failed: " + ex.Message);
                return null;
            }
        }

        private static string ReadServerHint()
        {
            try
            {
                var saved = SignInStore.Load(DataPaths.SignInFile);
                return string.IsNullOrWhiteSpace(saved.ServerUrl) ? null : saved.ServerUrl;
            }
            catch (Exception)
            {
                return null;
            }
        }

        private TrayIcon CreateTrayIcon()
        {
            try
            {
                var tray = new TrayIcon
                {
                    Icon = new WindowIcon(AppImages.Open("Assets/tray.png")),
                    ToolTipText = "Hearth Live Messenger",
                    IsVisible = true,
                };
                var menu = new NativeMenu();
                var open = new NativeMenuItem("Open Hearth Live Messenger");
                open.Click += (s, e) => RestoreWindow();
                var options = new NativeMenuItem("Options...");
                options.Click += (s, e) => { RestoreWindow(); _window.ShowOptions(); };
                var exit = new NativeMenuItem("Exit");
                exit.Click += (s, e) => ExitApplication();
                menu.Add(open);
                menu.Add(options);
                menu.Add(new NativeMenuItemSeparator());
                menu.Add(exit);
                tray.Menu = menu;
                tray.Clicked += (s, e) => RestoreWindow();

                TrayIcon.SetIcons(this, new TrayIcons { tray });
                return tray;
            }
            catch (Exception ex)
            {
                // No StatusNotifier host (some bare WMs): keep a normal close button.
                Log.Write("tray: " + ex.Message);
                _window.TrayEnabled = false;
                return null;
            }
        }

        private void RestoreWindow()
        {
            _window?.ShowFromTray();
        }

        private void ExitApplication()
        {
            if (_window != null) _window.CloseForExit();
            else _desktop.Shutdown();
        }

        private void Cleanup()
        {
            try { _tray?.Dispose(); } catch (Exception) { }
            _tray = null;
            try { _account?.Dispose(); } catch (Exception) { }
            _account = null;
            _instance?.Dispose();
            _instance = null;
        }
    }
}
