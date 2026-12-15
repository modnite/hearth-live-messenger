using System;
using System.Linq;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// The app's one session, kept for the life of the process: the shell, the
    /// signed-in account and the main page. The Android activity can come and go
    /// (the phone reclaims it in the background); this stays, with the connection
    /// held open by the foreground service while you are signed in.
    /// </summary>
    public static class Phone
    {
        /// <summary>Che's own Hearth server; the sign-in page can change it.</summary>
        public const string DefaultServerUrl = "https://call.cdsrv.com";

        public static PhoneShell Shell { get; private set; }
        public static MainWindow Main { get; private set; }
        public static HearthAccount Account { get; private set; }
        public static LocalSettings Settings { get; private set; }

        /// <summary>Raised when the main page is closed for good (Back with "stay signed in" off).</summary>
        public static event Action Exited;

        public static PhoneShell Start()
        {
            if (Shell != null && Main != null && Main.IsShown) return Shell;

            SignInStore.KeyDirectory = DataPaths.Root;
            Settings = LocalSettings.Load();
            Sounds.Enabled = Settings.SoundsEnabled;

            Shell = Shell ?? new PhoneShell();
            Account = CreateAccount(Environment.GetEnvironmentVariable("HEARTH_URL") ?? ReadServerHint() ?? DefaultServerUrl);

            Main = new MainWindow
            {
                TrayEnabled = Settings.CloseToTray,
                Account = Account,
                Settings = Settings,
            };
            Main.Closed += (s, e) =>
            {
                Platform.SignedInChanged(false);
                try { Account?.Dispose(); } catch (Exception) { }
                Account = null;
                Main = null;
                Exited?.Invoke();
            };
            Main.RestoreSavedSignIn();
            Main.Show();
            _ = Main.TryAutoSignInAsync();
            return Shell;
        }

        /// <summary>Points the sign-in page at another Hearth server.</summary>
        internal static HearthAccount SwitchServer(string serverUrl)
        {
            try { Account?.Dispose(); } catch (Exception) { }
            Account = CreateAccount(serverUrl);
            return Account;
        }

        internal static HearthAccount CreateAccount(string server)
        {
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

        /// <summary>Opens a conversation from a notification tap.</summary>
        public static void OpenRoom(string roomId)
        {
            Main?.OpenRoomFromPhone(roomId);
        }
    }
}
