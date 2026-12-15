using System;
using Avalonia;
using Avalonia.Media;

namespace HearthLiveMessenger.App
{
    internal static class Program
    {
        [STAThread]
        public static int Main(string[] args)
        {
            // Hand off to a running copy before Avalonia starts: shutting a
            // lifetime down from inside initialisation aborts the process.
            var instance = new Infrastructure.SingleInstance();
            if (!instance.IsFirstInstance)
            {
                instance.SignalRunningInstance();
                instance.Dispose();
                return 0;
            }
            App.Instance = instance;

            return BuildAvaloniaApp().StartWithClassicDesktopLifetime(args, Avalonia.Controls.ShutdownMode.OnExplicitShutdown);
        }

        public static AppBuilder BuildAvaloniaApp()
        {
            return AppBuilder.Configure<App>()
                .UsePlatformDetect()
                .With(new FontManagerOptions
                {
                    // Segoe UI where it is installed; otherwise the bundled Selawik,
                    // which shares its metrics, so every pixel-placed label still fits.
                    DefaultFamilyName = Rendering.WlmFonts.FamilyName,
                })
                .With(new X11PlatformOptions { WmClass = "hearth-live-messenger" })
                .LogToTrace();
        }
    }
}
