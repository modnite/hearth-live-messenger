using System;
using System.Diagnostics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Controls.Primitives;
using Avalonia.Interactivity;
using Avalonia.VisualTree;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// Input/paint tracing to logcat (tag HLMDIAG): every press and release with the control it
    /// hit, how long until the next frame is drawn, checkbox and button clicks. Used to find why
    /// the phone UI felt dead.
    /// </summary>
    public static class Diag
    {
        private static readonly Stopwatch Clock = Stopwatch.StartNew();

        public static void Write(string text)
        {
#if ANDROID
            try { global::Android.Util.Log.Info("HLMDIAG", Clock.ElapsedMilliseconds + "ms " + text); } catch (Exception) { }
#endif
        }

        /// <summary>Logs when the next few frames arrive, and the element's opacity at each.</summary>
        public static void FrameTimes(Control element, string label, int count)
        {
            var top = TopLevel.GetTopLevel(element);
            if (top == null) { Write("frames " + label + ": no toplevel"); return; }
            var watch = Stopwatch.StartNew();
            var n = 0;
            void Next(TimeSpan _)
            {
                n++;
                Write("frame " + n + " " + label + " at " + watch.ElapsedMilliseconds + "ms opacity " + element.Opacity.ToString("0.00"));
                if (n < count) top.RequestAnimationFrame(Next);
            }
            top.RequestAnimationFrame(Next);
        }

        public static void Attach(TopLevel top)
        {
            if (top == null) return;
            Write("attach toplevel scaling=" + top.RenderScaling + " size=" + top.ClientSize);
            top.AddHandler(InputElement.PointerPressedEvent, (s, e) => Pointer("down", top, e), RoutingStrategies.Tunnel, true);
            top.AddHandler(InputElement.PointerReleasedEvent, (s, e) => Pointer("up", top, e), RoutingStrategies.Tunnel, true);
            top.AddHandler(InputElement.GotFocusEvent, (s, e) => Write("avalonia focus: " + Describe(e.Source as Visual)), RoutingStrategies.Bubble, true);
            top.AddHandler(Button.ClickEvent, (s, e) => Write("click " + Describe(e.Source as Visual)), RoutingStrategies.Bubble, true);
            top.AddHandler(ToggleButton.IsCheckedChangedEvent, (s, e) =>
                Write("checked " + Describe(e.Source as Visual) + " = " + (e.Source as ToggleButton)?.IsChecked), RoutingStrategies.Bubble, true);
        }

        private static void Pointer(string kind, TopLevel top, PointerEventArgs e)
        {
            var p = e.GetPosition(top);
            var hit = top.InputHitTest(p) as Visual;
            var t0 = Clock.ElapsedMilliseconds;
            Write(kind + " " + e.Pointer.Type + " at " + (int)p.X + "," + (int)p.Y + " hit " + Describe(hit));
            top.RequestAnimationFrame(_ => Write("frame after " + kind + ": " + (Clock.ElapsedMilliseconds - t0) + "ms"));
        }

        private static string Describe(Visual v)
        {
            if (v == null) return "(nothing)";
            var s = v.GetType().Name + (v is Control c && !string.IsNullOrEmpty(c.Name) ? "#" + c.Name : "");
            var named = v.GetVisualAncestors();
            foreach (var a in named)
            {
                if (a is Control ac && !string.IsNullOrEmpty(ac.Name)) { s += " in " + a.GetType().Name + "#" + ac.Name; break; }
            }
            return s;
        }
    }
}
