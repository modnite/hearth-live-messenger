using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App.Mobile
{
    /// <summary>
    /// The phone's one screen. Holds the shared code's windows as a stack of pages
    /// (only the top one visible), dialogs as sheets over them, and the in-app
    /// toast. Each page is scaled so its layout's design width fills the screen,
    /// which keeps the pixel-placed art and labels exactly where they were drawn.
    /// </summary>
    public sealed class PhoneShell : UserControl
    {
        public static PhoneShell Current { get; private set; }

        /// <summary>Height of the caption strip drawn above pages that have one, in screen units.</summary>
        public const double CaptionHeight = 44;

        private readonly Grid _pages = new Grid();
        // The app draws behind the status bar and the navigation bar (edge to edge): these
        // strips carry the top page's colours there, so the bars blend into the page.
        private readonly Border _topFill = new Border { VerticalAlignment = VerticalAlignment.Top, IsHitTestVisible = false };
        private readonly Border _bottomFill = new Border { VerticalAlignment = VerticalAlignment.Bottom, IsHitTestVisible = false };
        // Sideways, the camera cutout (and on some phones the navigation bar) leaves a strip at the left
        // or right edge. These strips repeat the page's own edge column there, so the header's blue runs
        // on into the strip instead of stopping at a white bar.
        private readonly Border _leftFill = new Border { HorizontalAlignment = HorizontalAlignment.Left, IsHitTestVisible = false };
        private readonly Border _rightFill = new Border { HorizontalAlignment = HorizontalAlignment.Right, IsHitTestVisible = false };
        private Size _sideFillSize;
        private Control _sideFillPage;
        private Thickness _safeArea;
        private double _keyboard;
        private readonly Grid _dialogs = new Grid { IsVisible = false };
        private readonly Panel _toasts = new Panel { IsHitTestVisible = true };
        private readonly List<PageHost> _stack = new List<PageHost>();
        private readonly List<DialogHost> _dialogStack = new List<DialogHost>();
        private bool _appInFront = true;
        private bool _diagAttached;

        public PhoneShell()
        {
            Current = this;
            Background = Brushes.White;
            // Avalonia pads the top-level content by the system bars on its own
            // (TopLevel.AutoSafeAreaPadding, on by default). This shell already keeps pages
            // clear of the bars and paints the strips behind them, so that padding counted
            // the bars twice: pages sat a bar too low and the strips landed under the bars,
            // leaving the white shell background behind the status and navigation bars.
            TopLevel.SetAutoSafeAreaPadding(this, false);
            var root = new Grid();
            root.Children.Add(_topFill);
            root.Children.Add(_bottomFill);
            root.Children.Add(_leftFill);
            root.Children.Add(_rightFill);
            _pages.LayoutUpdated += (s, e) => UpdateSideFills(false);
            root.Children.Add(_pages);
            root.Children.Add(_dialogs);
            root.Children.Add(_toasts);
            Content = root;
        }

        public TopLevel TopLevel => TopLevel.GetTopLevel(this);

        /// <summary>Raised when the main page asks to leave the app (Back on the contact list).</summary>
        public event Action SendToBackRequested;

        /// <summary>A page or sheet came or went: native text fields re-check whether they show.</summary>
        public static event Action Changed;

        public Window TopWindow => _dialogStack.Count > 0 ? _dialogStack[_dialogStack.Count - 1].Window
            : (_stack.Count > 0 ? _stack[_stack.Count - 1].Window : null);

        public IEnumerable<Window> Pages => _stack.Select(p => p.Window);

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            var top = TopLevel;
            if (top != null)
            {
                top.BackRequested -= OnBackRequested;
                top.BackRequested += OnBackRequested;
            }
            if (!_diagAttached && top != null) { _diagAttached = true; Diag.Attach(top); }
            Platform.KeyboardOverlapChanged -= OnKeyboardOverlap;
            Platform.KeyboardOverlapChanged += OnKeyboardOverlap;
            var insets = top?.InsetsManager;
            if (insets != null && !Platform.Has("noedge"))
            {
                insets.DisplayEdgeToEdge = true;
                // Avalonia turns on the translucent bar flags with edge-to-edge, which lays a grey
                // scrim over the strips this shell colours: the activity clears them again.
                Platform.EdgeToEdgeApplied();
                insets.SafeAreaChanged -= OnSafeAreaChanged;
                insets.SafeAreaChanged += OnSafeAreaChanged;
            }
            UpdateInsets();
            WatchOverlay();
        }

        private Avalonia.Controls.Primitives.OverlayLayer _overlay;

        /// <summary>Menus and popups open in the overlay layer: native fields under one must hide.</summary>
        private void WatchOverlay()
        {
            var top = TopLevel;
            var overlay = top == null ? null : Avalonia.Controls.Primitives.OverlayLayer.GetOverlayLayer(top);
            if (overlay == null)
            {
                if (top != null) Avalonia.Threading.Dispatcher.UIThread.Post(WatchOverlay, Avalonia.Threading.DispatcherPriority.Loaded);
                return;
            }
            if (overlay == _overlay) return;
            _overlay = overlay;
            overlay.Children.CollectionChanged += (s, e) =>
            {
                // Once the popup has been measured and placed, let the fields re-check.
                Avalonia.Threading.Dispatcher.UIThread.Post(() => Changed?.Invoke(), Avalonia.Threading.DispatcherPriority.Loaded);
            };
        }

        private void OnSafeAreaChanged(object sender, Avalonia.Controls.Platform.SafeAreaChangedArgs e) => UpdateInsets();

        /// <summary>Keeps pages, sheets and toasts clear of the system bars and the keyboard.</summary>
        private void UpdateInsets()
        {
            var insets = TopLevel?.InsetsManager;
            _safeArea = insets != null && insets.DisplaysEdgeToEdge ? insets.SafeAreaPadding : default;
            Diag.Write("insets edge=" + (insets?.DisplaysEdgeToEdge) + " safe=" + _safeArea + " keyboard=" + _keyboard + " bounds=" + Bounds);
            var bottom = Math.Max(_safeArea.Bottom, _keyboard);
            var margin = new Thickness(_safeArea.Left, _safeArea.Top, _safeArea.Right, bottom);
            _pages.Margin = margin;
            // Sheets sit centred in what the bars and the keyboard leave free, so a sheet's
            // buttons stay above the keyboard while its field is being typed in.
            foreach (var dialog in _dialogStack) dialog.SetFreeArea(margin);
            _toasts.Margin = new Thickness(0, _safeArea.Top, 0, 0);
            _topFill.Height = _safeArea.Top;
            _bottomFill.Height = _safeArea.Bottom;
            _leftFill.Width = _safeArea.Left;
            _rightFill.Width = _safeArea.Right;
            _leftFill.Margin = _rightFill.Margin = new Thickness(0, _safeArea.Top, 0, bottom);
            RefreshChrome();
            Changed?.Invoke();
        }

        /// <summary>Colours the system bar strips (and picks their icon shade) for the top page.</summary>
        public void RefreshChrome()
        {
            var page = _stack.Count > 0 ? _stack[_stack.Count - 1].Window : null;
            IBrush top = null, bottom = null;
            if (page != null)
            {
                top = PhoneChrome.GetTopFill(page)
                    ?? (PhoneChrome.GetShowCaption(page) ? new SolidColorBrush(Color.FromRgb(0xC9, 0xDD, 0xF2)) : page.Background);
                bottom = PhoneChrome.GetBottomFill(page) ?? page.Background;
            }
            _topFill.Background = top ?? Brushes.White;
            _bottomFill.Background = bottom ?? Brushes.White;
            // Sideways, the camera cutout leaves a strip at the left or right edge: give it the page's colour, not white.
            Background = bottom ?? Brushes.White;
            Platform.SetSystemBarIcons(IsLight(_topFill.Background), IsLight(_bottomFill.Background));
            UpdateSideFills(true);
            Avalonia.Threading.Dispatcher.UIThread.Post(() =>
            {
                var shown = _stack.Count > 0 ? _stack[_stack.Count - 1].Window : null;
                Diag.Write("chrome: top fill " + _topFill.Bounds + " " + Describe(_topFill.Background) + ", bottom fill " + _bottomFill.Bounds
                    + ", page " + shown?.GetType().Name + " origin " + shown?.TranslatePoint(default, this) + ", pages margin " + _pages.Margin);
            }, Avalonia.Threading.DispatcherPriority.Background);
        }

        /// <summary>Points the side strips at the top page's outermost columns, stretched sideways.</summary>
        private void UpdateSideFills(bool force)
        {
            if (_safeArea.Left <= 0 && _safeArea.Right <= 0)
            {
                if (_leftFill.Background != null || _rightFill.Background != null) _leftFill.Background = _rightFill.Background = null;
                _sideFillPage = null;
                return;
            }
            var page = _stack.Count > 0 ? _stack[_stack.Count - 1] : null;
            var size = page?.Bounds.Size ?? default;
            if (!force && page == _sideFillPage && size == _sideFillSize) return;
            _sideFillPage = page;
            _sideFillSize = size;
            if (page == null || size.Width < 2 || size.Height < 1)
            {
                _leftFill.Background = _rightFill.Background = Background;
                return;
            }
            VisualBrush Column(double x) => new VisualBrush
            {
                Visual = page,
                SourceRect = new RelativeRect(x, 0, 1, size.Height, RelativeUnit.Absolute),
                DestinationRect = new RelativeRect(0, 0, 1, 1, RelativeUnit.Relative),
                Stretch = Stretch.Fill,
                TileMode = TileMode.None,
            };
            _leftFill.Background = _safeArea.Left > 0 ? Column(0) : null;
            _rightFill.Background = _safeArea.Right > 0 ? Column(size.Width - 1) : null;
            Diag.Write("side fills: left " + _safeArea.Left + " right " + _safeArea.Right + " from " + page.Window?.GetType().Name + " " + size);
        }

        private static string Describe(IBrush brush) => brush is ISolidColorBrush solid ? solid.Color.ToString() : brush?.GetType().Name ?? "null";

        private static bool IsLight(IBrush brush)
        {
            Color c;
            if (brush is ISolidColorBrush solid) c = solid.Color;
            else if (brush is IGradientBrush gradient && gradient.GradientStops.Count > 0) c = gradient.GradientStops[0].Color;
            else return true;
            return (0.299 * c.R + 0.587 * c.G + 0.114 * c.B) > 160;
        }

        /// <summary>
        /// The on-screen keyboard covers the bottom of the app: lift the pages above it so the
        /// field being typed in, the composer and the Send button stay in sight.
        /// </summary>
        private void OnKeyboardOverlap(double pixels)
        {
            var scaling = TopLevel?.RenderScaling ?? 1;
            var bottom = Math.Max(0, pixels / scaling);
            if (Math.Abs(_keyboard - bottom) < 0.5) return;
            _keyboard = bottom;
            UpdateInsets();
        }

        private void OnBackRequested(object sender, RoutedEventArgs e)
        {
            e.Handled = true;
            GoBack();
        }

        /// <summary>Back: the open sheet, then the top page; the main page sends the app away.</summary>
        public void GoBack()
        {
            if (_toasts.Children.Count > 0) _toasts.Children.Clear();
            var window = TopWindow;
            if (window == null)
            {
                SendAppToBack();
                return;
            }
            window.RequestClose();
        }

        public void SendAppToBack() => SendToBackRequested?.Invoke();

        /// <summary>The activity went to the background or came back.</summary>
        public void SetAppInFront(bool inFront)
        {
            _appInFront = inFront;
            UpdateActive();
        }

        public bool AppInFront => _appInFront;

        // ------------------------------------------------------------------ pages

        internal void Push(Window window)
        {
            var host = new PageHost(window, this);
            _stack.Add(host);
            _pages.Children.Add(host);
            UpdateVisibility();
        }

        internal void BringToFront(Window window)
        {
            var host = _stack.FirstOrDefault(p => p.Window == window);
            if (host != null)
            {
                _stack.Remove(host);
                _stack.Add(host);
                _pages.Children.Remove(host);
                _pages.Children.Add(host);
                // A page brought forward takes the screen from any sheet left over another page.
                UpdateVisibility();
            }
        }

        internal void PushDialog(Window window)
        {
            var host = new DialogHost(window, this);
            host.SetFreeArea(_pages.Margin);
            _dialogStack.Add(host);
            _dialogs.Children.Add(host);
            UpdateVisibility();
        }

        internal void Remove(Window window)
        {
            var page = _stack.FirstOrDefault(p => p.Window == window);
            if (page != null)
            {
                _stack.Remove(page);
                _pages.Children.Remove(page);
                page.Detach();
            }
            var dialog = _dialogStack.FirstOrDefault(d => d.Window == window);
            if (dialog != null)
            {
                _dialogStack.Remove(dialog);
                _dialogs.Children.Remove(dialog);
                dialog.Detach();
            }
            UpdateVisibility();
        }

        private void UpdateVisibility()
        {
            for (var i = 0; i < _stack.Count; i++) _stack[i].IsVisible = i == _stack.Count - 1;
            _dialogs.IsVisible = _dialogStack.Count > 0;
            for (var i = 0; i < _dialogStack.Count; i++) _dialogStack[i].IsVisible = i == _dialogStack.Count - 1;
            UpdateActive();
            RefreshChrome();
            Changed?.Invoke();
        }

        private void UpdateActive()
        {
            var top = TopWindow;
            foreach (var page in _stack) if (page.Window != top) page.Window.SetActive(false);
            foreach (var dialog in _dialogStack) if (dialog.Window != top) dialog.Window.SetActive(false);
            top?.SetActive(_appInFront);
        }

        // ------------------------------------------------------------------ toast

        /// <summary>The client's toast plate, slid down from the top while the app is open.</summary>
        internal void ShowToast(Control plate, TimeSpan duration, Action onTap)
        {
            _toasts.Children.Clear();
            var width = Bounds.Width > 0 ? Bounds.Width : 360;
            var scale = Math.Min(1.6, Math.Max(1.0, (width - 32) / 219.0));
            var hidden = -(134 * scale + 16);
            var slide = new TranslateTransform(0, hidden)
            {
                Transitions = new Avalonia.Animation.Transitions
                {
                    new Avalonia.Animation.DoubleTransition
                    {
                        Property = TranslateTransform.YProperty,
                        Duration = TimeSpan.FromMilliseconds(240),
                        Easing = new Avalonia.Animation.Easings.CubicEaseOut(),
                    },
                },
            };
            var holder = new LayoutTransformControl
            {
                LayoutTransform = new ScaleTransform(scale, scale),
                Child = plate,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Top,
                Margin = new Thickness(0, 6, 0, 0),
                RenderTransform = slide,
            };
            holder.Tapped += (s, e) =>
            {
                _toasts.Children.Remove(holder);
                onTap?.Invoke();
            };
            _toasts.Children.Add(holder);
            Dispatcher.UIThread.Post(() => slide.Y = 0, DispatcherPriority.Render);
            DispatcherTimer.RunOnce(() =>
            {
                slide.Y = hidden;
                DispatcherTimer.RunOnce(() => _toasts.Children.Remove(holder), TimeSpan.FromMilliseconds(300));
            }, duration);
        }

        // ------------------------------------------------------------------ hosts

        /// <summary>A page: optional caption strip, then the window scaled to the screen's width.</summary>
        private sealed class PageHost : Grid
        {
            private readonly LayoutTransformControl _scaler;
            private readonly PhoneShell _shell;
            private const double LandscapeRows = 360;

            public PageHost(Window window, PhoneShell shell)
            {
                Window = window;
                _shell = shell;
                Background = window.Background ?? Brushes.White;
                RowDefinitions = new RowDefinitions("Auto,*");

                if (PhoneChrome.GetShowCaption(window))
                {
                    var caption = new Caption(window, shell);
                    SetRow(caption, 0);
                    Children.Add(caption);
                }

                _scaler = new LayoutTransformControl { Child = window, ClipToBounds = true };
                SetRow(_scaler, 1);
                Children.Add(_scaler);
                window.HorizontalAlignment = HorizontalAlignment.Stretch;
                window.VerticalAlignment = VerticalAlignment.Stretch;
            }

            public Window Window { get; }

            protected override Size MeasureOverride(Size availableSize)
            {
                ApplyScale(availableSize.Width, availableSize.Height);
                return base.MeasureOverride(availableSize);
            }

            protected override Size ArrangeOverride(Size finalSize)
            {
                ApplyScale(finalSize.Width, finalSize.Height);
                return base.ArrangeOverride(finalSize);
            }

            private void ApplyScale(double width, double height)
            {
                // Decide from the size this page is given, not from the shell's bounds: while the
                // phone turns, the shell can still report the old orientation when the page is
                // measured, and the scale then stuck at the portrait value (round 17: the
                // contact-list header back at 46% of the height in landscape).
                var design = Window.DesignWidth;
                var sized = width > 0 && !double.IsInfinity(width);
                var scale = design > 0 && sized ? width / design : 1.0;
                var sideways = sized && height > 0 && !double.IsInfinity(height) && width > height;
                // Sideways the screen is short: at the width-based size the header alone filled
                // it (round 14), and at the portrait size it still took half (round 15). Keep at
                // least LandscapeRows design units of height in view, but never go below one
                // design unit per dp.
                if (sideways) scale = Math.Max(1.0, Math.Min(scale, height / LandscapeRows));
                if (Platform.Has("noscale")) scale = 1.0;
                var current = _scaler.LayoutTransform as ScaleTransform;
                if (current == null || Math.Abs(current.ScaleX - scale) > 0.0001)
                {
                    _scaler.LayoutTransform = new ScaleTransform(scale, scale);
                    Diag.Write("page scale " + Window.GetType().Name + ": " + scale.ToString("0.###") + " for " + width.ToString("0.#") + "x" + height.ToString("0.#") + (sideways ? " sideways" : ""));
                }
            }

            public void Detach()
            {
                _scaler.Child = null;
            }
        }

        /// <summary>A sheet: the dialog in the client's sheet colours, centred over a dimmed page.</summary>
        private sealed class DialogHost : Grid
        {
            private readonly LayoutTransformControl _scaler;
            private readonly Border _sheet;

            public DialogHost(Window window, PhoneShell shell)
            {
                Window = window;
                Background = new SolidColorBrush(Color.FromArgb(0x66, 0x10, 0x20, 0x30));
                // Tapping outside a sheet does nothing, like clicking beside a modal dialog.
                PointerPressed += (s, e) => { if (e.Source == this) e.Handled = true; };

                var body = new DockPanel();
                var title = new Border
                {
                    Height = 26,
                    Background = new LinearGradientBrush
                    {
                        StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
                        EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                        GradientStops =
                        {
                            new GradientStop(Color.FromRgb(0xDB, 0xEA, 0xF7), 0),
                            new GradientStop(Color.FromRgb(0xC3, 0xD9, 0xEF), 1),
                        },
                    },
                    BorderBrush = new SolidColorBrush(Color.FromRgb(0x9A, 0xB5, 0xD1)),
                    BorderThickness = new Thickness(0, 0, 0, 1),
                    Child = new TextBlock
                    {
                        Text = string.IsNullOrEmpty(window.Title) ? "Hearth Live Messenger" : window.Title,
                        FontSize = 12,
                        Foreground = new SolidColorBrush(Color.FromRgb(0x1E, 0x39, 0x5B)),
                        VerticalAlignment = VerticalAlignment.Center,
                        Margin = new Thickness(9, 0, 9, 0),
                        TextTrimming = TextTrimming.CharacterEllipsis,
                    },
                };
                DockPanel.SetDock(title, Dock.Top);
                body.Children.Add(title);

                window.HorizontalAlignment = HorizontalAlignment.Stretch;
                window.VerticalAlignment = VerticalAlignment.Stretch;
                body.Children.Add(window);

                _sheet = new Border
                {
                    Background = window.Background ?? Brushes.White,
                    BorderBrush = new SolidColorBrush(Color.FromRgb(0x6F, 0x8F, 0xB3)),
                    BorderThickness = new Thickness(1),
                    Child = body,
                };
                // Phone sheets give a design width and size to their content; the shared
                // code's own sheets (Dialogs.cs) give a desktop width and height.
                if (window.DesignWidth > 0) _sheet.Width = window.DesignWidth;
                else if (!double.IsNaN(window.Width)) _sheet.Width = window.Width;
                if (window.DesignWidth <= 0 && !double.IsNaN(window.Height)) _sheet.Height = window.Height + 26;

                _scaler = new LayoutTransformControl
                {
                    Child = _sheet,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                Children.Add(_scaler);
            }

            public Window Window { get; }

            public void SetFreeArea(Thickness margin) => _scaler.Margin = margin;

            protected override Size MeasureOverride(Size availableSize)
            {
                var design = Window.DesignWidth > 0 ? Window.DesignWidth : (double.IsNaN(Window.Width) ? 300 : Window.Width);
                var width = availableSize.Width;
                if (!double.IsInfinity(availableSize.Height) && availableSize.Height > 0) width = Math.Min(width, availableSize.Height);
                if (!double.IsInfinity(width) && width > 0)
                {
                    // Fill most of a phone's width; on a tablet stop at a comfortable size.
                    var scale = Math.Max(0.6, Math.Min(1.6, (width - 24) / design));
                    var current = _scaler.LayoutTransform as ScaleTransform;
                    if (current == null || Math.Abs(current.ScaleX - scale) > 0.0001)
                        _scaler.LayoutTransform = new ScaleTransform(scale, scale);
                }
                return base.MeasureOverride(availableSize);
            }

            public void Detach()
            {
                _sheet.Child = null;
            }
        }

        /// <summary>
        /// The caption strip over a conversation or call: the Windows 7 caption's blue,
        /// a back chevron where the system menu icon sits, and the window title.
        /// </summary>
        private sealed class Caption : Grid
        {
            public Caption(Window window, PhoneShell shell)
            {
                Height = CaptionHeight;
                Background = new LinearGradientBrush
                {
                    StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
                    EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                    GradientStops =
                    {
                        new GradientStop(Color.FromRgb(0xC9, 0xDD, 0xF2), 0),
                        new GradientStop(Color.FromRgb(0xA9, 0xC8, 0xE8), 1),
                    },
                };
                ColumnDefinitions = new ColumnDefinitions("48,*,48");

                var back = new Grid { Background = Brushes.Transparent, Cursor = new Cursor(StandardCursorType.Hand) };
                back.Children.Add(new Path
                {
                    Data = Geometry.Parse("M 9,0 L 0,8 L 9,16"),
                    Stroke = new SolidColorBrush(Color.FromRgb(0x1E, 0x39, 0x5B)),
                    StrokeThickness = 2.2,
                    StrokeLineCap = PenLineCap.Round,
                    StrokeJoin = PenLineJoin.Round,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center,
                });
                back.Tapped += (s, e) => { e.Handled = true; window.RequestClose(); };
                Children.Add(back);

                var icon = new Image
                {
                    Source = AppImages.Load("Assets/tray.png"),
                    Width = 16,
                    Height = 16,
                    Margin = new Thickness(0, 0, 8, 0),
                };
                var title = new TextBlock
                {
                    FontSize = 15,
                    Foreground = new SolidColorBrush(Color.FromRgb(0x1E, 0x39, 0x5B)),
                    VerticalAlignment = VerticalAlignment.Center,
                    TextTrimming = TextTrimming.CharacterEllipsis,
                };
                title.Bind(TextBlock.TextProperty, window.GetObservable(Window.TitleProperty));
                var line = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
                line.Children.Add(icon);
                line.Children.Add(title);
                SetColumn(line, 1);
                Children.Add(line);

                var rule = new Rectangle
                {
                    Height = 1,
                    Fill = new SolidColorBrush(Color.FromRgb(0x7F, 0x9D, 0xB9)),
                    VerticalAlignment = VerticalAlignment.Bottom,
                };
                SetColumnSpan(rule, 3);
                Children.Add(rule);
            }
        }
    }

    /// <summary>Attached settings the phone layouts use to ask for shell chrome.</summary>
    public sealed class PhoneChrome : AvaloniaObject
    {
        public static readonly AttachedProperty<bool> ShowCaptionProperty =
            AvaloniaProperty.RegisterAttached<PhoneChrome, Window, bool>("ShowCaption");

        public static bool GetShowCaption(Window window) => window.GetValue(ShowCaptionProperty);

        /// <summary>What shows behind the status bar above this page (default: its background).</summary>
        public static readonly AttachedProperty<IBrush> TopFillProperty =
            AvaloniaProperty.RegisterAttached<PhoneChrome, Window, IBrush>("TopFill");

        /// <summary>What shows behind the navigation bar below this page (default: its background).</summary>
        public static readonly AttachedProperty<IBrush> BottomFillProperty =
            AvaloniaProperty.RegisterAttached<PhoneChrome, Window, IBrush>("BottomFill");

        public static IBrush GetTopFill(Window window) => window.GetValue(TopFillProperty);
        public static void SetTopFill(Window window, IBrush value) { window.SetValue(TopFillProperty, value); PhoneShell.Current?.RefreshChrome(); }
        public static IBrush GetBottomFill(Window window) => window.GetValue(BottomFillProperty);
        public static void SetBottomFill(Window window, IBrush value) { window.SetValue(BottomFillProperty, value); PhoneShell.Current?.RefreshChrome(); }
        public static void SetShowCaption(Window window, bool value) => window.SetValue(ShowCaptionProperty, value);
    }
}
