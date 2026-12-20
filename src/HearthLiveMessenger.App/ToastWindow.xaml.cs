using System;
using System.Windows;
using System.Windows.Threading;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// The notification popup: a Hearth sky card with the sender and message,
    /// sliding in above the taskbar and fading out on its own.
    /// </summary>
    public partial class ToastWindow : Window
    {
        private readonly DispatcherTimer _timer;

        public ToastWindow()
        {
            InitializeComponent();
            AppIcon.Source = Rendering.AppImages.Load("Assets/hearth/app-icon-256.png");
            CloseHit.Child = Hearth.HearthParts.Glyph(Hearth.HearthParts.Glyphs.Close, 12, "TextSoft");

            _timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(6) };
            _timer.Tick += (s, e) => Close();
        }

        public event Action Opened;

        public void Show(string sender, string message)
        {
            SenderLine.Text = sender;
            MessageLine.Text = message;

            // Rise from just below the resting place into it; the card starts
            // 28 px low and eases up, as the client's popup does.
            var area = SystemParameters.WorkArea;
            var restTop = area.Bottom - Height - 8;
            Left = area.Right - Width - 12;
            Top = restTop + 28;

            Show();
            _timer.Start();

            var slide = new System.Windows.Media.Animation.DoubleAnimation(
                Top, restTop, TimeSpan.FromMilliseconds(220))
            {
                EasingFunction = new System.Windows.Media.Animation.QuadraticEase
                {
                    EasingMode = System.Windows.Media.Animation.EasingMode.EaseOut
                },
                FillBehavior = System.Windows.Media.Animation.FillBehavior.Stop
            };
            slide.Completed += (s, e) => Top = restTop;
            BeginAnimation(TopProperty, slide);

            var fade = new System.Windows.Media.Animation.DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180));
            BeginAnimation(OpacityProperty, fade);
        }

        private void OnOpen(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            _timer.Stop();
            Close();
            Opened?.Invoke();
        }

        private void OnClose(object sender, System.Windows.Input.MouseButtonEventArgs e)
        {
            e.Handled = true;
            _timer.Stop();
            Close();
        }

        protected override void OnClosed(EventArgs e)
        {
            _timer.Stop();
            base.OnClosed(e);
        }
    }
}
