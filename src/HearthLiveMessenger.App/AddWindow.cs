using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Board I: "Find someone" and "Create a group" in one window.</summary>
    public sealed class AddWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly RadioButton _byName = new RadioButton { Content = "Username", IsChecked = true, Margin = new Thickness(0, 0, 14, 0), GroupName = "how" };
        private readonly RadioButton _byCode = new RadioButton { Content = "Friend code", GroupName = "how" };
        private readonly TextBox _address = new TextBox { Height = 24, Padding = new Thickness(3, 3, 3, 0) };
        private readonly Border _result = new Border { Visibility = Visibility.Collapsed, Margin = new Thickness(0, 8, 0, 0), Padding = new Thickness(10), CornerRadius = new CornerRadius(4) };
        private readonly TextBlock _resultName = new TextBlock { FontWeight = FontWeights.SemiBold };
        private readonly TextBlock _resultNote = new TextBlock { Foreground = Brush("#555555") };
        private readonly Button _send = new Button { Content = "Send request", Height = 23, Padding = new Thickness(14, 0, 14, 0), HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 8, 0, 0), Visibility = Visibility.Collapsed };
        private readonly TextBlock _status = new TextBlock { Foreground = Brush("#C03535"), TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 4, 0, 0) };
        private readonly TextBox _name = new TextBox { Height = 24, Padding = new Thickness(3, 3, 3, 0) };
        private readonly TextBox _topic = new TextBox { Height = 24, Padding = new Thickness(3, 3, 3, 0) };
        private readonly WrapPanel _people = new WrapPanel();
        private readonly CheckBox _secure = new CheckBox { Content = "End-to-end encrypted (cannot be changed later)", Margin = new Thickness(0, 8, 0, 0) };
        private readonly List<CheckBox> _checks = new List<CheckBox>();
        private readonly Button _create = new Button { Content = "Create", Width = 72, Height = 23, IsDefault = false, Margin = new Thickness(0, 0, 8, 0) };
        private UserCard _found;

        public AddWindow(HearthAccount account)
        {
            if (account == null) throw new ArgumentNullException("account");
            _account = account;
            Title = "Add";
            Width = 500; SizeToContent = SizeToContent.Height; ResizeMode = ResizeMode.NoResize;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Background = Brushes.White; FontFamily = new FontFamily("Segoe UI"); FontSize = 12;
            ShowInTaskbar = false;

            var panel = new StackPanel { Margin = new Thickness(16, 12, 16, 14) };
            panel.Children.Add(Heading("Find someone"));
            var how = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 6, 0, 6) };
            how.Children.Add(_byName); how.Children.Add(_byCode);
            panel.Children.Add(how);
            panel.Children.Add(_address);
            _result.Background = Brush("#F4F9FC"); _result.BorderBrush = Brush("#D8E8F0"); _result.BorderThickness = new Thickness(1);
            var card = new StackPanel { Orientation = Orientation.Horizontal };
            card.Children.Add(new Border { Width = 36, Height = 36, CornerRadius = new CornerRadius(6), BorderThickness = new Thickness(3), BorderBrush = Brush("#4CC04C"), Background = Brush("#6C8EBF"), Margin = new Thickness(0, 0, 10, 0) });
            var text = new StackPanel(); text.Children.Add(_resultName); text.Children.Add(_resultNote);
            card.Children.Add(text);
            _result.Child = card;
            panel.Children.Add(_result);
            panel.Children.Add(_send);
            panel.Children.Add(_status);

            panel.Children.Add(new Separator { Margin = new Thickness(0, 12, 0, 8), Background = Brush("#D8E8F0") });
            panel.Children.Add(Heading("Create a group"));
            _name.Margin = new Thickness(0, 6, 0, 6);
            panel.Children.Add(Labelled("Group name", _name));
            panel.Children.Add(Labelled("Topic (optional)", _topic));
            var members = new Border { BorderBrush = Brush("#D8E8F0"), BorderThickness = new Thickness(1), Padding = new Thickness(10, 6, 10, 8), Margin = new Thickness(0, 8, 0, 0), CornerRadius = new CornerRadius(4) };
            var inner = new StackPanel();
            inner.Children.Add(new TextBlock { Text = "Members", FontWeight = FontWeights.SemiBold, Foreground = Brush("#355A88"), Margin = new Thickness(0, 0, 0, 4) });
            inner.Children.Add(_people);
            members.Child = inner;
            panel.Children.Add(members);
            panel.Children.Add(_secure);
            var cancel = new Button { Content = "Cancel", Width = 72, Height = 23, IsCancel = true };
            var buttons = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right, Margin = new Thickness(0, 10, 0, 0) };
            buttons.Children.Add(_create); buttons.Children.Add(cancel);
            panel.Children.Add(buttons);
            Content = panel;

            _address.TextChanged += async (s, e) => await LookUpAsync();
            _byName.Checked += async (s, e) => await LookUpAsync();
            _byCode.Checked += async (s, e) => await LookUpAsync();
            _send.Click += OnSend;
            _create.Click += OnCreate;
            Loaded += async (s, e) => { _address.Focus(); await LoadPeopleAsync(); };
        }

        /// <summary>Raised after the server accepted a request.</summary>
        public event Action Added;

        public event Action<Room> Created;

        private static Brush Brush(string hex) { return new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex)); }

        private static TextBlock Heading(string text) { return new TextBlock { Text = text, FontSize = 18, Foreground = Brush("#355A88") }; }

        private static FrameworkElement Labelled(string cue, TextBox box)
        {
            var grid = new Grid { Margin = new Thickness(0, 0, 0, 6) };
            grid.Children.Add(box);
            var hint = new TextBlock { Text = cue, Foreground = Brush("#7D8D99"), Margin = new Thickness(6, 0, 0, 0), VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false };
            box.TextChanged += (s, e) => hint.Visibility = string.IsNullOrEmpty(box.Text) ? Visibility.Visible : Visibility.Collapsed;
            grid.Children.Add(hint);
            return grid;
        }

        private int _lookups;

        private async System.Threading.Tasks.Task LookUpAsync()
        {
            var text = (_address.Text ?? string.Empty).Trim();
            _status.Text = string.Empty;
            _found = null;
            _result.Visibility = Visibility.Collapsed; _send.Visibility = Visibility.Collapsed;
            if (text.Length < 2) return;
            var ticket = ++_lookups;
            await System.Threading.Tasks.Task.Delay(350);
            if (ticket != _lookups) return;
            try
            {
                var byCode = _byCode.IsChecked == true;
                if (byCode) { _send.Visibility = Visibility.Visible; _resultName.Text = text; _resultNote.Text = "Friend code"; _result.Visibility = Visibility.Visible; return; }
                var found = await _account.Session.Api.LookupAsync(text);
                if (ticket != _lookups) return;
                if (found == null || !found.Found) { _status.Text = "No one with that username."; return; }
                _found = found.User;
                _resultName.Text = string.IsNullOrWhiteSpace(found.User.DisplayName) ? found.User.Username : found.User.DisplayName;
                _resultNote.Text = found.Relation == "contact" ? "Already a contact" : found.Relation == "outgoing" ? "Request sent" : found.Relation == "self" ? "This is you" : "Exact match";
                _result.Visibility = Visibility.Visible;
                _send.Visibility = found.Relation == "none" || found.Relation == "incoming" ? Visibility.Visible : Visibility.Collapsed;
            }
            catch (Exception ex) { _status.Text = ex.Message; }
        }

        private async void OnSend(object sender, RoutedEventArgs e)
        {
            var text = (_address.Text ?? string.Empty).Trim();
            if (text.Length == 0) return;
            _send.IsEnabled = false;
            try
            {
                var code = _byCode.IsChecked == true;
                await _account.Session.Api.AddContactAsync(username: code ? null : text, code: code ? text : null);
                _status.Foreground = Brush("#1F7A3A"); _status.Text = "Request sent.";
                var added = Added; if (added != null) added();
                _address.Clear();
            }
            catch (Exception ex) { _status.Foreground = Brush("#C03535"); _status.Text = ex.Message; }
            finally { _send.IsEnabled = true; }
        }

        private async System.Threading.Tasks.Task LoadPeopleAsync()
        {
            try
            {
                var api = _account.Session.Api;
                var contacts = await api.GetContactsAsync();
                var users = await api.GetUsersAsync();
                var mine = new HashSet<string>(contacts.Contacts ?? new List<string>(), StringComparer.Ordinal);
                var self = _account.Me == null ? null : _account.Me.Id;
                foreach (var user in users.Where(u => mine.Contains(u.Id) && u.Id != self).OrderBy(u => u.DisplayName ?? u.Username, StringComparer.CurrentCultureIgnoreCase))
                {
                    var check = new CheckBox { Content = string.IsNullOrWhiteSpace(user.DisplayName) ? user.Username : user.DisplayName, Tag = user.Id, Margin = new Thickness(0, 2, 18, 2) };
                    _checks.Add(check); _people.Children.Add(check);
                }
            }
            catch (Exception ex) { _status.Text = "Could not load contacts: " + ex.Message; }
        }

        private async void OnCreate(object sender, RoutedEventArgs e)
        {
            var name = (_name.Text ?? string.Empty).Trim();
            if (name.Length == 0) { _status.Foreground = Brush("#C03535"); _status.Text = "Type a group name."; _name.Focus(); return; }
            _create.IsEnabled = false;
            try
            {
                var secure = _secure.IsChecked == true;
                if (secure && _account.Session.E2ee != null && _account.Session.E2ee.Status != E2eeStatus.Ready)
                    await _account.Session.E2ee.InitAsync(true);
                var ids = _checks.Where(c => c.IsChecked == true).Select(c => (string)c.Tag).ToList();
                var room = await _account.Session.Api.CreateRoomAsync(name, string.IsNullOrWhiteSpace(_topic.Text) ? null : _topic.Text.Trim(), ids, secure ? (bool?)true : null);
                var created = Created; if (created != null) created(room);
                Close();
            }
            catch (Exception ex) { _status.Foreground = Brush("#C03535"); _status.Text = ex.Message; }
            finally { _create.IsEnabled = true; }
        }
    }
}
