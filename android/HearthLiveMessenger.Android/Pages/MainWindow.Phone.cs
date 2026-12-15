using System;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Mobile;

namespace HearthLiveMessenger.App
{
    // Phone-only additions to the shared main window (Linux MainWindow.axaml.cs).
    public partial class MainWindow : IPhonePage
    {
        private bool _phoneWired;

        void IPhonePage.OnPhoneOpening()
        {
            if (_phoneWired) return;
            _phoneWired = true;
            ContactList.ContactListPresenter.Touch = true;

            ShowServer();
            Click(ServerChangeLink, () => _ = ChangeServerAsync());
            Click(MainMenuHit, OpenMainMenu);

            // Whole rows toggle their checkbox; the area round the Sign in art presses it.
            TapToggle(RememberMeRow, RememberMe);
            TapToggle(RememberPasswordRow, RememberPassword);
            TapToggle(SignInAutomaticallyRow, SignInAutomatically);
            SignInHit.Tapped += (s, e) =>
            {
                e.Handled = true;
                if (SignInButton.IsEffectivelyEnabled)
                    SignInButton.RaiseEvent(new Avalonia.Interactivity.RoutedEventArgs(Button.ClickEvent));
            };

            // The status bar continues the header art's top edge; the navigation bar strip
            // takes the sign-in page's pale wash or the list's white.
            PhoneChrome.SetTopFill(this, HeaderTopEdge());

            // Wider than the art (sideways, or a wide phone), the header goes on with the art's own
            // last column stretched out. The gradient that stood there did not match the art and
            // left a seam where the art ended (round 15, landscape).
            HeaderStretch.Fill = new VisualBrush
            {
                Visual = HeaderArt,
                SourceRect = new RelativeRect(293, 0, 1, 127, RelativeUnit.Absolute),
                DestinationRect = new RelativeRect(0, 0, 1, 1, RelativeUnit.Relative),
                Stretch = Stretch.Fill,
                TileMode = TileMode.None,
            };

            // The footer only speaks up when something is wrong: "Connected." is the normal state.
            SignedInState.GetObservable(TextBlock.TextProperty).Subscribe(new Watcher<string>(text =>
                SignedInState.IsVisible = !string.IsNullOrEmpty(text) && text != "Connected." && text != "Signed in."));

            // The picture frame takes my status colour: green, red, orange, or grey when offline.
            MyStatus.GetObservable(Rendering.WlmText.TextProperty).Subscribe(new Watcher<string>(text =>
            {
                var art = text == "(Busy)" ? "contact-header-busy.png"
                    : text == "(Away)" ? "contact-header-away.png"
                    : text == "(Appear offline)" || text == "(Offline)" ? "contact-header-offline.png"
                    : "contact-header.png";
                var bitmap = Rendering.AppImages.Load("Assets/" + art);
                if (bitmap != null) HeaderArt.Source = bitmap;
            }));

            // Signed in: keep the connection alive in the background, and say so.
            SignedInView.GetObservable(IsVisibleProperty).Subscribe(new Watcher<bool>(visible =>
            {
                PhoneChrome.SetBottomFill(this, visible ? Brushes.White : new SolidColorBrush(Color.FromRgb(0xDB, 0xEF, 0xF7)));
                Platform.SignedInChanged(visible);
                if (visible) Platform.ClearMessageNotifications();
            }));
        }

        /// <summary>The top row of the header art (contact-header.png and the sign-in plate share it).</summary>
        private static IBrush HeaderTopEdge()
        {
            var brush = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
                EndPoint = new RelativePoint(1, 0, RelativeUnit.Relative),
            };
            // (x in the 294 px art, colour) measured from the art's first row.
            var stops = new (double X, uint Rgb)[]
            {
                (0, 0x3193C1), (70, 0x3293C1), (98, 0x3D98C2), (126, 0x52A0C4), (154, 0x64A6C6),
                (182, 0x81B2C9), (196, 0x7CB0C9), (210, 0x4F9EC4), (238, 0x3795C2), (266, 0x3293C1), (294, 0x3193C1),
            };
            foreach (var stop in stops)
                brush.GradientStops.Add(new GradientStop(Color.FromUInt32(0xFF000000 | stop.Rgb), stop.X / 294));
            return brush;
        }

