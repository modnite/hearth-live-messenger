using System;
using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Threading;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App
{
    /// <summary>The Linux App.axaml (palette and Windows 7 control styles) with a phone lifetime.</summary>
    public partial class App : Application
    {
        public override void Initialize()
        {
            if (Platform.Has("nostyles"))
            {
                // Diagnostics: the stock theme only, none of Hearth's styles or resources.
                Styles.Add(new Avalonia.Themes.Simple.SimpleTheme());
                return;
            }
            AvaloniaXamlLoader.Load(this);
            Styles.Add(new StyleInclude(new Uri("avares://hearth-live-messenger/"))
            {
                Source = new Uri("avares://hearth-live-messenger/Mobile/PhoneStyles.axaml"),
            });
        }

        public override void OnFrameworkInitializationCompleted()
        {
            Dispatcher.UIThread.UnhandledException += (s, args) =>
            {
                Log.Write("unhandled: " + args.Exception);
                args.Handled = true;
            };

            if (ApplicationLifetime is ISingleViewApplicationLifetime single)
            {
                single.MainView = Platform.Has("mini") ? MiniView() : Phone.Start();
            }
            else if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
            {
                // Desktop preview of the phone pages (tools/preview), at a phone's size.
                var window = new Avalonia.Controls.Window
                {
                    Width = 412,
                    Height = 892,
                    CanResize = false,
                    Title = "Hearth Live Messenger (phone preview)",
                    Content = Phone.Start(),
                };
                desktop.MainWindow = window;
            }
            base.OnFrameworkInitializationCompleted();
        }

        /// <summary>Diagnostics: the bare test page that repaints fine on its own.</summary>
        private static Avalonia.Controls.Control MiniView()
        {
            var clock = new Avalonia.Controls.TextBlock { FontSize = 28 };
            var box = new Avalonia.Controls.CheckBox { Content = "Tick me", FontSize = 22 };
            var start = DateTime.Now;
            DispatcherTimer.Run(() => { clock.Text = "seconds: " + (int)(DateTime.Now - start).TotalSeconds; return true; }, TimeSpan.FromMilliseconds(500));
            return new Avalonia.Controls.Border
            {
                Background = Avalonia.Media.Brushes.White,
                Child = new Avalonia.Controls.StackPanel { Margin = new Thickness(24, 80, 24, 24), Spacing = 18, Children = { clock, box } },
            };
        }
    }
}
