using System;
using System.Windows;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Adds a contact by username or friend code. The server deliberately answers
    /// the same way for unknown people, so the dialog confirms rather than reveals.
    /// </summary>
    public partial class AddContactWindow : Window
    {
        private readonly HearthAccount _account;

        public AddContactWindow(HearthAccount account)
        {
            if (account == null) throw new ArgumentNullException("account");
            InitializeComponent();
            _account = account;
            Loaded += (s, e) => Address.Focus();
        }

        /// <summary>Raised after the server accepted the request.</summary>
        public event Action Added;

        private async void OnAdd(object sender, RoutedEventArgs e)
        {
            var text = (Address.Text ?? string.Empty).Trim();
            if (text.Length == 0)
            {
                StatusText.Text = "Type a username or friend code.";
                Address.Focus();
                return;
            }

            AddButton.IsEnabled = false;
            StatusText.Foreground = System.Windows.Media.Color.FromRgb(0x33, 0x33, 0x33);
            StatusText.Text = "Sending...";

            try
            {
                var looksLikeCode = text.IndexOf('-') > 0 && text.IndexOf('@') < 0;
                await _account.Session.Api.AddContactAsync(
                    username: looksLikeCode ? null : text,
                    code: looksLikeCode ? text : null);

                StatusText.Text = "Request sent.";
                Added?.Invoke();
                Address.Clear();
            }
            catch (HearthException ex)
            {
                StatusText.Foreground = System.Windows.Media.Color.FromRgb(0xC0, 0x35, 0x35);
                StatusText.Text = ex.Message;
            }
            catch (Exception ex)
            {
                StatusText.Foreground = System.Windows.Media.Color.FromRgb(0xC0, 0x35, 0x35);
                StatusText.Text = "Could not send the request: " + ex.Message;
            }
            finally
            {
                AddButton.IsEnabled = true;
            }
        }
    }
}
