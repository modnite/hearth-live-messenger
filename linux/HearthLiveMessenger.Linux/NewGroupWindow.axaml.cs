using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Creates a Hearth group room and invites contacts.</summary>
    public partial class NewGroupWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly List<CheckBox> _checks = new List<CheckBox>();

        public NewGroupWindow() : this(null) { }

        public NewGroupWindow(HearthAccount account)
        {
            InitializeComponent();
            _account = account;
            CreateButton.Click += (s, e) => OnCreate();
            CancelButton.Click += (s, e) => Close();
            Opened += async (s, e) =>
            {
                GroupName.Focus();
                await LoadPeopleAsync();
            };
        }

        public event Action<Room> Created;

        private async System.Threading.Tasks.Task LoadPeopleAsync()
        {
            if (_account == null) return;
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
                        Content = MainWindow.Displayable(string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName),
                        Tag = user.Id,
                        Margin = new Thickness(2),
                    };
                    _checks.Add(check);
                    People.Children.Add(check);
                }

                if (_checks.Count == 0)
                {
                    People.Children.Add(new TextBlock { Text = "No contacts yet.", FontSize = 11, Foreground = Brushes.Gray, Margin = new Thickness(4) });
                }
            }
            catch (Exception ex)
            {
                StatusText.Text = "Could not load contacts: " + ex.Message;
            }
        }

        private async void OnCreate()
        {
            if (_account == null) return;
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
                var members = _checks.Where(c => c.IsChecked == true).Select(c => (string)c.Tag).ToList();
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
