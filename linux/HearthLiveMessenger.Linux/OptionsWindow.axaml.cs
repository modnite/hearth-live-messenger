using System;
using Avalonia.Controls;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Options: the profile fields Hearth has, plus local sound and tray behaviour.</summary>
    public partial class OptionsWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;

        public OptionsWindow() : this(null, null) { }

        public OptionsWindow(HearthAccount account, LocalSettings settings)
        {
            InitializeComponent();
            _account = account;
            _settings = settings;

            var me = account == null ? null : account.Me;
            if (me != null)
            {
                DisplayName.Text = me.DisplayName ?? string.Empty;
                PersonalMessage.Text = me.StatusMessage ?? string.Empty;
            }
            if (settings != null)
            {
                SoundsBox.IsChecked = settings.SoundsEnabled;
                CloseToTray.IsChecked = settings.CloseToTray;
            }

            OkButton.Click += (s, e) => OnOk();
            CancelButton.Click += (s, e) => Close();
            Opened += (s, e) => DisplayName.Focus();
        }

        public event Action<HearthUser> Saved;

        private async void OnOk()
        {
            if (_account == null || _settings == null) return;
            _settings.SoundsEnabled = SoundsBox.IsChecked == true;
            _settings.CloseToTray = CloseToTray.IsChecked == true;
            Sounds.Enabled = _settings.SoundsEnabled;

            OkButton.IsEnabled = false;
            try
            {
                var user = await _account.Session.Api.UpdateProfileAsync(
                    displayName: (DisplayName.Text ?? string.Empty).Trim(),
                    statusMessage: (PersonalMessage.Text ?? string.Empty).Trim());
                Saved?.Invoke(user);
                Close();
            }
            catch (HearthException ex)
            {
                StatusText.Text = ex.Message;
            }
            catch (Exception ex)
            {
                StatusText.Text = "Could not save: " + ex.Message;
            }
            finally
            {
                OkButton.IsEnabled = true;
            }
        }
    }
}
