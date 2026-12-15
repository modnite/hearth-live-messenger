using System;
using System.Threading.Tasks;
using Android;
using Android.App;
using Android.Content;
using Android.Content.PM;
using Android.OS;
using Avalonia;
using Avalonia.Android;
using Avalonia.Threading;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Droid
{
    [Activity(
        Label = "Hearth Live Messenger",
        Theme = "@style/HearthTheme",
        Icon = "@mipmap/ic_launcher",
        MainLauncher = true,
        LaunchMode = LaunchMode.SingleTask,
        ShowWhenLocked = true,
        TurnScreenOn = true,
        WindowSoftInputMode = Android.Views.SoftInput.AdjustResize,
        ConfigurationChanges = ConfigChanges.Orientation | ConfigChanges.ScreenSize | ConfigChanges.UiMode
            | ConfigChanges.ScreenLayout | ConfigChanges.SmallestScreenSize | ConfigChanges.Keyboard
            | ConfigChanges.KeyboardHidden | ConfigChanges.Density)]
    public class MainActivity : AvaloniaMainActivity<App>
    {
        internal const string ExtraRoom = "hlm.room";
        internal const string ExtraToast = "hlm.toast";
        internal const string ExtraAnswer = "hlm.answer";

        private const int PermissionRequest = 7;
        private static TaskCompletionSource<bool> _permissionWait;

        internal static MainActivity Current { get; private set; }

        protected override AppBuilder CustomizeAppBuilder(AppBuilder builder)
        {
            Platform.Bisect = Intent?.GetStringExtra("hlm.bisect") ?? "";
            Diag.Write("bisect flags: '" + Platform.Bisect + "'");
            AndroidPlatform.Install(ApplicationContext);
            // Diagnostics: reproduce the old bug by touching the UI dispatcher too early.
            if (Platform.Has("earlytouch")) Diag.Write("early dispatcher touch: " + (Dispatcher.UIThread != null));
            if (Platform.Has("nooverlay")) Platform.CreateTextField = kind => null;
            Avalonia.Logging.Logger.Sink = new DiagLogSink();
            // Diagnostics: `am start ... --es hlm.render software|egl|vulkan` picks the renderer.
            var mode = Intent?.GetStringExtra("hlm.render");
            var modes = new System.Collections.Generic.List<AndroidRenderingMode>();
            if (mode == "software") modes.Add(AndroidRenderingMode.Software);
            else if (mode == "vulkan") { modes.Add(AndroidRenderingMode.Vulkan); modes.Add(AndroidRenderingMode.Egl); }
            else if (mode == "egl") modes.Add(AndroidRenderingMode.Egl);
            Diag.Write("renderer requested: " + (mode ?? "default"));
            builder = base.CustomizeAppBuilder(builder);
            if (!Platform.Has("nofont"))
                builder = builder.With(new Avalonia.Media.FontManagerOptions { DefaultFamilyName = Rendering.WlmFonts.FamilyName });
            if (modes.Count > 0) builder = builder.With(new AndroidPlatformOptions { RenderingMode = modes });
            return builder;
        }

        protected override void OnCreate(Bundle savedInstanceState)
        {
            Current = this;
            base.OnCreate(savedInstanceState);
            AndroidPlatform.WireShell();
            var impl = typeof(Dispatcher).GetField("_impl", Private)?.GetValue(Dispatcher.UIThread);
            Diag.Write("ui dispatcher: " + (impl?.GetType().Name ?? "?"));
            // The pages draw behind the status and navigation bars (PhoneShell colours the strips
            // to match each page), so the bars themselves are clear.
            if (Window != null && !Platform.Has("nostatus"))
            {
                Window.SetStatusBarColor(Android.Graphics.Color.Transparent);
                Window.SetNavigationBarColor(Android.Graphics.Color.Transparent);
                if (Build.VERSION.SdkInt >= BuildVersionCodes.Q)
                {
                    Window.StatusBarContrastEnforced = false;
                    Window.NavigationBarContrastEnforced = false;
                }
                var bars = AndroidX.Core.View.WindowCompat.GetInsetsController(Window, Window.DecorView);
                Platform.SetSystemBarIcons = (darkStatus, darkNavigation) =>
                {
                    bars.AppearanceLightStatusBars = darkStatus;
                    bars.AppearanceLightNavigationBars = darkNavigation;
                };
                Platform.EdgeToEdgeApplied = () =>
                {
                    // Draw behind both bars with no system scrim: the shell paints the strips.
                    AndroidX.Core.View.WindowCompat.SetDecorFitsSystemWindows(Window, false);
                    Window.ClearFlags(Android.Views.WindowManagerFlags.TranslucentStatus | Android.Views.WindowManagerFlags.TranslucentNavigation);
                    Window.AddFlags(Android.Views.WindowManagerFlags.DrawsSystemBarBackgrounds);
                    Window.SetStatusBarColor(Android.Graphics.Color.Transparent);
                    Window.SetNavigationBarColor(Android.Graphics.Color.Transparent);
                    Window.DecorView.Post(LogContentPlacement);
                    Window.DecorView.PostDelayed(LogContentPlacement, 4000);
                };
                // The shell attached during base.OnCreate, before this hook existed.
                if (PhoneShell.Current != null && !Platform.Has("noedge")) Platform.EdgeToEdgeApplied();
                PhoneShell.Current?.RefreshChrome();
            }
            Phone.Exited += OnPhoneExited;
            WatchKeyboard();
            HandleIntent(Intent);
        }

        private void LogContentPlacement()
        {
            var content = FindViewById(Android.Resource.Id.Content);
            var at = new int[2];
            content?.GetLocationInWindow(at);
            Diag.Write("content view at " + at[0] + "," + at[1] + " size " + content?.Width + "x" + content?.Height
                + " decor " + Window.DecorView.Width + "x" + Window.DecorView.Height + " flags 0x" + ((int)Window.Attributes.Flags).ToString("X"));
            Diag.Write("bar colours status 0x" + Window.StatusBarColor.ToString("X") + " nav 0x" + Window.NavigationBarColor.ToString("X"));
            DumpViews(content as Android.Views.ViewGroup, 1);
            for (var v = content; v != null; v = v.Parent as Android.Views.View)
            {
                var p = new int[2];
                v.GetLocationInWindow(p);
                Diag.Write("  view " + v.GetType().Name + " at " + p[1] + " pad " + v.PaddingTop + "/" + v.PaddingBottom + " fits=" + v.FitsSystemWindows + " h=" + v.Height);
            }
        }

        private static void DumpViews(Android.Views.ViewGroup group, int depth)
        {
            if (group == null || depth > 4) return;
            for (var i = 0; i < group.ChildCount; i++)
            {
                var v = group.GetChildAt(i);
                var p = new int[2];
                v.GetLocationInWindow(p);
                Diag.Write(new string(' ', depth * 2) + "child " + v.GetType().Name + " at " + p[0] + "," + p[1] + " size " + v.Width + "x" + v.Height
                    + " pad " + v.PaddingTop + "/" + v.PaddingBottom + " fits=" + v.FitsSystemWindows + " vis=" + v.Visibility);
                DumpViews(v as Android.Views.ViewGroup, depth + 1);
            }
        }

        private int _keyboardOverlap = -1;

        /// <summary>
        /// Reports how much of the app the on-screen keyboard covers. With adjustResize honoured
        /// the view shrinks and this stays 0; where it isn't, the pages lift by this much.
        /// </summary>
        private void WatchKeyboard()
        {
            var decor = Window?.DecorView;
            if (decor == null) return;
            // Diagnostics for the keyboard that stayed open after leaving a chat or a sheet:
            // which Android view holds focus as fields come and go.
            decor.ViewTreeObserver.GlobalFocusChange += (s, e) =>
                Diag.Write("android focus: " + (e.OldFocus?.GetType().Name ?? "none") + " -> " + (e.NewFocus?.GetType().Name ?? "none")
                    + (e.NewFocus is Android.Widget.EditText edit ? " '" + edit.Hint + "'" : string.Empty));
            decor.ViewTreeObserver.GlobalLayout += (s, e) =>
            {
                var content = FindViewById(Android.Resource.Id.Content);
                if (content == null) return;
                var visible = new Android.Graphics.Rect();
                decor.GetWindowVisibleDisplayFrame(visible);
                var at = new int[2];
                content.GetLocationInWindow(at);
                var overlap = Math.Max(0, at[1] + content.Height - visible.Bottom);
                // Ignore small differences (the navigation bar); a keyboard is far taller.
                if (overlap < content.Height / 8) overlap = 0;
                if (overlap == _keyboardOverlap) return;
                _keyboardOverlap = overlap;
                Diag.Write("keyboard overlap " + overlap);
                Dispatcher.UIThread.Post(() => Platform.RaiseKeyboardOverlap(overlap));
            };
        }

        protected override void OnNewIntent(Intent intent)
        {
            base.OnNewIntent(intent);
            HandleIntent(intent);
        }

        protected override void OnResume()
        {
            base.OnResume();
            Current = this;
            Dispatcher.UIThread.Post(() =>
            {
                Phone.Shell?.SetAppInFront(true);
                if (Phone.Main != null && Phone.Main.IsSignedIn) Platform.ClearMessageNotifications();
            });
        }

        public override void OnWindowFocusChanged(bool hasFocus)
        {
            base.OnWindowFocusChanged(hasFocus);
            if (hasFocus) StartRenderWatch();
        }

        private static readonly System.Reflection.BindingFlags Private =
            System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic;
        private System.Threading.Timer _renderWatch;
        private string _lastRenderState;

        /// <summary>
        /// Checks once a second that Avalonia's frame timer is actually running for the view, and
        /// logs its state (HLMDIAG). Avalonia 11's AvaloniaView only joins the Choreographer frame
        /// timer from its visibility/surface callbacks; when those arrive in the wrong order the
        /// view is never subscribed, the timer stops after one frame, and the page never repaints
        /// while input keeps working (AvaloniaUI/Avalonia#15807). If it finds the view visible
        /// with a surface but not subscribed, it subscribes it.
        /// </summary>
        [System.Diagnostics.CodeAnalysis.DynamicDependency(System.Diagnostics.CodeAnalysis.DynamicallyAccessedMemberTypes.All, typeof(AvaloniaView))]
        private void StartRenderWatch()
        {
            if (_renderWatch != null) return;
            _renderWatch = new System.Threading.Timer(_ => RunOnUiThread(CheckRenderer), null, 0, 1000);
        }

        private void CheckRenderer()
        {
            try
            {
                var view = FindAvaloniaView(Window?.DecorView);
                if (view == null) { Report("no AvaloniaView"); return; }
                var type = typeof(AvaloniaView);
                var subscription = type.GetField("_timerSubscription", Private)?.GetValue(view);
                var surface = type.GetField("_surfaceCreated", Private)?.GetValue(view) as bool? ?? false;
                var locator = typeof(Avalonia.AvaloniaLocator).GetProperty("Current",
                    System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic)?.GetValue(null);
                var getService = locator?.GetType().GetMethod("GetService", new[] { typeof(Type) });
                var timer = getService?.Invoke(locator, new object[] { typeof(Avalonia.Rendering.IRenderTimer) });
                string timerState = "?";
                int views = -1;
                if (timer != null)
                {
                    var tt = timer.GetType();
                    var set = tt.GetField("_views", Private)?.GetValue(timer) as System.Collections.ICollection;
                    views = set?.Count ?? -1;
                    timerState = tt.Name + " count=" + tt.GetField("_count", Private)?.GetValue(timer) + " views=" + views;
                }
                var visible = view.Visibility == Android.Views.ViewStates.Visible && view.IsShown;
                Report("view visible=" + visible + " surface=" + surface + " subscribed=" + (subscription != null) + " timer " + timerState);
                ProbeFrame();

                if (visible && surface && (subscription == null || views == 0))
                {
                    var hook = type.GetMethod("OnVisibilityChanged", Private, null, new[] { typeof(bool) }, null);
                    hook?.Invoke(view, new object[] { false });
                    hook?.Invoke(view, new object[] { true });
                    Diag.Write("render watch: view was not on the frame timer, re-subscribed");
                }
            }
            catch (Exception e)
            {
                Report("render watch failed: " + e.GetType().Name + " " + e.Message);
            }
        }

        private int _probe;
        private bool _probePending;

        /// <summary>Asks Avalonia for one frame and logs whether it arrives within the second.</summary>
        private void ProbeFrame()
        {
            var main = (Avalonia.Application.Current?.ApplicationLifetime as Avalonia.Controls.ApplicationLifetimes.ISingleViewApplicationLifetime)?.MainView;
            var top = main == null ? null : Avalonia.Controls.TopLevel.GetTopLevel(main);
            if (top == null) { Report("no toplevel for the frame probe"); return; }
            var n = ++_probe;
            if (_probePending)
            {
                if (n % 5 == 0) Diag.Write("frame probe: still no frame (probe " + n + ")");
                if (n == 5) DumpJavaThreads();
                return;
            }
            _probePending = true;
            var asked = System.Diagnostics.Stopwatch.StartNew();
            top.RequestAnimationFrame(_ =>
            {
                _probePending = false;
                if (n % 10 == 1 || asked.ElapsedMilliseconds > 200) Diag.Write("frame probe " + n + ": frame after " + asked.ElapsedMilliseconds + "ms");
            });
        }

        /// <summary>Logs every Java thread's stack once, to see where the frame timer thread sits.</summary>
        private static void DumpJavaThreads()
        {
            try
            {
                foreach (var pair in Java.Lang.Thread.AllStackTraces)
                {
                    var t = pair.Key;
                    var frames = pair.Value ?? new Java.Lang.StackTraceElement[0];
                    var lines = new System.Text.StringBuilder();
                    for (var i = 0; i < Math.Min(10, frames.Length); i++) lines.Append(" <- ").Append(frames[i]);
                    Diag.Write("thread '" + t.Name + "' " + t.GetState() + lines);
                }
            }
            catch (Exception e) { Diag.Write("thread dump failed: " + e.Message); }
        }

        private sealed class DiagLogSink : Avalonia.Logging.ILogSink
        {
            public bool IsEnabled(Avalonia.Logging.LogEventLevel level, string area) => level >= Avalonia.Logging.LogEventLevel.Warning;

            public void Log(Avalonia.Logging.LogEventLevel level, string area, object source, string messageTemplate)
                => Diag.Write("avalonia " + level + " " + area + ": " + messageTemplate);

            public void Log(Avalonia.Logging.LogEventLevel level, string area, object source, string messageTemplate, params object[] propertyValues)
                => Diag.Write("avalonia " + level + " " + area + ": " + messageTemplate + " | " + string.Join(" | ", propertyValues ?? new object[0]));
        }

        private void Report(string state)
        {
            if (state == _lastRenderState) return;
            _lastRenderState = state;
            Diag.Write("render watch: " + state);
        }

        private static AvaloniaView FindAvaloniaView(Android.Views.View view)
        {
            if (view is AvaloniaView found) return found;
            if (view is Android.Views.ViewGroup group)
                for (var i = 0; i < group.ChildCount; i++)
                {
                    var inner = FindAvaloniaView(group.GetChildAt(i));
                    if (inner != null) return inner;
                }
            return null;
        }

        protected override void OnPause()
        {
            Dispatcher.UIThread.Post(() => Phone.Shell?.SetAppInFront(false));
            base.OnPause();
        }

        protected override void OnDestroy()
        {
            Phone.Exited -= OnPhoneExited;
            if (Current == this) Current = null;
            base.OnDestroy();
        }

        private void OnPhoneExited()
        {
            // "Stay signed in" is off and the list was closed: leave like closing the window.
            FinishAndRemoveTask();
        }

        /// <summary>Notification taps arrive here: open the chat, or answer a call.</summary>
        private void HandleIntent(Intent intent)
        {
            if (intent == null) return;
            var toast = intent.GetIntExtra(ExtraToast, 0);
            var room = intent.GetStringExtra(ExtraRoom);
            var answer = intent.GetBooleanExtra(ExtraAnswer, false);
            intent.RemoveExtra(ExtraToast);
            intent.RemoveExtra(ExtraRoom);
            intent.RemoveExtra(ExtraAnswer);
            if (toast == 0 && room == null) return;
            Dispatcher.UIThread.Post(() =>
            {
                if (toast != 0) AndroidPlatform.RunTap(toast);
                if (answer && room != null) AndroidPlatform.RunAnswer(room);
                else if (room != null) AndroidPlatform.RunCallTap(room);
            }, DispatcherPriority.Background);
        }

        public override void OnBackPressed()
        {
            // Back must go through Avalonia (base): it raises BackRequested, and the shell closes
            // the sheet or page on top, or sends the app away from the contact list. Overriding
            // this without calling base skipped all of that, so Back in a chat left the app.
            Diag.Write("back pressed");
            base.OnBackPressed();
        }

        internal void SendToBack() => MoveTaskToBack(true);

        internal void AskForNotifications()
        {
            if (Build.VERSION.SdkInt >= BuildVersionCodes.Tiramisu
                && CheckSelfPermission(Manifest.Permission.PostNotifications) != Permission.Granted)
            {
                RequestPermissions(new[] { Manifest.Permission.PostNotifications }, PermissionRequest + 1);
            }
        }

        /// <summary>
        /// The microphone before a call; the camera only when video is switched on, so a voice
        /// call doesn't ask for the camera. Answers whether what was asked for is allowed.
        /// </summary>
        internal Task<bool> RequestCallPermissionsAsync(bool camera)
        {
            var wanted = camera ? new[] { Manifest.Permission.RecordAudio, Manifest.Permission.Camera } : new[] { Manifest.Permission.RecordAudio };
            if (Granted(wanted)) return Task.FromResult(true);
            _permissionWanted = wanted;
            _permissionWait = new TaskCompletionSource<bool>();
            RequestPermissions(wanted, PermissionRequest);
            return _permissionWait.Task;
        }

        private string[] _permissionWanted;

        private bool Granted(string[] permissions)
        {
            foreach (var p in permissions) if (CheckSelfPermission(p) != Permission.Granted) return false;
            return true;
        }

        public override void OnRequestPermissionsResult(int requestCode, string[] permissions, Permission[] grantResults)
        {
            base.OnRequestPermissionsResult(requestCode, permissions, grantResults);
            if (requestCode != PermissionRequest) return;
            _permissionWait?.TrySetResult(Granted(_permissionWanted ?? new[] { Manifest.Permission.RecordAudio }));
            _permissionWait = null;
        }
    }
}
