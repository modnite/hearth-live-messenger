using System;
using System.Windows;
using System.Windows.Controls;

namespace HearthLiveMessenger.App.Hearth
{
    /// <summary>A StackPanel with a gap between children, like Avalonia's StackPanel.Spacing.</summary>
    public class HStack : Panel
    {
        public static readonly DependencyProperty SpacingProperty = DependencyProperty.Register(
            "Spacing", typeof(double), typeof(HStack), new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsMeasure));
        public static readonly DependencyProperty OrientationProperty = DependencyProperty.Register(
            "Orientation", typeof(Orientation), typeof(HStack), new FrameworkPropertyMetadata(Orientation.Vertical, FrameworkPropertyMetadataOptions.AffectsMeasure));

        public double Spacing { get { return (double)GetValue(SpacingProperty); } set { SetValue(SpacingProperty, value); } }
        public Orientation Orientation { get { return (Orientation)GetValue(OrientationProperty); } set { SetValue(OrientationProperty, value); } }

        protected override Size MeasureOverride(Size available)
        {
            var horizontal = Orientation == Orientation.Horizontal;
            var child = horizontal ? new Size(double.PositiveInfinity, available.Height) : new Size(available.Width, double.PositiveInfinity);
            double main = 0, cross = 0;
            var count = 0;
            foreach (UIElement c in InternalChildren)
            {
                if (c == null) continue;
                c.Measure(child);
                if (c.Visibility == Visibility.Collapsed) continue;
                var d = c.DesiredSize;
                main += horizontal ? d.Width : d.Height;
                cross = Math.Max(cross, horizontal ? d.Height : d.Width);
                count++;
            }
            if (count > 1) main += Spacing * (count - 1);
            return horizontal ? new Size(main, cross) : new Size(cross, main);
        }

        protected override Size ArrangeOverride(Size final)
        {
            var horizontal = Orientation == Orientation.Horizontal;
            double at = 0;
            foreach (UIElement c in InternalChildren)
            {
                if (c == null || c.Visibility == Visibility.Collapsed) continue;
                var d = c.DesiredSize;
                if (horizontal)
                {
                    c.Arrange(new Rect(at, 0, d.Width, final.Height));
                    at += d.Width + Spacing;
                }
                else
                {
                    c.Arrange(new Rect(0, at, final.Width, d.Height));
                    at += d.Height + Spacing;
                }
            }
            return final;
        }
    }
}
