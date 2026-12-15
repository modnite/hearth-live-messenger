using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// A TextBox whose typing happens in a real Android text field laid exactly over it.
    ///
    /// Avalonia draws the page (the client's baked field art and cues stay as they are), but
    /// the caret, selection handles, keyboard, autocorrect, suggestions and password-manager
    /// autofill all come from Android's own EditText. The TextBox stays the model the shared
    /// window code talks to: Text, CaretIndex, TextChanged and the Enter key work as on Linux.
    /// Off the phone (the desktop preview) it is an ordinary TextBox.
    /// </summary>
    public class NativeTextBox : TextBox
    {
        public static readonly StyledProperty<NativeFieldKind> KindProperty =
            AvaloniaProperty.Register<NativeTextBox, NativeFieldKind>(nameof(Kind));

        /// <summary>
        /// The page's own hint for this field (the grey "Hearth username" text). On the phone the
        /// native field shows the hint itself, so Android hides it the moment there is text, and
        /// the page's copy is kept invisible.
        /// </summary>
        public static readonly StyledProperty<Control> CueProperty =
            AvaloniaProperty.Register<NativeTextBox, Control>(nameof(Cue));

        private static readonly List<NativeTextBox> Live = new List<NativeTextBox>();

        private INativeTextField _field;
        private bool _syncing;
        private bool _placeQueued;

        protected override Type StyleKeyOverride => typeof(TextBox);

        public NativeFieldKind Kind { get => GetValue(KindProperty); set => SetValue(KindProperty, value); }

        public Control Cue { get => GetValue(CueProperty); set => SetValue(CueProperty, value); }

        /// <summary>True while the native field is on screen and typing goes there.</summary>
        public bool IsNative => _field != null;

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (_field == null)
            {
                var kind = Kind;
                if (kind == NativeFieldKind.Text && PasswordChar != default(char)) kind = NativeFieldKind.Password;
                _field = Platform.CreateTextField(kind);
                if (_field != null)
                {
                    _field.TextEdited += OnNativeEdited;
                    _field.Submitted += OnNativeSubmitted;
                    _field.NextRequested += OnNativeNext;
                    _field.FocusChanged += OnNativeFocus;
                    _syncing = true;
                    _field.Text = Text ?? string.Empty;
                    _syncing = false;
                    _field.Enabled = IsEffectivelyEnabled && !IsReadOnly;
                    // Avalonia's own TextBox no longer takes focus or draws text: the native field
                    // does both. Its box (background and border) still draws, so a plain field in
                    // a sheet keeps its outline; fields over baked art are borderless anyway.
                    Focusable = false;
                    IsHitTestVisible = false;
                    Foreground = Avalonia.Media.Brushes.Transparent;
                    CaretBrush = Avalonia.Media.Brushes.Transparent;
                    SelectionBrush = Avalonia.Media.Brushes.Transparent;
                    SelectionForegroundBrush = Avalonia.Media.Brushes.Transparent;
                    AdoptCue();
                }
            }
            if (_field == null) return;
            Live.Add(this);
            LayoutUpdated += OnLayoutUpdated;
            PhoneShell.Changed += QueuePlace;
            QueuePlace();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            if (_field == null) return;
            Live.Remove(this);
            LayoutUpdated -= OnLayoutUpdated;
            PhoneShell.Changed -= QueuePlace;
            _field.Hide();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (_field == null || _syncing) return;
            if (change.Property == TextProperty)
            {
                var text = Text ?? string.Empty;
                if (_field.Text != text)
                {
                    _syncing = true;
                    _field.Text = text;
                    var caret = Math.Max(0, Math.Min(CaretIndex, text.Length));
                    _field.Select(caret, caret);
                    _syncing = false;
                }
            }
            else if (change.Property == CaretIndexProperty)
            {
                var length = (_field.Text ?? string.Empty).Length;
                var caret = Math.Max(0, Math.Min(CaretIndex, length));
                _syncing = true;
                _field.Select(caret, caret);
                _syncing = false;
            }
            else if (change.Property == CueProperty)
            {
                AdoptCue();
            }
            else if (change.Property == IsReadOnlyProperty || change.Property == IsEffectivelyEnabledProperty)
            {
                _field.Enabled = IsEffectivelyEnabled && !IsReadOnly;
            }
            else if (change.Property == BoundsProperty || change.Property == IsVisibleProperty)
            {
                QueuePlace();
            }
        }

        private void AdoptCue()
        {
            if (_field == null || Cue == null) return;
            var cue = Cue;
            string text = null;
            var color = "#6D6D6D";
            var italic = false;
            if (cue is Rendering.WlmText w)
            {
                text = w.Text;
                italic = w.IsItalic;
                if (w.Foreground is Avalonia.Media.ISolidColorBrush b)
                    color = "#" + b.Color.R.ToString("X2") + b.Color.G.ToString("X2") + b.Color.B.ToString("X2");
            }
            else if (cue is TextBlock t)
            {
                text = t.Text;
                italic = t.FontStyle == Avalonia.Media.FontStyle.Italic;
            }
            if (string.IsNullOrEmpty(text)) return;
            _field.SetHint(text, color, italic);
            // The page's copy stays laid out (the shared code still toggles it) but never draws.
            cue.Opacity = 0;
        }

        private void ShowCue(bool show)
        {
            if (_field == null || Cue == null) return;
            Cue.Opacity = show && string.IsNullOrEmpty(Text) ? 1 : 0;
        }

        /// <summary>Opens the keyboard on this field (the user's next tap would do the same).</summary>
        public void FocusNative()
        {
            if (_field == null) { Focus(); return; }
            _field.Focus();
        }

        // ------------------------------------------------------------------ native → model

        private void OnNativeEdited()
        {
            if (_syncing) return;
            _syncing = true;
            try
            {
                SetCurrentValue(TextProperty, _field.Text ?? string.Empty);
                SetCurrentValue(CaretIndexProperty, _field.SelectionEnd);
            }
            finally { _syncing = false; }
        }

        private void OnNativeSubmitted()
        {
            // The keyboard's action key is the Enter key: the composer sends, the sign-in
            // page's default button signs in, a dialog's default button confirms.
            var args = new KeyEventArgs
            {
                RoutedEvent = KeyDownEvent,
                Key = Key.Enter,
                Source = this,
            };
            RaiseEvent(args);
        }

        private void OnNativeNext()
        {
            var page = this.FindAncestorOfType<Window>();
            var mine = Live.Where(f => f.FindAncestorOfType<Window>() == page && f.IsEffectivelyVisible && f.IsEffectivelyEnabled)
                           .OrderBy(f => f.TranslatePoint(default, page)?.Y ?? 0).ToList();
            var i = mine.IndexOf(this);
            if (i >= 0 && i + 1 < mine.Count) mine[i + 1]._field.Focus();
            else OnNativeSubmitted();
        }

        private void OnNativeFocus(bool focused)
        {
            if (!focused) return;
            // Keep the field in view above the keyboard once the page has made room.
            DispatcherTimer.RunOnce(() => { if (_field != null && _field.HasFocus) this.BringIntoView(); }, TimeSpan.FromMilliseconds(350));
        }

        // ------------------------------------------------------------------ placement

        private void OnLayoutUpdated(object sender, EventArgs e) => Place();

        private void QueuePlace()
        {
            if (_placeQueued) return;
            _placeQueued = true;
            Dispatcher.UIThread.Post(() => { _placeQueued = false; Place(); }, DispatcherPriority.Render);
        }

        private void Place()
        {
            if (_field == null) return;
            var top = TopLevel.GetTopLevel(this);
            var page = this.FindAncestorOfType<Window>();
            var shell = PhoneShell.Current;
            if (top == null || !IsEffectivelyVisible || Bounds.Width < 1 || Bounds.Height < 1
                || (shell != null && page != null && shell.TopWindow != page))
            {
                _field.Hide();
                // Covered by a sheet: the page's own hint shows again in the empty field.
                ShowCue(true);
                return;
            }
            ShowCue(false);

            var toTop = this.TransformToVisual(top);
            if (toTop == null) { _field.Hide(); return; }
            var m = toTop.Value;
            var rect = new Rect(Bounds.Size).TransformToAABB(m);

            // A menu or popup over the field: Android's view sits above everything Avalonia
            // draws, so the field (hint, text, caret) would show through the menu. Step aside.
            var overlay = Avalonia.Controls.Primitives.OverlayLayer.GetOverlayLayer(top);
            if (overlay != null && overlay.Children.Any(c => c.IsVisible && c.Bounds.Intersects(rect)))
            {
                _field.Hide();
                ShowCue(true);
                return;
            }

            // Clip to what the nearest scroller shows, so a field scrolled under the
            // caption or off the bottom is cut where the page cuts it.
            var clip = new Rect(top.ClientSize);
            Visual v = this.GetVisualParent();
            while (v != null && v != top)
            {
                if (v is ScrollViewer || v.ClipToBounds)
                {
                    var t = v.TransformToVisual(top);
                    if (t != null) clip = clip.Intersect(new Rect(v.Bounds.Size).TransformToAABB(t.Value));
                }
                v = v.GetVisualParent();
            }
            clip = clip.Intersect(rect);
            if (clip.Width < 1 || clip.Height < 1) { _field.Hide(); return; }

            var px = top.RenderScaling;
            var scale = Math.Abs(m.M22) > 0 ? Math.Abs(m.M22) : 1;
            var inset = Math.Max(2, Padding.Left + BorderThickness.Left) * scale * px;
            _field.Place(Scale(rect, px), Scale(clip, px), FontSize * scale * px, inset);
        }

        private static Rect Scale(Rect r, double s) => new Rect(r.X * s, r.Y * s, r.Width * s, r.Height * s);
    }
}
