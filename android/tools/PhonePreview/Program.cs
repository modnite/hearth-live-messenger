using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Media.Imaging;
using Avalonia.Threading;
using Avalonia.VisualTree;
using Avalonia.LogicalTree;
using Avalonia.Layout;
using HearthLiveMessenger.App.Mobile;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.Preview
{
    /// <summary>
    /// Walks the phone pages against a test Hearth server and saves screenshots:
    ///   dotnet run -- http://localhost:8080 out-dir [alice-room] [group-room]
    /// The test accounts are che, alice and bob (password "password123").
    /// </summary>
    internal static class Program
    {
        private static Avalonia.Controls.Window _window;
        private static string _out;

        public static int Main(string[] args)
        {
            var server = args.Length > 0 ? args[0] : "http://localhost:8080";
            _out = args.Length > 1 ? args[1] : "shots";
            var aliceRoom = args.Length > 2 ? args[2] : null;
            var groupRoom = args.Length > 3 ? args[3] : null;
            Directory.CreateDirectory(_out);

            Environment.SetEnvironmentVariable("HEARTH_URL", server);
            Platform.DataRoot = Path.Combine(Path.GetTempPath(), "hlm-preview-" + Guid.NewGuid().ToString("N"));

            AppBuilder.Configure<App>()
                .UseSkia()
                .UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = false })
                .With(new Avalonia.Media.FontManagerOptions { DefaultFamilyName = Rendering.WlmFonts.FamilyName })
                .SetupWithoutStarting();
            // Like Android: every popup is drawn in the window's overlay layer, so the shots show it.
            Application.Current.Styles.Add(new Avalonia.Styling.Style(x => Avalonia.Styling.Selectors.OfType<Avalonia.Controls.Primitives.Popup>(x))
            {
                Setters = { new Avalonia.Styling.Setter(Avalonia.Controls.Primitives.Popup.ShouldUseOverlayLayerProperty, true) },
            });

            var shell = Phone.Start();
            _window = new Avalonia.Controls.Window { Width = 320, Height = 651, Content = shell };
            _window.Show();
            Pump(800);
            Shot("01-signin");

            // A second account online, so the list shows presence and messages arrive live.
            var alice = new HearthAccount(server, Path.Combine(Platform.DataRoot, "alice.json"));
            var bob = new HearthAccount(server, Path.Combine(Platform.DataRoot, "bob.json"));
            Run(alice.SignInAsync("alice", "password123", false, false, false, null, CancellationToken.None));
            Run(bob.SignInAsync("bob", "password123", false, false, false, null, CancellationToken.None));
            Pump(1500);
            Run(bob.Session.Realtime.SetPresenceAsync("busy", "back at 6"));

            var main = Phone.Main;
            main.FindControl<TextBox>("Username").Text = "che";
            main.FindControl<TextBox>("Password").Text = "password123";
            main.FindControl<Button>("SignInButton").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            WaitFor(() => main.FindControl<Grid>("SignedInView").IsVisible, 10000);
            Pump(3000);
            Shot("02-contacts");
            if (Environment.GetEnvironmentVariable("HISTTEST") != null && aliceRoom != null)
            {
                if (Environment.GetEnvironmentVariable("HISTTEST") == "old")
                {
                    // Old behaviour: the session thinks history was already loaded.
                    var set = (System.Collections.Generic.HashSet<string>)typeof(HearthSession).GetField("_historyLoaded", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(Phone.Account.Session);
                    set.Add(aliceRoom);
                }
                Run(alice.Session.Api.SendMessageAsync(aliceRoom, "live message " + DateTime.Now.ToString("HH:mm:ss")));
                Pump(1500);
                Phone.OpenRoom(aliceRoom);
                Pump(3000);
                var conv = shell.Pages.OfType<ConversationWindow>().FirstOrDefault();
                var store = Phone.Account.Session.StoreFor(aliceRoom);
                Console.WriteLine("HISTTEST " + Environment.GetEnvironmentVariable("HISTTEST") + ": messages in store " + store.Messages.Count());
                Shot("hist-" + Environment.GetEnvironmentVariable("HISTTEST"));
                return 0;
            }
            if (Environment.GetEnvironmentVariable("FAKEBARS") == "1")
            {
                var f = typeof(PhoneShell).GetField("_topFill", BindingFlags.NonPublic | BindingFlags.Instance);
                var top = (Border)f.GetValue(shell);
                top.Height = 51.81;
                var pages = (Control)typeof(PhoneShell).GetField("_pages", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(shell);
                pages.Margin = new Thickness(0, 51.81, 0, 24);
                shell.RefreshChrome();
                Pump(500);
                Console.WriteLine("topfill bg=" + top.Background + " bounds=" + top.Bounds + " visible=" + top.IsEffectivelyVisible + " z=" + top.ZIndex);
                Shot("02b-bars");
                return 0;
            }

            if (aliceRoom != null)
            {
                Phone.OpenRoom(aliceRoom);
                Pump(3000);
                Shot("03-conversation");

                var conversation = shell.Pages.OfType<ConversationWindow>().FirstOrDefault();
                if (conversation != null)
                {
                    var hit = conversation.FindControl<Control>("EmoticonHit");
                    Invoke(conversation, "OnEmoticonClick", hit);
                    Pump(800);
                    Shot("04-emoticons");
                    conversation.FindControl<Avalonia.Controls.Primitives.Popup>("EmoticonPopup").IsOpen = false;

                    Run(alice.Session.Realtime.SendNudgeAsync(aliceRoom));
                    Pump(400);
                    Shot("05-nudge");
                    Pump(2500);
                    conversation.Close();
                    Pump(500);
                }

                // A message while the list is showing: the in-app toast.
                Run(alice.Session.Api.SendMessageAsync(aliceRoom, "did you get my nudge? :P"));
                Pump(700);
                Shot("06-toast");
                Pump(5000);
            }

            if (groupRoom != null)
            {
                Phone.OpenRoom(groupRoom);
                Pump(3000);
                Shot("07-group");
                shell.TopWindow?.Close();
                Pump(500);
            }

            main.ShowOptions();
            Pump(800);
            Shot("08-options");
            Dump(shell.TopWindow, 0);
            Pump(500);
            Shot("08b-options");
            shell.TopWindow?.Close();
            Pump(300);

            if (aliceRoom != null)
            {
                var room = Phone.Account.Session.Rooms.First(r => r.Id == aliceRoom);
                var call = new CallWindow(Phone.Account, room, "Alice", true, "Alice");
                call.Show();
                Pump(800);
                Shot("09-incoming-call");
                call.Close();
                Pump(300);
            }

            Invoke(main, "OnStatusMenuClick");
            Pump(600);
            Shot("10-status-menu");
            foreach (var t in Avalonia.Controls.Primitives.OverlayLayer.GetOverlayLayer(_window).GetVisualDescendants().OfType<Rendering.WlmText>())
            {
                Console.WriteLine($"wlm '{t.Text}' bounds={t.Bounds} vis={t.IsEffectivelyVisible} op={t.Opacity} fg={t.Foreground}");
                var c = t.GetVisualParent() as Canvas;
                if (c != null) Console.WriteLine("  index " + c.Children.IndexOf(t) + " of " + c.Children.Count + " z=" + t.ZIndex + " clip=" + t.Clip + " parentchain=" + string.Join(">", t.GetVisualAncestors().Take(6).Select(a => a.GetType().Name + (a.Opacity < 1 ? "(op" + a.Opacity + ")" : ""))));
                using var bmp = new RenderTargetBitmap(new PixelSize(400, 200), new Vector(96, 96));
                bmp.Render(t.GetVisualParent()); bmp.Save("/tmp/claude-0/r4/canvas-only.png");
                var hostv = t.GetVisualAncestors().OfType<Avalonia.Controls.Primitives.OverlayPopupHost>().First();
                using var bmp2 = new RenderTargetBitmap(new PixelSize(1000, 400), new Vector(324, 324));
                bmp2.Render(hostv); bmp2.Save("/tmp/claude-0/r4/host-only.png");
                foreach (var a in t.GetVisualAncestors().Take(8)) Console.WriteLine("   " + a.GetType().Name + " b=" + a.Bounds + " rt=" + a.RenderTransform?.Value + " clip=" + a.ClipToBounds);
            }
            CloseOverlays();

            Invoke(main, "OpenMainMenu");
            Pump(600);
            Shot("11-main-menu");
            CloseOverlays();

            var aliceId = alice.Me?.Id;
            var aliceRow = main.FindControl<StackPanel>("ContactRows").Children.OfType<Grid>()
                .FirstOrDefault(r => r.Tag as string == "row:" + aliceId);
            Console.WriteLine("alice row: " + (aliceRow != null));
            aliceRow?.RaiseEvent(new Avalonia.Input.HoldingRoutedEventArgs(Avalonia.Input.HoldingState.Started, new Point(20, 10), Avalonia.Input.PointerType.Touch));
            Pump(600);
            Shot("12-contact-menu");
            CloseOverlays();

            Console.WriteLine("done");
            return 0;
        }

        private static void CloseOverlays()
        {
            foreach (var popup in _window.GetVisualDescendants().OfType<Avalonia.Controls.Primitives.Popup>().ToList()) popup.IsOpen = false;
            foreach (var menu in _window.GetLogicalDescendants().OfType<ContextMenu>().ToList()) menu.Close();
            var layer = Avalonia.Controls.Primitives.OverlayLayer.GetOverlayLayer(_window);
            foreach (var host in layer.Children.ToList())
                if (((ILogical)host).LogicalParent is Avalonia.Controls.Primitives.Popup p) p.IsOpen = false;
            Pump(100);
            Console.WriteLine("overlay children left: " + layer?.Children.Count);
            Pump(300);
        }

        private static void Dump(Avalonia.Visual v, int depth)
        {
            if (v == null || depth > 7) return;
            var p = v.GetVisualParent();
            Console.WriteLine(new string(' ', depth * 2) + v.GetType().Name + " " + v.Bounds + (v is Control c && c.Name != null ? " #" + c.Name : ""));
            if (depth == 0) { var q = p; int k = 0; while (q != null && k++ < 8) { Console.WriteLine("  ^ " + q.GetType().Name + " " + q.Bounds + " " + (q as Layoutable)?.DesiredSize); q = q.GetVisualParent(); } }
            foreach (var child in v.GetVisualChildren()) Dump(child, depth + 1);
        }

        private static void Invoke(object target, string method, params object[] args)
        {
            var m = target.GetType().GetMethod(method, BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            if (m == null) { Console.WriteLine("no method " + method); return; }
            try { m.Invoke(target, m.GetParameters().Length == 0 ? null : args); }
            catch (Exception ex) { Console.WriteLine(method + ": " + ex.InnerException?.Message); }
        }

        private static void Run(Task task)
        {
            while (!task.IsCompleted)
            {
                Dispatcher.UIThread.RunJobs();
                Thread.Sleep(10);
            }
            if (task.IsFaulted) Console.WriteLine("task: " + task.Exception?.GetBaseException().Message);
        }

        private static void Pump(int ms)
        {
            var watch = Stopwatch.StartNew();
            while (watch.ElapsedMilliseconds < ms)
            {
                Dispatcher.UIThread.RunJobs();
                AvaloniaHeadlessPlatform.ForceRenderTimerTick();
                Thread.Sleep(15);
            }
        }

        private static void WaitFor(Func<bool> condition, int ms)
        {
            var watch = Stopwatch.StartNew();
            while (!condition() && watch.ElapsedMilliseconds < ms) Pump(50);
            if (!condition()) Console.WriteLine("timed out waiting");
        }

        private static void Shot(string name)
        {
            Dispatcher.UIThread.RunJobs();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick();
            var size = new PixelSize(1080, 2197);
            using (var bitmap = new RenderTargetBitmap(size, new Vector(324, 324)))
            {
                bitmap.Render(_window);
                bitmap.Save(Path.Combine(_out, name + ".png"));
            }
            Console.WriteLine("shot " + name);
        }
    }
}
