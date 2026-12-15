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
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App.ContactList
{
    /// <summary>
    /// The contact list's data and rows: the same sections, glyphs, indents and
    /// selection look as the Windows build's presenter, built from Avalonia
    /// elements.
    /// </summary>
    internal sealed class ContactListPresenter
    {
        /// <summary>
        /// Finger-sized rows for the phone: taller rows, wider tap targets, and no desktop-only
        /// parts (the drag-to-favorites area, empty presence sections). The desktop keeps the
        /// client's exact 20 px rows.
        /// </summary>
        public static bool Touch { get; set; }

        private static double RowHeight => Touch ? 36 : 20;
        private static double SectionHeight => Touch ? 28 : 18;
        private static double SectionGap => Touch ? 10 : 5;
        private static double MemberHeight => Touch ? 32 : 20;

        private static readonly IBrush SectionBrush = new SolidColorBrush(Color.FromRgb(0x35, 0x5A, 0x88));
        private static readonly IBrush NameBrush = new SolidColorBrush(Color.FromRgb(0x33, 0x33, 0x33));
        private static readonly IBrush HintBrush = new SolidColorBrush(Color.FromRgb(0x6D, 0x6D, 0x6D));
        private static readonly IBrush SelectionBorder = new SolidColorBrush(Color.FromRgb(0x9A, 0xDF, 0xFE));
        private static readonly IBrush SelectedFill = Vertical(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD));
        private static readonly IBrush HoverFill = Vertical(Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xE3, 0xF5, 0xFE));

        private readonly Panel _host;
        private readonly HearthAccount _account;
        private readonly List<Contact> _contacts = new List<Contact>();
        private readonly List<Room> _rooms = new List<Room>();
        private string _filterText = string.Empty;
        private string _selectedId;
        private bool _loaded;
        private readonly HashSet<string> _expanded = new HashSet<string>(StringComparer.Ordinal);
        private readonly HashSet<string> _collapsedSections = new HashSet<string>(StringComparer.Ordinal);
        private readonly Dictionary<string, int> _unread = new Dictionary<string, int>(StringComparer.Ordinal);

        public ContactListPresenter(Panel host, HearthAccount account)
        {
            _host = host;
            _account = account;
        }

        public event Action<Contact> ContactActivated;
        public event Action<Room> RoomActivated;
        public event Action<Contact, Control> ContactMenuRequested;
        public event Action<Room, Control> RoomMenuRequested;

        private static IBrush Vertical(Color top, Color bottom)
        {
            return new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
                EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                GradientStops = { new GradientStop(top, 0), new GradientStop(bottom, 1) },
            };
        }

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

            _rooms.Clear();
            _rooms.AddRange(rooms.Where(r => !r.Archived && !r.IsDirect));

            _loaded = true;
            Render();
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

            if (_filterText.Length == 0)
            {
                if (!Touch)
                {
                    AddSection("Favorites (0/0)", -1, "Assets/glyph-favorite.png");
                    AddHint("Drag your favorite contacts here, or add them", 0, 46);
                    AddHint("from your contact list.", 0, 46);
                }

                if (rooms.Count > 0)
                {
                    if (AddSection("Groups", rooms.Count, "Assets/glyph-group2.png"))
                    {
                        foreach (var room in rooms)
                        {
                            _host.Children.Add(BuildRoomRow(room));
                            if (_expanded.Contains(room.Id)) AddMemberRows(room);
                        }
                    }
                }

                AddBucket("Available", visible.Where(c => c.Status == PresenceStatus.Online).ToList());
                AddBucket("Busy", visible.Where(c => c.Status == PresenceStatus.Busy).ToList());
                AddBucket("Away", visible.Where(c => c.Status == PresenceStatus.Away).ToList());
                AddBucket("Offline", visible.Where(c => c.Status == PresenceStatus.Offline).ToList());

                if (visible.Count == 0 && rooms.Count == 0)
                {
                    AddHint("No contacts or groups yet.", 12);
                    AddHint("Use the add-contact button to invite someone.", 4);
                }
            }
            else
            {
                AddSection("Search results", visible.Count + rooms.Count);
                foreach (var room in rooms) _host.Children.Add(BuildRoomRow(room));
                foreach (var contact in visible) _host.Children.Add(BuildRow(contact));
                if (visible.Count == 0 && rooms.Count == 0) AddHint("No matches were found.", 12);
            }
        }

        private void AddBucket(string title, List<Contact> contacts)
        {
            if (Touch && contacts.Count == 0) return;
            if (AddSection(title, contacts.Count))
            {
                foreach (var contact in contacts) _host.Children.Add(BuildRow(contact));
            }
        }

        private static string Displayable(string text)
        {
            return MainWindow.Displayable(text);
        }

        private static string PresenceFile(string status)
        {
            if (status == PresenceStatus.Online) return "presence-online.png";
            if (status == PresenceStatus.Busy) return "presence-busy.png";
            if (status == PresenceStatus.Away) return "presence-away.png";
            return "presence-offline.png";
        }

        private static bool Matches(string filter, string value)
        {
            if (filter.Length == 0) return true;
            return (value ?? string.Empty).IndexOf(filter, StringComparison.CurrentCultureIgnoreCase) >= 0;
        }

        private static Image Glyph(string path, double size, double left)
        {
            return new Image
            {
                Source = AppImages.Load(path),
                Width = size,
                Height = size,
                Stretch = Stretch.None,
                Margin = new Thickness(left, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }

        /// <summary>A section heading; clicking it folds the section, as in the client. Returns whether it is open.</summary>
        private bool AddSection(string title, int count, string icon = null)
        {
            var key = title;
            if (count >= 0) title = title + " (" + count + ")";
            var open = !_collapsedSections.Contains(key);

            var row = new Grid { Height = SectionHeight, Margin = new Thickness(0, SectionGap, 0, 0), Background = Brushes.Transparent };
            if (icon != null)
            {
                var image = Glyph(icon, 16, 8);
                image.Stretch = Stretch.Uniform;
                row.Children.Add(image);
            }
            else
            {
                var chevron = new Path
                {
                    Data = Geometry.Parse(open ? "M 0,0 L 7,0 L 3.5,4 Z" : "M 0,0 L 4,3.5 L 0,7 Z"),
                    Fill = new SolidColorBrush(Color.FromRgb(0x4A, 0x6A, 0x86)),
                    Margin = new Thickness(open ? 13 : 15, 0, 0, 0),
                    HorizontalAlignment = HorizontalAlignment.Left,
                    VerticalAlignment = VerticalAlignment.Center,
                };
                row.Children.Add(chevron);
                row.Cursor = new Cursor(StandardCursorType.Hand);
                row.PointerReleased += (s, e) =>
                {
                    if (e.Pointer.Type == PointerType.Touch) return;
                    if (e.InitialPressMouseButton != MouseButton.Left) return;
                    if (!_collapsedSections.Remove(key)) _collapsedSections.Add(key);
                    Render();
                };
                // A tap, not a release, so scrolling over a heading doesn't fold it.
                row.Tapped += (s, e) =>
                {
                    if (e.Pointer == null || e.Pointer.Type != PointerType.Touch) return;
                    if (!_collapsedSections.Remove(key)) _collapsedSections.Add(key);
                    Render();
                };
            }

            row.Children.Add(new WlmText
            {
                Text = title,
                FontSize = 12,
                Foreground = SectionBrush,
                Margin = new Thickness(icon == null || Touch ? 30 : 27, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });
            _host.Children.Add(row);
            return open;
        }

        private void AddHint(string text, double top, double left = 40)
        {
            _host.Children.Add(new WlmText
            {
                Text = text,
                FontSize = 10.67,
                Foreground = HintBrush,
                Margin = new Thickness(left, top + 3, 10, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
            });
        }

        private static string RowKey(string id) => "row:" + id;

        private Grid NewRow(string id)
        {
            var selected = id == _selectedId;
            var row = new Grid
            {
                Tag = RowKey(id),
                Height = RowHeight,
                Background = selected ? SelectedFill : Brushes.Transparent,
                Cursor = new Cursor(StandardCursorType.Hand),
                Margin = new Thickness(1, 0, 1, 0),
            };
            if (selected)
            {
                row.Children.Add(new Border { BorderBrush = SelectionBorder, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(2) });
            }
            row.PointerEntered += (s, e) => { if (id != _selectedId) row.Background = HoverFill; };
            row.PointerExited += (s, e) => { if (id != _selectedId) row.Background = Brushes.Transparent; };
            return row;
        }

        private void WireRow(Grid row, string id, Action activate, Action<Control> menu)
        {
            // Touch (a phone, or a touchscreen laptop): a tap opens, a long press is the
            // right-click menu. A tap rather than a press, so scrolling the list never opens a chat.
            row.Tapped += (s, e) =>
            {
                if (e.Handled || e.Pointer == null || e.Pointer.Type != PointerType.Touch) return;
                // A tap opens the chat without selecting the row: on a phone a selection left
                // behind stays highlighted on the list after coming back.
                activate();
            };
            row.Holding += (s, e) =>
            {
                if (e.HoldingState != HoldingState.Started) return;
                e.Handled = true;
                _selectedId = id;
                Render();
                // Render() rebuilt the list, so this row has left the tree: anchor the menu on
                // its replacement, or it has nowhere to open.
                var fresh = _host.Children.OfType<Grid>().FirstOrDefault(r => r.Tag as string == RowKey(id));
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

        private Control BuildRoomRow(Room room)
        {
            var row = NewRow(room.Id);
            var expanded = _expanded.Contains(room.Id);

            var chevron = new Path
            {
                Data = Geometry.Parse(expanded ? "M 0,0 L 7,0 L 3.5,4 Z" : "M 0,0 L 4,3.5 L 0,7 Z"),
                Fill = new SolidColorBrush(Color.FromRgb(0x4A, 0x6A, 0x86)),
                Margin = new Thickness(expanded ? 8 : 10, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            };
            var chevronHit = new Border
            {
                Width = Touch ? 34 : 14,
                Background = Brushes.Transparent,
                Margin = new Thickness(5, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
            };
            chevronHit.Tapped += (s, e) =>
            {
                if (e.Pointer == null || e.Pointer.Type != PointerType.Touch) return;
                if (!_expanded.Remove(room.Id)) _expanded.Add(room.Id);
                Render();
                e.Handled = true;
            };
            chevronHit.PointerPressed += (s, e) =>
            {
                if (e.Pointer.Type == PointerType.Touch) { e.Handled = true; return; }
                if (!e.GetCurrentPoint(chevronHit).Properties.IsLeftButtonPressed) return;
                if (!_expanded.Remove(room.Id)) _expanded.Add(room.Id);
                Render();
                e.Handled = true;
            };
            row.Children.Add(chevron);

            var glyph = Glyph("Assets/glyph-group2.png", 16, 16);
            glyph.Stretch = Stretch.Uniform;
            row.Children.Add(glyph);

            int unread;
            _unread.TryGetValue(room.Id, out unread);
            var label = string.IsNullOrWhiteSpace(room.Name) ? "Group conversation" : Displayable(room.Name);
            if (unread > 0) label += " (" + unread + ")";

            row.Children.Add(new WlmText
            {
                Text = label,
                FontSize = 12,
                IsBold = unread > 0,
                Foreground = unread > 0 ? SectionBrush : NameBrush,
                Margin = new Thickness(36, 0, 4, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });
            row.Children.Add(chevronHit);

            WireRow(row, room.Id, () => RoomActivated?.Invoke(room), r => RoomMenuRequested?.Invoke(room, r));
            return row;
        }

        private void AddMemberRows(Room room)
        {
            if (room.Members == null || room.Members.Count == 0)
            {
                AddHint("There are no members in this group.", 0, 46);
                return;
            }

            var selfId = _account.Me == null ? null : _account.Me.Id;
            foreach (var member in room.Members
                .Where(m => m != null && m.Id != selfId)
                .OrderBy(m => m.DisplayName ?? m.Username, StringComparer.CurrentCultureIgnoreCase))
            {
                var row = new Grid { Height = MemberHeight };
                var status = string.IsNullOrEmpty(member.Status) ? PresenceStatus.Offline : member.Status;
                row.Children.Add(Glyph("Assets/" + PresenceFile(status), 12, 34));
                row.Children.Add(new WlmText
                {
                    Text = string.IsNullOrWhiteSpace(member.DisplayName) ? Displayable(member.Username) : Displayable(member.DisplayName),
                    FontSize = 12,
                    Foreground = NameBrush,
                    Margin = new Thickness(50, 0, 4, 0),
                    HorizontalAlignment = HorizontalAlignment.Left,
                    VerticalAlignment = VerticalAlignment.Center,
                });
                _host.Children.Add(row);
            }
        }

        private Control BuildRow(Contact contact)
        {
            var row = NewRow(contact.User.Id);
            row.Children.Add(Glyph("Assets/" + PresenceFile(contact.Status), 12, 20));

            int unread;
            _unread.TryGetValue(contact.User.Id, out unread);
            var name = string.IsNullOrWhiteSpace(contact.User.DisplayName)
                ? Displayable(contact.User.Username)
                : Displayable(contact.User.DisplayName);
            if (unread > 0) name += " (" + unread + ")";
            if (contact.IsIncomingRequest) name += " (wants to add you)";

            var line = new StackPanel
            {
                Orientation = Orientation.Horizontal,
                Margin = new Thickness(36, 0, 4, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
                ClipToBounds = true,
            };
            line.Children.Add(new WlmText
            {
                Text = name,
                FontSize = 12,
                IsBold = unread > 0,
                Foreground = unread > 0 ? SectionBrush : NameBrush,
                VerticalAlignment = VerticalAlignment.Center,
            });

            // The client prints the personal message after the name, in grey.
            var personal = Displayable(contact.User.StatusMessage);
            if (!string.IsNullOrWhiteSpace(personal))
            {
                line.Children.Add(new WlmText
                {
                    Text = "- " + personal,
                    FontSize = 12,
                    Foreground = HintBrush,
                    Margin = new Thickness(5, 0, 0, 0),
                    VerticalAlignment = VerticalAlignment.Center,
                });
            }
            row.Children.Add(line);

            WireRow(row, contact.User.Id, () => ContactActivated?.Invoke(contact), r => ContactMenuRequested?.Invoke(contact, r));
            return row;
        }

        internal sealed class Contact
        {
            public Contact(HearthUser user) { User = user; }

            public HearthUser User { get; set; }

            public bool IsIncomingRequest { get; set; }

            public string Status
            {
                get
                {
                    var status = User.Status;
                    if (status == PresenceStatus.Online || status == PresenceStatus.Busy || status == PresenceStatus.Away) return status;
                    return PresenceStatus.Offline;
                }
            }
        }
    }
}
