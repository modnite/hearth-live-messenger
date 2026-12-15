using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace HearthLiveMessenger.App.Rendering
{
    /// <summary>
    /// Linux counterpart of the Windows build's GdiText: a short static label whose
    /// layout box is exactly its ink box. The Windows XAML places every label by
    /// the reference client's ink coordinates, so keeping the same contract lets
    /// those coordinates be reused unchanged.
    /// </summary>
    public sealed class WlmText : Control
    {
        public static readonly StyledProperty<string> TextProperty =
            AvaloniaProperty.Register<WlmText, string>(nameof(Text), string.Empty);

        public static readonly StyledProperty<double> FontSizeProperty =
            AvaloniaProperty.Register<WlmText, double>(nameof(FontSize), 12.0);

        public static readonly StyledProperty<bool> IsBoldProperty =
            AvaloniaProperty.Register<WlmText, bool>(nameof(IsBold));

        public static readonly StyledProperty<bool> IsItalicProperty =
            AvaloniaProperty.Register<WlmText, bool>(nameof(IsItalic));

        public static readonly StyledProperty<IBrush> ForegroundProperty =
            AvaloniaProperty.Register<WlmText, IBrush>(nameof(Foreground), new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33)));

        /// <summary>Clips with an ellipsis past this width (0 = no limit).</summary>
        public static readonly StyledProperty<double> MaxInkWidthProperty =
            AvaloniaProperty.Register<WlmText, double>(nameof(MaxInkWidth));

        private FormattedText _formatted;
        private Rect _ink;

        static WlmText()
        {
            AffectsMeasure<WlmText>(TextProperty, FontSizeProperty, IsBoldProperty, IsItalicProperty, MaxInkWidthProperty);
            AffectsRender<WlmText>(ForegroundProperty);
        }

        public WlmText()
        {
            ClipToBounds = false;
        }

        public string Text { get => GetValue(TextProperty); set => SetValue(TextProperty, value); }
        public double FontSize { get => GetValue(FontSizeProperty); set => SetValue(FontSizeProperty, value); }
        public bool IsBold { get => GetValue(IsBoldProperty); set => SetValue(IsBoldProperty, value); }
        public bool IsItalic { get => GetValue(IsItalicProperty); set => SetValue(IsItalicProperty, value); }
        public IBrush Foreground { get => GetValue(ForegroundProperty); set => SetValue(ForegroundProperty, value); }
        public double MaxInkWidth { get => GetValue(MaxInkWidthProperty); set => SetValue(MaxInkWidthProperty, value); }

        /// <summary>Same as the layout width; kept for parity with GdiText call sites.</summary>
        public double InkWidth => _ink.Width;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TextProperty || change.Property == FontSizeProperty ||
                change.Property == IsBoldProperty || change.Property == IsItalicProperty ||
                change.Property == ForegroundProperty || change.Property == MaxInkWidthProperty)
            {
                _formatted = null;
            }
        }

        private void Build()
        {
            if (_formatted != null) return;
            var text = Text ?? string.Empty;
            var typeface = new Typeface(WlmFonts.Family,
                IsItalic ? FontStyle.Italic : FontStyle.Normal,
                IsBold ? FontWeight.Bold : FontWeight.Normal);

            _formatted = new FormattedText(text, CultureInfo.CurrentUICulture, FlowDirection.LeftToRight,
                typeface, FontSize, Foreground);
            if (MaxInkWidth > 0)
            {
                _formatted.MaxTextWidth = MaxInkWidth;
                _formatted.MaxLineCount = 1;
                _formatted.Trimming = TextTrimming.CharacterEllipsis;
            }

            if (text.Trim().Length == 0)
            {
                _ink = new Rect(0, 0, 0, 0);
                return;
            }

            var geometry = _formatted.BuildGeometry(new Point(0, 0));
            _ink = geometry == null ? new Rect(0, 0, _formatted.Width, _formatted.Height) : geometry.Bounds;
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            Build();
            return new Size(System.Math.Ceiling(_ink.Width), System.Math.Ceiling(_ink.Height));
        }

        public override void Render(DrawingContext context)
        {
            Build();
            if (_ink.Width <= 0) return;
            // Shift so the ink's top-left lands on this element's origin.
            context.DrawText(_formatted, new Point(-System.Math.Floor(_ink.X), -System.Math.Floor(_ink.Y)));
        }
    }
}
