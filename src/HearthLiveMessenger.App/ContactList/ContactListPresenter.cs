using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.ContactList
{
    /// <summary>
    /// The contact list (DesktopA board, window A): Favorites, Groups (with Archive), the presence
    /// sections and Requests, in Hearth rows: presence square, name, personal message, a soft note on
    /// the right ("3 new", "writing…", "in a call · join", the e2e lock). Same layout as the Linux client.
    /// </summary>
    internal sealed class ContactListPresenter
    {
        private static double RowHeight { get { return HearthResources.Compact ? 21 : 25; } }

        private readonly Panel _host;
        private readonly HearthAccount _account;
        private readonly List<Contact> _contacts = new List<Contact>();
        private readonly List<Contact> _outgoing = new List<Contact>();
        private readonly List<Room> _rooms = new List<Room>();
        private readonly List<Room> _archived = new List<Room>();
        private string _filterText = string.Empty;
        private string _selectedId;
        private bool _loaded;
        private readonly HashSet<string> _expanded = new HashSet<string>(StringComparer.Ordinal);
        private readonly HashSet<string> _collapsedSections = new HashSet<string>(StringComparer.Ordinal) { "Archive" };
        private readonly Dictionary<string, int> _unread = new Dictionary<string, int>(StringComparer.Ordinal);
        private readonly HashSet<string> _typing = new HashSet<string>(StringComparer.Ordinal);
        private readonly List<Room> _direct = new List<Room>();

        public ContactListPresenter(Panel host, HearthAccount account)
        {
            _host = host;
            _account = account;
        }

        public event Action<Contact> ContactActivated;
        public event Action<Room> RoomActivated;
        public event Action<Contact, UIElement> ContactMenuRequested;
        public event Action<Room, UIElement> RoomMenuRequested;
        /// <summary>Accept (true) or Ignore (false) on a request row.</summary>
        public event Action<Contact, bool> RequestAnswered;
        /// <summary>"in a call · join" on a row: the room id of the call.</summary>
        public event Action<string> JoinCallRequested;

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

            SetRoomsQuietly(rooms);
            foreach (var room in rooms)
            {
                if (room.Unread <= 0) continue;
                var key = room.IsDirect ? OtherId(room) : room.Id;
                if (key != null) _unread[key] = room.Unread;
            }

            _loaded = true;
            Render();
        }

        private void SetRoomsQuietly(IEnumerable<Room> rooms)
        {
            var all = rooms.Where(r => r != null).ToList();
            _rooms.Clear();
            _rooms.AddRange(all.Where(r => !r.Archived && !r.IsDirect));
            _archived.Clear();
            _archived.AddRange(all.Where(r => r.Archived));
            _direct.Clear();
            _direct.AddRange(all.Where(r => r.IsDirect));
        }

        private string OtherId(Room room)
        {
            var other = room.OtherMember(_account.Me == null ? null : _account.Me.Id);
            return other == null ? null : other.Id;
        }

        /// <summary>Adds or refreshes one room as the server reports it.</summary>
        public void UpsertRoom(Room room)
        {
            if (room == null || string.IsNullOrEmpty(room.Id)) return;
            _rooms.RemoveAll(r => r.Id == room.Id);
            _archived.RemoveAll(r => r.Id == room.Id);
            _direct.RemoveAll(r => r.Id == room.Id);
            if (room.Archived) _archived.Add(room);
            else if (room.IsDirect) _direct.Add(room);
            else _rooms.Add(room);
            if (_loaded) Render();
        }

        public void RemoveRoom(string roomId)
        {
            if (string.IsNullOrEmpty(roomId)) return;
            _rooms.RemoveAll(r => r.Id == roomId);
            _archived.RemoveAll(r => r.Id == roomId);
            _direct.RemoveAll(r => r.Id == roomId);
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

        /// <summary>A call started or ended somewhere: the "in a call · join" lines follow it.</summary>
        public void NoteCalls()
        {
            if (_loaded) Render();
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

        /// <summary>The room id of a call in progress that this row stands for, if any.</summary>
        private string CallIn(string roomId)
        {
            var calls = _account.Session.ActiveCalls;
            if (calls == null || roomId == null) return null;
            var me = _account.Me == null ? null : _account.Me.Id;
            var call = calls.FirstOrDefault(c => c != null && c.RoomId == roomId && c.Participants != null && c.Participants.Count > 0);
            if (call == null || (me != null && call.Participants.Contains(me))) return null;
            return call.RoomId;
        }

        private string DirectRoomWith(string userId)
        {
            var me = _account.Me == null ? null : _account.Me.Id;
            var room = _direct.FirstOrDefault(r => { var o = r.OtherMember(me); return o != null && o.Id == userId; });
            return room == null ? null : room.Id;
        }

        public void Render()
        {
            _host.Children.Clear();

            var rooms = _rooms.Where(r => Matches(_filterText, r.Name)).OrderBy(r => r.Name, StringComparer.CurrentCultureIgnoreCase).ToList();
            var visible = _contacts
                .Where(c => Matches(_filterText, c.User.Username) || Matches(_filterText, c.User.DisplayName))
                .OrderBy(c => c.User.DisplayName ?? c.User.Username, StringComparer.CurrentCultureIgnoreCase)
                .ToList();
            var friends = visible.Where(c => !c.IsIncomingRequest).ToList();
            var requests = visible.Where(c => c.IsIncomingRequest).ToList();

            if (_filterText.Length == 0)
            {
                if (requests.Count > 0) _host.Children.Add(RequestsNotice(requests.Count));

                var favorites = friends.Where(c => Settings != null && Settings.IsFavorite(c.User.Id)).ToList();
                if (favorites.Count > 0 && AddSection("Favorites", "(" + favorites.Count(f => f.Status != PresenceStatus.Offline) + "/" + favorites.Count + ")", true))
                {
                    foreach (var contact in favorites) _host.Children.Add(BuildRow(contact, "fav:"));
                }

                if (rooms.Count + _archived.Count > 0 && AddSection("Groups", "(" + rooms.Count + ")"))
                {
                    foreach (var room in rooms)
                    {
                        _host.Children.Add(BuildRoomRow(room));
                        if (_expanded.Contains(room.Id)) AddMemberRows(room);
                    }
                    if (_archived.Count > 0)
                    {
                        _host.Children.Add(BuildArchiveRow());
                        if (!_collapsedSections.Contains("Archive"))
                            foreach (var room in _archived.OrderBy(r => r.Name, StringComparer.CurrentCultureIgnoreCase)) _host.Children.Add(BuildArchivedRow(room));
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

        private static UIElement Empty(string text)
        {
            var t = HearthParts.Text(text, 12.5, "TextSoft");
            t.Margin = new Thickness(0, 30, 0, 0);
            t.HorizontalAlignment = HorizontalAlignment.Center;
            return t;
        }

        private UIElement RequestsNotice(int count)
        {
            var line = new StackPanel { Orientation = Orientation.Horizontal };
            line.Children.Add(HearthParts.Text(count == 1 ? "1 contact request is waiting." : count + " contact requests are waiting.", 12));
            var review = HearthParts.Word("Review", () =>
            {
                _collapsedSections.Remove("Requests");
                Render();
                var last = _host.Children.Count > 0 ? _host.Children[_host.Children.Count - 1] as FrameworkElement : null;
                if (last != null) last.BringIntoView();
            }, link: true);
            review.Margin = new Thickness(4, 0, 0, 0);
            line.Children.Add(review);
            return new Border { Child = line, Margin = new Thickness(7, 6, 7, 2), Padding = new Thickness(9, 3, 9, 3), Style = HearthParts.S("NoticeStyle") };
        }

        private void AddBucket(string title, List<Contact> contacts)
        {
            if (contacts.Count == 0 && title != "Available") return;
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
            var row = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(10, 9, 8, 3), Background = Brushes.Transparent, Cursor = Cursors.Hand };
            if (star)
            {
                var s = HearthParts.Glyph(HearthParts.Glyphs.Star, 15, "Section");
                s.Margin = new Thickness(0, 0, 6, 0);
                row.Children.Add(s);
            }
            row.Children.Add(HearthParts.Text(title, 15, "Section"));
            if (!string.IsNullOrEmpty(count))
            {
                var c = HearthParts.Text(count, 12, "TextFaint");
                c.Margin = new Thickness(6, 2, 0, 0);
                row.Children.Add(c);
            }
            if (!open)
            {
                var more = HearthParts.Text("▸", 11, "TextFaint");
                more.Margin = new Thickness(6, 0, 0, 0);
                row.Children.Add(more);
            }
            row.MouseLeftButtonUp += (s, e) =>
            {
                if (!_collapsedSections.Remove(key)) _collapsedSections.Add(key);
                Render();
            };
            _host.Children.Add(row);
            return open;
        }

        private static string RowKey(string id) { return "row:" + id; }

        private Border NewRow(string id, double indent)
        {
            var row = new Border
            {
                Tag = RowKey(id),
                Height = RowHeight,
                Padding = new Thickness(indent, 0, 10, 0),
                Margin = new Thickness(1, 0, 1, 0),
                Style = HearthParts.S(id == _selectedId ? "RowSelected" : "Row"),
            };
            return row;
        }

        private void WireRow(Border row, string id, Action activate, Action<UIElement> menu)
        {
            row.MouseLeftButtonDown += (s, e) =>
            {
                if (e.ClickCount >= 2) activate();
                else if (_selectedId != id)
                {
                    _selectedId = id;
                    Render();
                }
                e.Handled = true;
            };
            row.MouseRightButtonUp += (s, e) =>
            {
                e.Handled = true;
                if (_selectedId != id)
                {
                    _selectedId = id;
                    Render();
                    var fresh = _host.Children.OfType<Border>().FirstOrDefault(r => r.Tag as string == RowKey(id));
                    menu(fresh ?? row);
                    return;
                }
                menu(row);
            };
        }

        private static Grid Line(FrameworkElement left, FrameworkElement name, FrameworkElement rest, FrameworkElement note)
        {
            var grid = new Grid { VerticalAlignment = VerticalAlignment.Center };
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            if (left != null) { left.Margin = new Thickness(0, 0, 8, 0); grid.Children.Add(left); }
            Grid.SetColumn(name, 1);
            grid.Children.Add(name);
            if (rest != null) { Grid.SetColumn(rest, 2); rest.Margin = new Thickness(6, 0, 0, 0); grid.Children.Add(rest); }
            if (note != null) { Grid.SetColumn(note, 3); note.Margin = new Thickness(8, 0, 0, 0); grid.Children.Add(note); }
            return grid;
        }

        private static TextBlock Note(string text, string colour = "TextFaint")
        {
            return HearthParts.Text(text, 11, colour);
        }

        /// <summary>"in a call · join" when a call is running in that room.</summary>
        private FrameworkElement JoinNote(string callRoom)
        {
            var row = new StackPanel { Orientation = Orientation.Horizontal };
            row.Children.Add(Note("in a call ·"));
            row.Children.Add(Small(HearthParts.Word("join", () => JoinCallRequested?.Invoke(callRoom), link: true)));
            return row;
        }

        private UIElement BuildRoomRow(Room room)
        {
            var row = NewRow(room.Id, 22);
            var expanded = _expanded.Contains(room.Id);
            int unread;
            _unread.TryGetValue(room.Id, out unread);
            var label = string.IsNullOrWhiteSpace(room.Name) ? "Group conversation" : Displayable(room.Name);
            var me = _account.Me == null ? null : _account.Me.Id;
            var square = HearthParts.PresenceSquare(room.Members != null && room.Members.Any(m => m != null && m.Id != me && HearthParts.IsOnline(m.Status)) ? PresenceStatus.Online : PresenceStatus.Offline);
            var head = new StackPanel { Orientation = Orientation.Horizontal };
            var chevron = HearthParts.Text(expanded ? "▾" : "▸", 11, "TextSoft");
            chevron.Width = 12;
            chevron.Background = Brushes.Transparent;
            chevron.Cursor = Cursors.Hand;
            chevron.MouseLeftButtonDown += (s, e) =>
            {
                if (!_expanded.Remove(room.Id)) _expanded.Add(room.Id);
                Render();
                e.Handled = true;
            };
            head.Children.Add(chevron);
            head.Children.Add(HearthParts.Text(label, 12.5, unread > 0 ? "Section" : "Text", unread > 0));

            FrameworkElement note = null;
            var call = CallIn(room.Id);
            if (call != null) note = JoinNote(call);
            else if (unread > 0) note = Note(unread + " new", "Section");
            else if (room.Encrypted)
            {
                var lockRow = new StackPanel { Orientation = Orientation.Horizontal };
                var l = HearthParts.Glyph(HearthParts.Glyphs.Lock, 10, "TextFaint");
                l.Margin = new Thickness(0, 0, 3, 0);
                lockRow.Children.Add(l);
                lockRow.Children.Add(Note("e2e"));
                note = lockRow;
            }
            row.Child = Line(square, head, null, note);
            WireRow(row, room.Id, () => RoomActivated?.Invoke(room), r => RoomMenuRequested?.Invoke(room, r));
            return row;
        }

        private UIElement BuildArchiveRow()
        {
            var row = NewRow("archive", 22);
            var open = !_collapsedSections.Contains("Archive");
            var head = new StackPanel { Orientation = Orientation.Horizontal };
            var chevron = HearthParts.Text(open ? "▾" : "▸", 11, "TextSoft");
            chevron.Width = 12;
            head.Children.Add(chevron);
            head.Children.Add(HearthParts.Text("Archive", 12.5));
            row.Child = Line(HearthParts.PresenceSquare(PresenceStatus.Offline), head, null, Note(_archived.Count.ToString()));
            row.MouseLeftButtonDown += (s, e) =>
            {
                if (!_collapsedSections.Remove("Archive")) _collapsedSections.Add("Archive");
                Render();
                e.Handled = true;
            };
            return row;
        }

        private UIElement BuildArchivedRow(Room room)
        {
            var row = NewRow(room.Id, 40);
            var label = string.IsNullOrWhiteSpace(room.Name) ? "Conversation" : Displayable(room.Name);
            var restore = Small(HearthParts.Word("Restore", async () =>
            {
                try
                {
                    var fresh = await _account.Session.Api.ArchiveRoomAsync(room.Id, false);
                    UpsertRoom(fresh ?? room);
                }
                catch (Exception ex) { System.Diagnostics.Debug.WriteLine("restore room: " + ex.Message); }
            }, link: true));
            row.Child = Line(null, HearthParts.Text(label, 12, "TextSoft"), null, restore);
            WireRow(row, room.Id, () => RoomActivated?.Invoke(room), r => RoomMenuRequested?.Invoke(room, r));
            return row;
        }

        private void AddMemberRows(Room room)
        {
            if (room.Members == null) return;
            var selfId = _account.Me == null ? null : _account.Me.Id;
            foreach (var member in room.Members.Where(m => m != null && m.Id != selfId).OrderBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase))
            {
                var status = string.IsNullOrEmpty(member.Status) ? PresenceStatus.Offline : member.Status;
                var row = new Border { Height = RowHeight - 3, Padding = new Thickness(50, 0, 10, 0) };
                var name = string.IsNullOrWhiteSpace(member.DisplayName) ? Displayable(member.Username) : Displayable(member.DisplayName);
                row.Child = Line(HearthParts.PresenceSquare(status), HearthParts.Text(name, 12, "TextSoft"), null, member.Id == room.CreatedBy ? Note("maker") : null);
                _host.Children.Add(row);
            }
        }

        private UIElement BuildRow(Contact contact, string keyPrefix = "")
        {
            var row = NewRow(keyPrefix + contact.User.Id, 22);
            int unread;
            _unread.TryGetValue(contact.User.Id, out unread);
            var display = string.IsNullOrWhiteSpace(contact.User.DisplayName) ? Displayable(contact.User.Username) : Displayable(contact.User.DisplayName);
            var name = HearthParts.Text(display, 12.5, unread > 0 ? "Section" : "Text", unread > 0);

            FrameworkElement personal = null;
            var message = Displayable(contact.User.StatusMessage);
            if (!string.IsNullOrWhiteSpace(message) && !contact.IsIncomingRequest && !contact.IsOutgoingRequest)
                personal = HearthParts.Text(message, 12, "TextSoft");

            FrameworkElement note = null;
            var call = contact.IsIncomingRequest || contact.IsOutgoingRequest ? null : CallIn(DirectRoomWith(contact.User.Id));
            if (contact.IsIncomingRequest)
            {
                var answers = new StackPanel { Orientation = Orientation.Horizontal };
                answers.Children.Add(Small(HearthParts.Word("Accept", () => RequestAnswered?.Invoke(contact, true), link: true)));
                answers.Children.Add(Note("·"));
                answers.Children.Add(Small(HearthParts.Word("Ignore", () => RequestAnswered?.Invoke(contact, false), link: true)));
                note = answers;
            }
            else if (contact.IsOutgoingRequest) note = Note("sent");
            else if (call != null) note = JoinNote(call);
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
            word.Padding = new Thickness(3, 0, 3, 0);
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
