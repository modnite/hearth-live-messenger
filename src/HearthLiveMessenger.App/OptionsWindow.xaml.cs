using System;
using System.Windows;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Options: the profile fields Hearth has, plus local sound and tray behaviour.
    /// </summary>
    public partial class OptionsWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly LocalSettings _settings;

        public OptionsWindow(HearthAccount account, LocalSettings settings)
        {
            if (account == null) throw new ArgumentNullException("account");
            if (settings == null) throw new ArgumentNullException("settings");

            InitializeComponent();
            _account = account;
            _settings = settings;

            var me = account.Me;
            if (me != null)
            {
                DisplayName.Text = me.DisplayName ?? string.Empty;
                PersonalMessage.Text = me.StatusMessage ?? string.Empty;
            }

            Sounds.IsChecked = settings.SoundsEnabled;
            CloseToTray.IsChecked = settings.CloseToTray;
            AwayWhenIdle.IsChecked = settings.AwayWhenIdle;
            AwayWhenIdle.Content = "Show me as Away when I'm inactive for "
                + settings.AwayAfterMinutes + " minutes";
        }

        /// <summary>Raised after the profile was saved, so the header can refresh.</summary>
        public event Action<HearthUser> Saved;

        /// <summary>Raised when the local preferences were applied, before the profile saves.</summary>
        public event Action SettingsChanged;

        private async void OnOk(object sender, RoutedEventArgs e)
        {
            _settings.SoundsEnabled = Sounds.IsChecked == true;
            _settings.CloseToTray = CloseToTray.IsChecked == true;
            _settings.AwayWhenIdle = AwayWhenIdle.IsChecked == true;
            SettingsChanged?.Invoke();
            Infrastructure.Sounds.Enabled = _settings.SoundsEnabled;

            try
            {
                var user = await _account.Session.Api.UpdateProfileAsync(
                    displayName: (DisplayName.Text ?? string.Empty).Trim(),
                    statusMessage: (PersonalMessage.Text ?? string.Empty).Trim()).ConfigureAwait(true);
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
        }
    }
}
