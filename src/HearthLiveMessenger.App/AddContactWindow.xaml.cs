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

        private void Say(string text, bool error)
        {
            StatusText.Text = text;
            StatusText.SetResourceReference(System.Windows.Controls.TextBlock.ForegroundProperty, error ? "H.Danger" : "H.TextSoft");
            StatusText.Visibility = Visibility.Visible;
        }

        private async void OnAdd(object sender, RoutedEventArgs e)
        {
            var text = (Address.Text ?? string.Empty).Trim();
            if (text.Length == 0)
            {
                Address.Focus();
                return;
            }

            AddButton.IsEnabled = false;
            Say("Sending…", false);

            try
            {
                var looksLikeCode = text.IndexOf('-') > 0 && text.IndexOf('@') < 0;
                await _account.Session.Api.AddContactAsync(
                    username: looksLikeCode ? null : text,
                    code: looksLikeCode ? text : null);

                Say("Request sent.", false);
                Added?.Invoke();
                Address.Clear();
            }
            catch (HearthException ex)
            {
                Say(ex.Message, true);
            }
            catch (Exception ex)
            {
                Say("Could not send the request: " + ex.Message, true);
            }
            finally
            {
                AddButton.IsEnabled = true;
            }
        }
    }
}
