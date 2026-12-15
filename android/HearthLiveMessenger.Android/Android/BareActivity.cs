using Android.App;
using Android.Content.PM;
using Avalonia;
using Avalonia.Android;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Droid
{
    // Diagnostics only. Started by hand with `am start -n`, never from the launcher.

    /// <summary>The same activity setup as the bare test app that redraws fine.</summary>
    [Activity(Name = "org.hearth.livemessenger.BareActivity", Label = "Bare", Theme = "@style/BareTheme", Exported = true,
        ConfigurationChanges = ConfigChanges.Orientation | ConfigChanges.ScreenSize | ConfigChanges.UiMode)]
    public class BareActivity : AvaloniaMainActivity<App>
    {
        protected override AppBuilder CustomizeAppBuilder(AppBuilder builder)
        {
            Platform.Bisect = Intent?.GetStringExtra("hlm.bisect") ?? "mini";
            Diag.Write("bare activity, flags '" + Platform.Bisect + "'");
            return base.CustomizeAppBuilder(builder);
        }
    }

    /// <summary>Hearth's activity attributes and theme, with none of its code.</summary>
    [Activity(Name = "org.hearth.livemessenger.BareActivity2", Label = "Bare2", Theme = "@style/HearthTheme", Exported = true,
        LaunchMode = LaunchMode.SingleTask, ShowWhenLocked = true, TurnScreenOn = true,
        WindowSoftInputMode = Android.Views.SoftInput.AdjustResize,
        ConfigurationChanges = ConfigChanges.Orientation | ConfigChanges.ScreenSize | ConfigChanges.UiMode
            | ConfigChanges.ScreenLayout | ConfigChanges.SmallestScreenSize | ConfigChanges.Keyboard
            | ConfigChanges.KeyboardHidden | ConfigChanges.Density)]
    public class BareActivity2 : AvaloniaMainActivity<App>
    {
        protected override AppBuilder CustomizeAppBuilder(AppBuilder builder)
        {
            Platform.Bisect = Intent?.GetStringExtra("hlm.bisect") ?? "mini";
            Diag.Write("bare activity 2, flags '" + Platform.Bisect + "'");
            return base.CustomizeAppBuilder(builder);
        }
    }
}
