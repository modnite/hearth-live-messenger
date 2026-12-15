using System;
using System.Linq;

namespace HearthLiveMessenger.App.Infrastructure
{
    /// <summary>
    /// Command-line switches. All defaults mirror the real client; the switches
    /// exist so capture runs and debugging never depend on tray or sign-in state.
    /// </summary>
    internal sealed class AppOptions
    {
        private AppOptions(bool trayEnabled, bool restorePlacement, bool startMinimised,
            bool autoSignIn, string serverUrl, string news, string toast, bool openOptions, string attach)
        {
            TrayEnabled = trayEnabled;
            RestorePlacement = restorePlacement;
            StartMinimised = startMinimised;
            AutoSignIn = autoSignIn;
            ServerUrl = serverUrl;
            News = news;
            Toast = toast;
            OpenOptions = openOptions;
            Attach = attach;
        }

        /// <summary>X hides to the notification area (client behaviour).</summary>
        public bool TrayEnabled { get; }

        /// <summary>Reuse the saved window position/size from the last session.</summary>
        public bool RestorePlacement { get; }

        public bool StartMinimised { get; }

        /// <summary>False for capture runs, so a remembered account cannot change the frame.</summary>
        public bool AutoSignIn { get; }

        /// <summary>--server URL; otherwise HEARTH_URL or the last saved server.</summary>
        public string ServerUrl { get; }

        /// <summary>--news TEXT overrides the server MOTD (UI verification only).</summary>
        public string News { get; }

        /// <summary>--toast TEXT shows a notification after sign-in (UI verification only).</summary>
        public string Toast { get; }

        /// <summary>--options opens the Options sheet after sign-in (UI verification only).</summary>
        public bool OpenOptions { get; }

        /// <summary>--attach PATH sends that file in the first conversation opened.</summary>
        public string Attach { get; }

        public static AppOptions Parse(string[] args)
        {
            args = args ?? Array.Empty<string>();
            var noTray = Has(args, "--no-tray") ||
                         string.Equals(Environment.GetEnvironmentVariable("HLM_NO_TRAY"), "1",
                                       StringComparison.OrdinalIgnoreCase);

            return new AppOptions(
                trayEnabled: !noTray,
                restorePlacement: !Has(args, "--no-placement"),
                startMinimised: Has(args, "--minimised"),
                autoSignIn: !Has(args, "--no-auto-signin"),
                serverUrl: Value(args, "--server"),
                news: Value(args, "--news"),
                toast: Value(args, "--toast"),
                openOptions: Has(args, "--options"),
                attach: Value(args, "--attach"));
        }

        private static bool Has(string[] args, string switchName) =>
            args.Any(a => string.Equals(a, switchName, StringComparison.OrdinalIgnoreCase));

        private static string Value(string[] args, string switchName)
        {
            for (var i = 0; i < args.Length; i++)
            {
                var arg = args[i];
                if (string.Equals(arg, switchName, StringComparison.OrdinalIgnoreCase))
                {
                    return i + 1 < args.Length ? args[i + 1] : null;
                }

                var prefix = switchName + "=";
                if (arg != null && arg.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                {
                    return arg.Substring(prefix.Length);
                }
            }
            return null;
        }
    }
}