        /// <summary>The header's third icon: what the desktop keeps in its menu bar.</summary>
        private void OpenMainMenu()
        {
            if (!_signedIn || Account == null) return;
            var menu = new ContextMenu();
            var options = new MenuItem { Header = "Options" };
            options.Click += (s, e) => ShowOptions();
            menu.Items.Add(options);
            var addContact = new MenuItem { Header = "Add a contact" };
            addContact.Click += (s, e) => OnAddContactClick();
            menu.Items.Add(addContact);
            var newGroup = new MenuItem { Header = "Start a group conversation" };
            newGroup.Click += (s, e) => OnNewGroupClick();
            menu.Items.Add(newGroup);
            menu.Items.Add(new Separator());
            var signOut = new MenuItem { Header = "Sign out" };
            signOut.Click += async (s, e) => await SignOutAndShowPanelAsync();
            menu.Items.Add(signOut);
            menu.Open(MainMenuHit);
        }

        private static void TapToggle(Control row, CheckBox box)
        {
            row.Tapped += (s, e) =>
            {
                e.Handled = true;
                if (box.IsEffectivelyEnabled) box.IsChecked = box.IsChecked != true;
            };
        }

        private void ShowServer()
        {
            var url = Account == null ? Phone.DefaultServerUrl : Account.ServerUrl;
            Uri uri;
            var host = Uri.TryCreate(url, UriKind.Absolute, out uri) ? uri.Authority : url;
            ServerLine.Text = "Server: " + host;
        }

        /// <summary>A notification was tapped: open that conversation over the list.</summary>
        internal void OpenRoomFromPhone(string roomId)
        {
            if (string.IsNullOrEmpty(roomId) || Account == null || !_signedIn) return;
            var room = FindRoom(roomId);
            if (room == null) return;
            _contacts?.MarkRead(room.Id);
            OpenConversation(room, room.Title(Account.Me == null ? null : Account.Me.Id));
        }

        private async Task ChangeServerAsync()
        {
            if (_busy || _signedIn) return;
            var sheet = new Window { Title = "Hearth server", DesignWidth = 300, Background = Dialogs.SheetBrush };
            var panel = new StackPanel { Margin = new Thickness(16, 14, 16, 14) };
            panel.Children.Add(new TextBlock
            {
                Text = "The address of the Hearth server to sign in to.",
                TextWrapping = TextWrapping.Wrap,
                Margin = new Thickness(0, 0, 0, 8),
            });
            var box = new NativeTextBox { Kind = NativeFieldKind.Username, Classes = { "wlm" }, Height = 28, Text = Account == null ? Phone.DefaultServerUrl : Account.ServerUrl };
            panel.Children.Add(box);
            var buttons = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                HorizontalAlignment = HorizontalAlignment.Right,
                Spacing = 6,
                Margin = new Thickness(0, 14, 0, 0),
            };
            var ok = Dialogs.NewButton("OK", 64, isDefault: true);
            var cancel = Dialogs.NewButton("Cancel", 64, isCancel: true);
            string result = null;
            ok.Click += (s, e) => { result = box.Text; sheet.Close(); };
            cancel.Click += (s, e) => sheet.Close();
            buttons.Children.Add(ok);
            buttons.Children.Add(cancel);
            panel.Children.Add(buttons);
            sheet.Content = panel;
            await sheet.ShowDialog(this);

            var url = (result ?? string.Empty).Trim();
            if (url.Length == 0) return;
            if (!url.Contains("://")) url = "https://" + url;
            Uri parsed;
            if (!Uri.TryCreate(url, UriKind.Absolute, out parsed))
            {
                SetStatus("That doesn't look like a server address.", true);
                return;
            }
            Account = Phone.SwitchServer(parsed.GetLeftPart(UriPartial.Path).TrimEnd('/'));
            RestoreSavedSignIn();
            ShowServer();
            ClearStatus();
        }

        private sealed class Watcher<T> : IObserver<T>
        {
            private readonly Action<T> _next;
            public Watcher(Action<T> next) { _next = next; }
            public void OnNext(T value) => _next(value);
            public void OnError(Exception error) { }
            public void OnCompleted() { }
        }
    }
}
