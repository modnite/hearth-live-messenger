using System;
using Avalonia.Controls;
using Avalonia.Media;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Adds a contact by username or friend code.</summary>
    public partial class AddContactWindow : Window
    {
        private readonly HearthAccount _account;

        public AddContactWindow() : this(null) { }

        public AddContactWindow(HearthAccount account)
        {
            InitializeComponent();
            _account = account;
            Opened += (s, e) => Address.Focus();
            AddButton.Click += (s, e) => OnAdd();
            CancelButton.Click += (s, e) => Close();
        }

        public event Action Added;

        private async void OnAdd()
        {
            if (_account == null) return;
            var text = (Address.Text ?? string.Empty).Trim();
            if (text.Length == 0)
            {
                SetStatus("Type a username or friend code.", true);
                Address.Focus();
                return;
            }

            AddButton.IsEnabled = false;
            SetStatus("Sending…", false);
            try
            {
                var looksLikeCode = text.IndexOf('-') > 0 && text.IndexOf('@') < 0;
                await _account.Session.Api.AddContactAsync(
                    username: looksLikeCode ? null : text,
                    code: looksLikeCode ? text : null);
                SetStatus("Request sent", false);
                Added?.Invoke();
                Address.Text = string.Empty;
            }
            catch (HearthException ex)
            {
                SetStatus(ex.Message, true);
            }
            catch (Exception ex)
            {
                SetStatus("Could not send the request: " + ex.Message, true);
            }
            finally
            {
                AddButton.IsEnabled = true;
            }
        }

        private void SetStatus(string text, bool error)
        {
            StatusText.Foreground = Hearth.HearthResources.Brush(error ? "Danger" : "TextSoft");
            StatusText.Text = text;
            StatusText.IsVisible = !string.IsNullOrEmpty(text);
        }
    }
}
