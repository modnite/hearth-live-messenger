using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Creates a Hearth group room and invites contacts. Hearth has no contact
    /// groups, so this is the only way to start a group conversation.
    /// </summary>
    public partial class NewGroupWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly List<CheckBox> _checks = new List<CheckBox>();

        public NewGroupWindow(HearthAccount account)
        {
            if (account == null) throw new ArgumentNullException("account");
            InitializeComponent();
            _account = account;
            Loaded += async (s, e) =>
            {
                GroupName.Focus();
                await LoadPeopleAsync();
            };
        }

        public event Action<Room> Created;

        private async System.Threading.Tasks.Task LoadPeopleAsync()
        {
            try
            {
                var contacts = await _account.Session.Api.GetContactsAsync();
                var users = await _account.Session.Api.GetUsersAsync();
                var mine = new HashSet<string>(contacts.Contacts ?? new List<string>(), StringComparer.Ordinal);
                var selfId = _account.Me == null ? null : _account.Me.Id;

                foreach (var user in users.Where(u => mine.Contains(u.Id) && u.Id != selfId)
                                          .OrderBy(u => u.DisplayName ?? u.Username, StringComparer.CurrentCultureIgnoreCase))
                {
                    var check = new CheckBox
                    {
                        Content = string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName,
                        Tag = user.Id,
                        Margin = new Thickness(2, 2, 2, 2),
                        FontFamily = new System.Windows.Media.FontFamily("Segoe UI"),
                        FontSize = 12,
                    };
                    _checks.Add(check);
                    People.Children.Add(check);
                }

                if (_checks.Count == 0)
                {
                    People.Children.Add(new TextBlock
                    {
                        Text = "No contacts yet.",
                        FontSize = 11,
                        Foreground = System.Windows.Media.Brushes.Gray,
                        Margin = new Thickness(4),
                    });
                }
            }
            catch (Exception ex)
            {
                StatusText.Text = "Could not load contacts: " + ex.Message;
            }
        }

        private async void OnCreate(object sender, RoutedEventArgs e)
        {
            var name = (GroupName.Text ?? string.Empty).Trim();
            if (name.Length == 0)
            {
                StatusText.Text = "Type a group name.";
                GroupName.Focus();
                return;
            }

            CreateButton.IsEnabled = false;
            StatusText.Text = "Creating...";
            try
            {
                var members = _checks.Where(c => c.IsChecked == true)
                                     .Select(c => (string)c.Tag)
                                     .ToList();
                var room = await _account.Session.Api.CreateRoomAsync(name, null, members);
                Created?.Invoke(room);
                Close();
            }
            catch (HearthException ex)
            {
                StatusText.Text = ex.Message;
            }
            catch (Exception ex)
            {
                StatusText.Text = "Could not create the group: " + ex.Message;
            }
            finally
            {
                CreateButton.IsEnabled = true;
            }
        }
    }
}
