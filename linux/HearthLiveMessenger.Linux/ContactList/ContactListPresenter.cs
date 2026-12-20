using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Shapes;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.ContactList
{
    /// <summary>
    /// The contact list (DesktopA board, window A): Favorites, Groups, the presence sections and
    /// Requests, in Hearth rows: presence square, name, personal message, a soft note on the right.
    /// </summary>
    internal sealed class ContactListPresenter
    {
        /// <summary>Finger-sized rows (the old Avalonia phone build).</summary>
        public static bool Touch { get; set; }

        private static double RowHeight => Touch ? 36 : HearthResources.Compact ? 21 : 25;

        private readonly Panel _host;
        private readonly HearthAccount _account;
        private readonly List<Contact> _contacts = new List<Contact>();
        private readonly List<Contact> _outgoing = new List<Contact>();
        private readonly List<Room> _rooms = new List<Room>();
        private string _filterText = string.Empty;
        private string _selectedId;
        private bool _loaded;
        private readonly HashSet<string> _expanded = new HashSet<string>(StringComparer.Ordinal);
        private readonly HashSet<string> _collapsedSections = new HashSet<string>(StringComparer.Ordinal);
        private readonly Dictionary<string, int> _unread = new Dictionary<string, int>(StringComparer.Ordinal);
        private readonly HashSet<string> _typing = new HashSet<string>(StringComparer.Ordinal);

        public ContactListPresenter(Panel host, HearthAccount account)
        {
            _host = host;
            _account = account;
        }

        public event Action<Contact> ContactActivated;
        public event Action<Room> RoomActivated;
        public event Action<Contact, Control> ContactMenuRequested;
        public event Action<Room, Control> RoomMenuRequested;
        /// <summary>Accept (true) or Ignore (false) on a request row.</summary>
        public event Action<Contact, bool> RequestAnswered;

        public LocalSettings Settings { get; set; }

        public void SetFilter(string text)
        {
            _filterText = (text ?? string.Empty).Trim();
            if (_loaded) Render();
        }

        public async Task LoadAsync()
        {
            var api = _account.Session.Api;
            var list = await api.GetContactsAsync();
            var users = await api.GetUsersAsync();
            var rooms = await api.GetRoomsAsync();

            var ids = new HashSet<string>(list.Contacts ?? new List<string>(), StringComparer.Ordinal);
            var map = new Dictionary<string, HearthUser>(StringComparer.Ordinal);
            foreach (var u in users) if (u != null && u.Id != null) map[u.Id] = u;

            _contacts.Clear();
            foreach (var id in ids)
            {
                HearthUser user;
                if (map.TryGetValue(id, out user)) _contacts.Add(new Contact(user));
            }

            if (list.Incoming != null)
            {
                foreach (var user in list.Incoming)
                {
                    if (!_contacts.Any(c => c.User.Id == user.Id)) _contacts.Add(new Contact(user) { IsIncomingRequest = true });
                }
            }
            _outgoing.Clear();
            if (list.Outgoing != null) foreach (var user in list.Outgoing) _outgoing.Add(new Contact(user) { IsOutgoingRequest = true });

            _rooms.Clear();
            _rooms.AddRange(rooms.Where(r => !r.Archived && !r.IsDirect));
            foreach (var room in rooms)
            {
                if (room.Unread <= 0) continue;
                var key = room.IsDirect ? OtherId(room) : room.Id;
                if (key != null) _unread[key] = room.Unread;
            }

            _loaded = true;
            Render();
        }

        private string OtherId(Room room)
        {
            var other = room.OtherMember(_account.Me == null ? null : _account.Me.Id);
            return other == null ? null : other.Id;
        }

        /// <summary>Groups made, renamed or left while signed in.</summary>
        public void SetRooms(IEnumerable<Room> rooms)
        {
            if (rooms == null) return;
            _rooms.Clear();
            _rooms.AddRange(rooms.Where(r => !r.Archived && !r.IsDirect));
            if (_loaded) Render();
        }

        public void NoteIncoming(Message message)
        {
            if (message == null || string.IsNullOrEmpty(message.RoomId)) return;
            if (message.UserId == (_account.Me == null ? null : _account.Me.Id)) return;
            var key = _rooms.Any(r => r.Id == message.RoomId) ? message.RoomId : message.UserId;
            if (string.IsNullOrEmpty(key)) return;

            int count;
            _unread.TryGetValue(key, out count);
            _unread[key] = count + 1;
            Render();
        }

        public void NoteTyping(string userId, bool typing)
        {
            if (string.IsNullOrEmpty(userId)) return;
            var changed = typing ? _typing.Add(userId) : _typing.Remove(userId);
            if (changed && _loaded) Render();
        }

        public void MarkRead(string id)
        {
            if (id != null && _unread.Remove(id)) Render();
        }

        public void ApplyPresence(HearthUser user)
        {
            var contact = _contacts.FirstOrDefault(c => c.User.Id == user.Id);
            if (contact == null) return;
            contact.User.Status = user.Status;
            if (user.StatusMessage != null) contact.User.StatusMessage = user.StatusMessage;
            if (user.DisplayName != null) contact.User.DisplayName = user.DisplayName;
            Render();
        }

        public void Render()
        {
            _host.Children.Clear();

            var rooms = _rooms
                .Where(r => Matches(_filterText, r.Name))
                .OrderBy(r => r.Name, StringComparer.CurrentCultureIgnoreCase)
                .ToList();

            var visible = _contacts
                .Where(c => Matches(_filterText, c.User.Username) || Matches(_filterText, c.User.DisplayName))
                .OrderBy(c => c.User.DisplayName ?? c.User.Username, StringComparer.CurrentCultureIgnoreCase)
                .ToList();
            var friends = visible.Where(c => !c.IsIncomingRequest).ToList();
            var requests = visible.Where(c => c.IsIncomingRequest).ToList();

            if (_filterText.Length == 0)
            {
                if (requests.Count > 0 && !Touch) _host.Children.Add(RequestsNotice(requests.Count));

                var favorites = friends.Where(c => Settings != null && Settings.IsFavorite(c.User.Id)).ToList();
                if (favorites.Count > 0 && AddSection("Favorites", "(" + favorites.Count(f => f.Status != PresenceStatus.Offline) + "/" + favorites.Count + ")", true))
                {
                    foreach (var contact in favorites) _host.Children.Add(BuildRow(contact, "fav:"));
                }

                if (rooms.Count > 0 && AddSection("Groups", "(" + rooms.Count + ")"))
                {
                    foreach (var room in rooms)
                    {
                        _host.Children.Add(BuildRoomRow(room));
                        if (_expanded.Contains(room.Id)) AddMemberRows(room);
                    }
                }

                AddBucket("Available", friends.Where(c => c.Status == PresenceStatus.Online).ToList());
                AddBucket("Busy", friends.Where(c => c.Status == PresenceStatus.Busy).ToList());
                AddBucket("Away", friends.Where(c => c.Status == PresenceStatus.Away).ToList());
                AddBucket("Offline", friends.Where(c => c.Status == PresenceStatus.Offline).ToList());

                if (requests.Count + _outgoing.Count > 0)
                {
                    var note = "(" + requests.Count + " in" + (_outgoing.Count > 0 ? " · " + _outgoing.Count + " sent" : string.Empty) + ")";
                    if (AddSection("Requests", note))
                    {
                        foreach (var contact in requests) _host.Children.Add(BuildRow(contact));
                        foreach (var contact in _outgoing) _host.Children.Add(BuildRow(contact));
                    }
                }

                if (visible.Count == 0 && rooms.Count == 0) _host.Children.Add(Empty("No contacts yet"));
            }
            else
            {
                AddSection("Search results", "(" + (visible.Count + rooms.Count) + ")");
                foreach (var room in rooms) _host.Children.Add(BuildRoomRow(room));
                foreach (var contact in visible) _host.Children.Add(BuildRow(contact));
                if (visible.Count == 0 && rooms.Count == 0) _host.Children.Add(Empty("No matches"));
            }
        }

        private static Control Empty(string text)
        {
            return new TextBlock { Text = text, FontSize = 12.5, Margin = new Thickness(0, 30, 0, 0), HorizontalAlignment = HorizontalAlignment.Center }
                .Res(TextBlock.ForegroundProperty, "TextSoft");
        }

        private Control RequestsNotice(int count)
        {
            var line = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
            line.Children.Add(HearthParts.Text(count == 1 ? "1 contact request is waiting." : count + " contact requests are waiting.", 12));
            var review = HearthParts.Word("Review", () =>
            {
                _collapsedSections.Remove("Requests");
                Render();
                var last = _host.Children.LastOrDefault();
                if (last != null) last.BringIntoView();
            });
            review.Classes.Add("link");
            line.Children.Add(review);
            var strip = new Border { Child = line, Margin = new Thickness(7, 6, 7, 2) };
            strip.Classes.Add("notice");
            strip.Padding = new Thickness(9, 3);
            return strip;
        }

        private void AddBucket(string title, List<Contact> contacts)
        {
            if (contacts.Count == 0 && (Touch || title != "Available")) return;
            if (AddSection(title, "(" + contacts.Count + ")"))
            {
                foreach (var contact in contacts) _host.Children.Add(BuildRow(contact));
            }
        }

        private static string Displayable(string text)
        {
            return MainWindow.Displayable(text);
        }

        private static bool Matches(string filter, string value)
        {
            if (filter.Length == 0) return true;
            return (value ?? string.Empty).IndexOf(filter, StringComparison.CurrentCultureIgnoreCase) >= 0;
        }

        /// <summary>A section heading; clicking it folds the section. Returns whether it is open.</summary>
        private bool AddSection(string title, string count, bool star = false)
        {
            var key = title;
            var open = !_collapsedSections.Contains(key);

            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, Margin = new Thickness(10, 9, 8, 3), Background = Brushes.Transparent, Cursor = new Cursor(StandardCursorType.Hand) };
            if (star) row.Children.Add(HearthParts.Glyph(HearthParts.Glyphs.Star, 15, "Section"));
            row.Children.Add(HearthParts.Text(title, 15, "Section"));
            if (!string.IsNullOrEmpty(count))
                row.Children.Add(new TextBlock { Text = count, FontSize = 12, VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 2, 0, 0) }.Res(TextBlock.ForegroundProperty, "TextFaint"));
            if (!open) row.Children.Add(new TextBlock { Text = "▸", FontSize = 11, VerticalAlignment = VerticalAlignment.Center }.Res(TextBlock.ForegroundProperty, "TextFaint"));
            row.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton != MouseButton.Left) return;
                if (!_collapsedSections.Remove(key)) _collapsedSections.Add(key);
                Render();
            };
            _host.Children.Add(row);
            return open;
        }

        private static string RowKey(string id) => "row:" + id;

        private Border NewRow(string id, double indent)
        {
            var row = new Border
            {
                Tag = RowKey(id),
                Height = RowHeight,
                Padding = new Thickness(indent, 0, 10, 0),
                Margin = new Thickness(1, 0, 1, 0),
            };
            row.Classes.Add("row");
            if (id == _selectedId) row.Classes.Add("selected");
            return row;
        }

        private void WireRow(Border row, string id, Action activate, Action<Control> menu)
        {
            row.Tapped += (s, e) =>
            {
                if (e.Handled || e.Pointer == null || e.Pointer.Type != PointerType.Touch) return;
                activate();
            };
            row.Holding += (s, e) =>
            {
                if (e.HoldingState != HoldingState.Started) return;
                e.Handled = true;
                _selectedId = id;
                Render();
                var fresh = _host.Children.OfType<Border>().FirstOrDefault(r => r.Tag as string == RowKey(id));
                menu(fresh ?? row);
            };
            row.PointerPressed += (s, e) =>
            {
                var point = e.GetCurrentPoint(row);
                if (e.Pointer.Type == PointerType.Touch) return;
                if (point.Properties.IsLeftButtonPressed)
                {
                    if (e.ClickCount >= 2)
                    {
                        activate();
                    }
                    else if (_selectedId != id)
                    {
                        _selectedId = id;
                        Render();
                    }
                    e.Handled = true;
                }
                else if (point.Properties.IsRightButtonPressed)
                {
                    _selectedId = id;
                    e.Handled = true;
                }
            };
            row.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton != MouseButton.Right) return;
                e.Handled = true;
                menu(row);
            };
        }

        private static Grid Line(Control left, Control name, Control rest, Control note)
        {
            var grid = new Grid { ColumnDefinitions = new ColumnDefinitions("Auto,Auto,*,Auto"), VerticalAlignment = VerticalAlignment.Center };
            if (left != null) { left.Margin = new Thickness(0, 0, 8, 0); grid.Children.Add(left); }
            Grid.SetColumn(name, 1);
            grid.Children.Add(name);
            if (rest != null) { Grid.SetColumn(rest, 2); rest.Margin = new Thickness(6, 0, 0, 0); grid.Children.Add(rest); }
            if (note != null) { Grid.SetColumn(note, 3); note.Margin = new Thickness(8, 0, 0, 0); grid.Children.Add(note); }
            return grid;
        }

        private static TextBlock Note(string text, string colour = "TextFaint")
        {
            return new TextBlock { Text = text, FontSize = 11, VerticalAlignment = VerticalAlignment.Center }.Res(TextBlock.ForegroundProperty, colour);
        }

        private Control BuildRoomRow(Room room)
        {
            var row = NewRow(room.Id, 22);
            var expanded = _expanded.Contains(room.Id);

            int unread;
            _unread.TryGetValue(room.Id, out unread);
            var label = string.IsNullOrWhiteSpace(room.Name) ? "Group conversation" : Displayable(room.Name);

            var square = HearthParts.PresenceSquare(room.Members != null && room.Members.Any(m => m != null && m.Id != (_account.Me == null ? null : _account.Me.Id) && HearthParts.IsOnline(m.Status)) ? PresenceStatus.Online : PresenceStatus.Offline);
            var head = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4 };
            var chevron = new TextBlock { Text = expanded ? "▾" : "▸", FontSize = 11, Width = 10, VerticalAlignment = VerticalAlignment.Center, Cursor = new Cursor(StandardCursorType.Hand), Background = Brushes.Transparent }
                .Res(TextBlock.ForegroundProperty, "TextSoft");
            chevron.PointerPressed += (s, e) =>
            {
                if (!_expanded.Remove(room.Id)) _expanded.Add(room.Id);
                Render();
                e.Handled = true;
            };
            head.Children.Add(chevron);
            var name = HearthParts.Text(label, 12.5, unread > 0 ? "Section" : "Text", unread > 0);
            head.Children.Add(name);

            Control note = null;
            if (unread > 0) note = Note(unread + " new", "Section");
            else if (room.Encrypted)
            {
                var lockRow = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 3 };
                lockRow.Children.Add(HearthParts.Glyph(HearthParts.Glyphs.Lock, 10, "TextFaint"));
                lockRow.Children.Add(Note("e2e"));
                note = lockRow;
            }
            row.Child = Line(square, head, null, note);

            WireRow(row, room.Id, () => RoomActivated?.Invoke(room), r => RoomMenuRequested?.Invoke(room, r));
            return row;
        }

        private void AddMemberRows(Room room)
        {
            if (room.Members == null) return;
            var selfId = _account.Me == null ? null : _account.Me.Id;
            foreach (var member in room.Members
                .Where(m => m != null && m.Id != selfId)
                .OrderBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase))
            {
                var status = string.IsNullOrEmpty(member.Status) ? PresenceStatus.Offline : member.Status;
                var row = new Border { Height = RowHeight - 3, Padding = new Thickness(50, 0, 10, 0) };
                var name = string.IsNullOrWhiteSpace(member.DisplayName) ? Displayable(member.Username) : Displayable(member.DisplayName);
                row.Child = Line(HearthParts.PresenceSquare(status), HearthParts.Text(name, 12, "TextSoft"), null,
                    member.Id == room.CreatedBy ? Note("maker") : null);
                _host.Children.Add(row);
            }
        }

        private Control BuildRow(Contact contact, string keyPrefix = "")
        {
            var row = NewRow(keyPrefix + contact.User.Id, 22);

            int unread;
            _unread.TryGetValue(contact.User.Id, out unread);
            var display = string.IsNullOrWhiteSpace(contact.User.DisplayName)
                ? Displayable(contact.User.Username)
                : Displayable(contact.User.DisplayName);
            var name = HearthParts.Text(display, 12.5, unread > 0 ? "Section" : "Text", unread > 0);

            Control personal = null;
            var message = Displayable(contact.User.StatusMessage);
            if (!string.IsNullOrWhiteSpace(message) && !contact.IsIncomingRequest && !contact.IsOutgoingRequest)
                personal = HearthParts.Text(message, 12, "TextSoft");

            Control note = null;
            if (contact.IsIncomingRequest)
            {
                var answers = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 0 };
                answers.Children.Add(Small(HearthParts.Word("Accept", () => RequestAnswered?.Invoke(contact, true))));
                answers.Children.Add(Note("·"));
                answers.Children.Add(Small(HearthParts.Word("Ignore", () => RequestAnswered?.Invoke(contact, false))));
                note = answers;
            }
            else if (contact.IsOutgoingRequest) note = Note("sent");
            else if (unread > 0) note = Note(unread + " new", "Section");
            else if (_typing.Contains(contact.User.Id)) note = Note("writing…", "Typing");

            row.Child = Line(HearthParts.PresenceSquare(contact.Status), name, personal, note);
            if (!contact.IsOutgoingRequest)
                WireRow(row, keyPrefix + contact.User.Id, () => ContactActivated?.Invoke(contact), r => ContactMenuRequested?.Invoke(contact, r));
            return row;
        }

        private static Button Small(Button word)
        {
            word.FontSize = 11;
            word.Padding = new Thickness(3, 0);
            word.Classes.Add("link");
            return word;
        }

        internal sealed class Contact
        {
            public Contact(HearthUser user) { User = user; }

            public HearthUser User { get; set; }

            public bool IsIncomingRequest { get; set; }

            public bool IsOutgoingRequest { get; set; }

            public string Status
            {
                get
                {
                    if (IsIncomingRequest || IsOutgoingRequest) return PresenceStatus.Offline;
                    var status = User.Status;
                    if (status == PresenceStatus.Online || status == PresenceStatus.Busy || status == PresenceStatus.Away) return status;
                    return PresenceStatus.Offline;
                }
            }
        }
    }
}
