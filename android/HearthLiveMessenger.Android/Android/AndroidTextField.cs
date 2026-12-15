using System.Linq;
using System;
using Android.App;
using Android.Content;
using Android.Graphics;
using Android.Graphics.Drawables;
using Android.OS;
using Android.Text;
using Android.Views;
using Android.Views.InputMethods;
using Android.Widget;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App.Droid
{
    /// <summary>
    /// A real Android EditText laid over a NativeTextBox, in a transparent layer above the
    /// Avalonia view. Touches outside the fields fall through that layer to Avalonia.
    /// </summary>
    internal sealed class AndroidTextField : INativeTextField
    {
        private static readonly System.Collections.Generic.List<AndroidTextField> Live = new System.Collections.Generic.List<AndroidTextField>();
        private static FrameLayout _layer;
        private static Activity _layerActivity;
        private static Typeface _typeface;

        private readonly Activity _activity;
        private readonly NativeFieldKind _kind;
        private readonly FrameLayout _clip;
        private readonly EditText _edit;
        private bool _setting;
        private bool _shown;
        private Avalonia.Rect _field, _clipRect;
        private double _font, _inset;

        public event Action TextEdited;
        public event Action Submitted;
        public event Action NextRequested;
        public event Action<bool> FocusChanged;

        public static INativeTextField Create(NativeFieldKind kind)
        {
            var activity = MainActivity.Current;
            return activity == null ? null : new AndroidTextField(activity, kind);
        }

        private AndroidTextField(Activity activity, NativeFieldKind kind)
        {
            _activity = activity;
            _kind = kind;
            _clip = new FrameLayout(activity) { Visibility = ViewStates.Gone };
            _clip.SetClipChildren(true);
            _edit = new EditText(activity);
            _edit.Background = null;
            _edit.SetPadding(0, 0, 0, 0);
            _edit.SetIncludeFontPadding(false);
            _edit.SetTextColor(Color.ParseColor("#333333"));
            _edit.SetHighlightColor(Color.Argb(0x55, 0x33, 0x99, 0xFF));
            _edit.Gravity = GravityFlags.CenterVertical | GravityFlags.Start;
            _edit.SetSingleLine(true);
            _edit.SetHorizontallyScrolling(true);
            _edit.Typeface = Font(activity);
            Configure(kind);

            _edit.AfterTextChanged += (s, e) => { if (!_setting) TextEdited?.Invoke(); };
            _edit.EditorAction += OnEditorAction;
            _edit.FocusChange += (s, e) => FocusChanged?.Invoke(e.HasFocus);
            _clip.AddView(_edit, new FrameLayout.LayoutParams(0, 0));
            Layer(activity).AddView(_clip, new FrameLayout.LayoutParams(0, 0));
            Live.Add(this);
        }

        private void Configure(NativeFieldKind kind)
        {
            var type = InputTypes.ClassText;
            var action = ImeAction.Done;
            string hint = null;
            switch (kind)
            {
                case NativeFieldKind.Username:
                    // A username is never a word: no autocorrect, no suggestions, no capitals.
                    type |= InputTypes.TextVariationVisiblePassword | InputTypes.TextFlagNoSuggestions;
                    action = ImeAction.Next;
                    hint = View.AutofillHintUsername;
                    break;
                case NativeFieldKind.Password:
                    type |= InputTypes.TextVariationPassword;
                    action = ImeAction.Go;
                    hint = View.AutofillHintPassword;
                    break;
                case NativeFieldKind.Message:
                    type |= InputTypes.TextFlagCapSentences | InputTypes.TextFlagAutoCorrect;
                    action = ImeAction.Send;
                    break;
                case NativeFieldKind.Search:
                    type |= InputTypes.TextFlagNoSuggestions;
                    action = ImeAction.Search;
                    break;
                case NativeFieldKind.Name:
                    type |= InputTypes.TextVariationPersonName | InputTypes.TextFlagCapWords;
                    break;
                default:
                    type |= InputTypes.TextFlagCapSentences | InputTypes.TextFlagAutoCorrect;
                    break;
            }
            _edit.InputType = type;
            _edit.ImeOptions = (ImeAction)((int)action | (int)ImeFlags.NoExtractUi | (int)ImeFlags.NoFullscreen);
            if (kind == NativeFieldKind.Password)
                _edit.TransformationMethod = Android.Text.Method.PasswordTransformationMethod.Instance;
            // The client's own font, not Roboto, so typed text matches the page around it.
            _edit.Typeface = _typeface;

            if (Build.VERSION.SdkInt >= BuildVersionCodes.O)
            {
                if (hint != null)
                {
                    _edit.SetAutofillHints(hint);
                    _edit.ImportantForAutofill = ImportantForAutofill.Yes;
                }
                else
                {
                    _edit.ImportantForAutofill = ImportantForAutofill.No;
                }
            }
            if (Build.VERSION.SdkInt >= BuildVersionCodes.Q)
            {
                var caret = new GradientDrawable();
                caret.SetColor(Color.ParseColor("#333333"));
                caret.SetSize(Px(1.5f), 1);
                _edit.TextCursorDrawable = caret;
            }
        }

        private void OnEditorAction(object sender, TextView.EditorActionEventArgs e)
        {
            var action = e.ActionId;
            if (action == ImeAction.Next)
            {
                e.Handled = true;
                NextRequested?.Invoke();
                return;
            }
            if (action == ImeAction.Search)
            {
                e.Handled = true;
                HideKeyboard();
                return;
            }
            if (action == ImeAction.Done || action == ImeAction.Go || action == ImeAction.Send
                || (action == ImeAction.Unspecified && e.Event?.Action == KeyEventActions.Down))
            {
                e.Handled = true;
                // Done and Go close the keyboard; Send keeps it up for the next message.
                if (action != ImeAction.Send) HideKeyboard();
                Submitted?.Invoke();
                return;
            }
            e.Handled = false;
        }

        // ------------------------------------------------------------------ INativeTextField

        public string Text
        {
            get => _edit.Text ?? string.Empty;
            set
            {
                value ??= string.Empty;
                if ((_edit.Text ?? string.Empty) == value) return;
                _setting = true;
                try { _edit.Text = value; }
                finally { _setting = false; }
            }
        }

        public int SelectionStart => Math.Max(0, _edit.SelectionStart);
        public int SelectionEnd => Math.Max(0, _edit.SelectionEnd);

        public void Select(int start, int end)
        {
            var length = (_edit.Text ?? string.Empty).Length;
            start = Math.Max(0, Math.Min(start, length));
            end = Math.Max(0, Math.Min(end, length));
            if (_edit.SelectionStart == start && _edit.SelectionEnd == end) return;
            _edit.SetSelection(start, end);
        }

        public bool Enabled { set => _edit.Enabled = value; }

        public bool HasFocus => _edit.HasFocus;

        public void SetHint(string text, string color, bool italic)
        {
            var hint = new SpannableString(text ?? string.Empty);
            if (italic)
                hint.SetSpan(new Android.Text.Style.StyleSpan(TypefaceStyle.Italic), 0, hint.Length(), SpanTypes.ExclusiveExclusive);
            _edit.HintFormatted = hint;
            try { _edit.SetHintTextColor(Color.ParseColor(color)); } catch { }
        }

        public void Place(Avalonia.Rect field, Avalonia.Rect clip, double fontPixels, double insetPixels)
        {
            var layer = Layer(_activity);
            if (_clip.Parent != layer)
            {
                (_clip.Parent as ViewGroup)?.RemoveView(_clip);
                layer.AddView(_clip, new FrameLayout.LayoutParams(0, 0));
            }
            if (_shown && field == _field && clip == _clipRect && Math.Abs(fontPixels - _font) < 0.01 && Math.Abs(insetPixels - _inset) < 0.01)
                return;
            _field = field;
            _clipRect = clip;
            _font = fontPixels;
            _inset = insetPixels;
            _shown = true;

            var offset = AvaloniaOffset(layer);
            var cx = (int)Math.Round(clip.X) + offset.X;
            var cy = (int)Math.Round(clip.Y) + offset.Y;
            var clipParams = new FrameLayout.LayoutParams((int)Math.Round(clip.Width), (int)Math.Round(clip.Height))
            {
                LeftMargin = cx,
                TopMargin = cy,
                Gravity = GravityFlags.Top | GravityFlags.Left,
            };
            var editParams = new FrameLayout.LayoutParams((int)Math.Round(field.Width), (int)Math.Round(field.Height))
            {
                LeftMargin = (int)Math.Round(field.X - clip.X),
                TopMargin = (int)Math.Round(field.Y - clip.Y),
                Gravity = GravityFlags.Top | GravityFlags.Left,
            };
            _clip.LayoutParameters = clipParams;
            _edit.LayoutParameters = editParams;
            _edit.SetTextSize(Android.Util.ComplexUnitType.Px, (float)fontPixels);
            var inset = (int)Math.Round(insetPixels);
            _edit.SetPadding(inset, 0, inset, 0);
            _clip.Visibility = ViewStates.Visible;
        }

        public void Hide()
        {
            if (!_shown) return;
            _shown = false;
            var hadFocus = _edit.HasFocus;
            HearthLiveMessenger.App.Mobile.Diag.Write("field hide '" + _edit.Hint + "' hadFocus=" + hadFocus);
            if (hadFocus) _edit.ClearFocus();
            _clip.Visibility = ViewStates.Gone;
            if (hadFocus)
            {
                // Android hands focus to the next field when this one goes; the keyboard must
                // still close (closing a sheet used to leave it open over the page beneath).
                HideKeyboard();
                _edit.PostDelayed(HideKeyboard, 120);
            }
        }

        public void Focus()
        {
            if (!_shown) return;
            _edit.RequestFocus();
            _edit.SetSelection((_edit.Text ?? string.Empty).Length);
            var imm = (InputMethodManager)_activity.GetSystemService(Context.InputMethodService);
            imm?.ShowSoftInput(_edit, ShowFlags.Implicit);
        }

        public void Dispose()
        {
            Hide();
            Live.Remove(this);
            (_clip.Parent as ViewGroup)?.RemoveView(_clip);
        }

        // ------------------------------------------------------------------ helpers

        private void HideKeyboard()
        {
            var imm = (InputMethodManager)_activity.GetSystemService(Context.InputMethodService);
            var token = _activity.Window?.DecorView?.WindowToken ?? _edit.WindowToken;
            imm?.HideSoftInputFromWindow(token, HideSoftInputFlags.None);
        }

        private int Px(float dp) => (int)Math.Max(1, Math.Round(dp * _activity.Resources.DisplayMetrics.Density));

        private static Typeface Font(Context context)
        {
            if (_typeface != null) return _typeface;
            try { _typeface = Typeface.CreateFromAsset(context.Assets, "fonts/selawk.ttf"); }
            catch { _typeface = Typeface.Default; }
            return _typeface;
        }

        /// <summary>The transparent layer over the whole activity that holds every field.</summary>
        private static FrameLayout Layer(Activity activity)
        {
            if (_layer != null && _layerActivity == activity && _layer.Parent != null) return _layer;
            _layer = new FrameLayout(activity) { Clickable = false, Focusable = false };
            _layerActivity = activity;
            activity.AddContentView(_layer, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MatchParent, ViewGroup.LayoutParams.MatchParent));
            return _layer;
        }

        /// <summary>Where the Avalonia view starts inside the layer, in pixels.</summary>
        private static (int X, int Y) AvaloniaOffset(FrameLayout layer)
        {
            if (layer.Parent is not ViewGroup content) return (0, 0);
            View avalonia = null;
            for (var i = 0; i < content.ChildCount; i++)
            {
                var child = content.GetChildAt(i);
                if (child != layer) { avalonia = child; break; }
            }
            if (avalonia == null) return (0, 0);
            var a = new int[2];
            var b = new int[2];
            avalonia.GetLocationInWindow(a);
            layer.GetLocationInWindow(b);
            return (a[0] - b[0], a[1] - b[1]);
        }
    }
}
