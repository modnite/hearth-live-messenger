using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using HearthLiveMessenger.Core;
using HearthLiveMessenger.App.Rendering;

namespace HearthLiveMessenger.App.ContactList
{
    /// <summary>
    /// The contact list's data and rows. Hearth has friends and presence, not the
    /// client's favourites/groups, so the sections are the presence buckets the
    /// client also shows (Available / Busy / Away / Offline).
    ///
    /// Rows are built as real elements (badge + GDI+ text) rather than styled list
    /// items: the text has to come from the client's rasteriser, and the client's
    /// selection look is a 1 px rule plus a gradient that is easier to control here.
    /// </summary>
    internal sealed class ContactListPresenter
    {
        private static readonly Color SectionColor = Color.FromRgb(0x35, 0x5A, 0x88);
        private static readonly Color NameColor = Color.FromRgb(0x33, 0x33, 0x33);
        private static readonly Color SelectionBorder = Color.FromRgb(0x9A, 0xDF, 0xFE);

        private readonly Panel _host;
        private readonly HearthAccount _account;
        private readonly List<Contact> _contacts = new List<Contact>();
        private readonly List<Room> _rooms = new List<Room>();
        private readonly string _filter = string.Empty;
        private string _filterText = string.Empty;
        private string _selectedId;
        private bool _loaded;
        private readonly HashSet<string> _expanded = new HashSet<string>(StringComparer.Ordinal);
        private readonly Dictionary<string, int> _unread = new Dictionary<string, int>(StringComparer.Ordinal);

        public ContactListPresenter(Panel host, HearthAccount account)
        {
            _host = host;
            _account = account;
        }

        public event Action<Contact> ContactActivated;
        public event Action<Room> RoomActivated;
        public event Action<Contact, UIElement> ContactMenuRequested;
        public event Action<Room, UIElement> RoomMenuRequested;

        public void SetFilter(string text)
        {
            _filterText = (text ?? string.Empty).Trim();
            if (_loaded) Render();
        }

        public async Task LoadAsync()
        {
            var api = _account.Session.Api;
            var list = await api.GetContactsAsync().ConfigureAwait(true);
            var users = await api.GetUsersAsync().ConfigureAwait(true);
            var rooms = await api.GetRoomsAsync().ConfigureAwait(true);

            var ids = new HashSet<string>(list.Contacts ?? new List<string>(), StringComparer.Ordinal);
            var map = users.ToDictionary(u => u.Id, StringComparer.Ordinal);

            _contacts.Clear();
            foreach (var id in ids)
            {
                HearthUser user;
                if (map.TryGetValue(id, out user)) _contacts.Add(new Contact(user));
            }

            // Incoming requests are contacts-to-be; the client lists them as well.
            if (list.Incoming != null)
            {
                foreach (var user in list.Incoming)
                {
                    if (!_contacts.Any(c => c.User.Id == user.Id)) _contacts.Add(new Contact(user));
                }
            }

            _rooms.Clear();
            _rooms.AddRange(rooms.Where(r => !r.Archived && !r.IsDirect));

            _loaded = true;
            Render();
        }

        /// <summary>
        /// Adds or refreshes one group as the server reports it, so groups created or
        /// renamed while signed in show up without a reload.
        /// </summary>
        public void UpsertRoom(Room room)
        {
            if (room == null || string.IsNullOrEmpty(room.Id)) return;
            var index = _rooms.FindIndex(r => r.Id == room.Id);
            var listed = !room.Archived && !room.IsDirect;
            if (index >= 0)
            {
                if (listed) _rooms[index] = room;
                else _rooms.RemoveAt(index);
            }
            else if (listed)
            {
                _rooms.Add(room);
            }
            else
            {
                return;
            }
            if (_loaded) Render();
        }

        public void RemoveRoom(string roomId)
        {
            if (string.IsNullOrEmpty(roomId)) return;
            var removed = _rooms.RemoveAll(r => r.Id == roomId) > 0;
            _unread.Remove(roomId);
            if (removed && _loaded) Render();
        }

        /// <summary>Counts a message for a room that is not open, so the row can show it.</summary>
        public void NoteIncoming(Message message)
        {
            if (message == null || string.IsNullOrEmpty(message.RoomId)) return;
            if (message.UserId == (_account.Me == null ? null : _account.Me.Id)) return;
            var key = _rooms.Any(r => r.Id == message.RoomId)
                ? message.RoomId
                : message.UserId;
            if (string.IsNullOrEmpty(key)) return;

            int count;
            _unread.TryGetValue(key, out count);
            _unread[key] = count + 1;
            Render();
        }

        public void MarkRead(string roomId)
        {
            if (roomId != null && _unread.Remove(roomId)) Render();
        }

        /// <summary>Updates one contact's presence without refetching everything.</summary>
        public void ApplyPresence(HearthUser user)
        {
            var contact = _contacts.FirstOrDefault(c => c.User.Id == user.Id);
            if (contact == null) return;
            contact.User = user;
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
                AddSection("Favorites (0/0)", -1, "Assets/glyph-favorite.png");
                AddHint("Drag your favorite contacts here, or add them", 0, 46);
                AddHint("from your contact list.", 0, 46);

                if (rooms.Count > 0)
                {
                    AddSection("Groups", rooms.Count, "Assets/glyph-group2.png");
                    foreach (var room in rooms)
                    {
                        _host.Children.Add(BuildRoomRow(room));
                        if (_expanded.Contains(room.Id)) AddMemberRows(room);
                    }
                }

                AddSection("Available", visible.Count(c => c.Status == PresenceStatus.Online));
                AddRows(visible.Where(c => c.Status == PresenceStatus.Online));

                AddSection("Busy", visible.Count(c => c.Status == PresenceStatus.Busy));
                AddRows(visible.Where(c => c.Status == PresenceStatus.Busy));

                AddSection("Away", visible.Count(c => c.Status == PresenceStatus.Away));
                AddRows(visible.Where(c => c.Status == PresenceStatus.Away));

                AddSection("Offline", visible.Count(c => (c.Status != PresenceStatus.Online &&
                                                          c.Status != PresenceStatus.Busy &&
                                                          c.Status != PresenceStatus.Away)));
                AddRows(visible.Where(c => c.Status != PresenceStatus.Online &&
                                           c.Status != PresenceStatus.Busy &&
                                           c.Status != PresenceStatus.Away));

                if (visible.Count == 0 && rooms.Count == 0)
                {
                    AddHint("No contacts or groups yet.", 12);
                    AddHint("Use the add-contact button to invite someone.", 30);
                }
            }
            else
            {
                AddSection("Search results", visible.Count + rooms.Count);
                foreach (var room in rooms) _host.Children.Add(BuildRoomRow(room));
                AddRows(visible);
                if (visible.Count == 0 && rooms.Count == 0) AddHint("No matches were found.", 12);
            }
        }

        /// <summary>
        /// The client's GDI+ text path has no colour-emoji fallback, so characters
        /// outside the BMP render as empty boxes. Drop them from labels instead.
        /// </summary>
        private static string Displayable(string text)
        {
            if (string.IsNullOrEmpty(text)) return text;
            var builder = new System.Text.StringBuilder(text.Length);
            for (var i = 0; i < text.Length; i++)
            {
                var c = text[i];
                if (char.IsHighSurrogate(c) && i + 1 < text.Length && char.IsLowSurrogate(text[i + 1]))
                {
                    i++;
                    continue;
                }
                builder.Append(c);
            }
            return builder.ToString().TrimEnd();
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

        private void AddSection(string title, int count, string icon = null)
        {
            if (count >= 0) title = title + " (" + count + ")";
            var row = new Grid { Height = 18, Margin = new Thickness(0, 5, 0, 0) };

            if (icon != null)
            {
                row.Children.Add(new System.Windows.Controls.Image
                {
                    Source = HearthLiveMessenger.App.Rendering.AppImages.Load(icon),
                    Width = 16,
                    Height = 16,
                    Margin = new Thickness(8, 0, 0, 0),
                    HorizontalAlignment = HorizontalAlignment.Left,
                    VerticalAlignment = VerticalAlignment.Center,
                });
            }

            row.Children.Add(new GdiText
            {
                Text = title,
                FontSize = 12,
                Foreground = SectionColor,
                Background = Colors.White,
                Margin = new Thickness(icon == null ? 30 : 27, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });
            _host.Children.Add(row);
        }

        private void AddHint(string text, double top, double left = 40)
        {
            var hint = new GdiText
            {
                Text = text,
                FontSize = 10.67,
                Foreground = Color.FromRgb(0x6D, 0x6D, 0x6D),
                Background = Colors.White,
                Margin = new Thickness(left, top, 10, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
            };
            _host.Children.Add(hint);
        }

        private void AddRows(IEnumerable<Contact> contacts)
        {
            foreach (var contact in contacts) _host.Children.Add(BuildRow(contact));
        }

        private FrameworkElement BuildRoomRow(Room room)
        {
            var selected = room.Id == _selectedId;

            var row = new Grid
            {
                Height = 20,
                Background = selected
                    ? (Brush)new LinearGradientBrush(
                        Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90)
                    : Brushes.Transparent,
                Cursor = Cursors.Hand,
            };

            if (selected)
            {
                row.Children.Add(new Border
                {
                    BorderBrush = new SolidColorBrush(SelectionBorder),
                    BorderThickness = new Thickness(1),
                });
            }

            // Collapsed-group chevron, as in the client.
            var chevron = new System.Windows.Shapes.Path
            {
                Data = Geometry.Parse("M 0,0 L 4,3.5 L 0,7 Z"),
                Fill = new SolidColorBrush(Color.FromRgb(0x4A, 0x6A, 0x86)),
                Margin = new Thickness(10, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            };
            row.Children.Add(chevron);

            row.Children.Add(new System.Windows.Controls.Image
            {
                Source = HearthLiveMessenger.App.Rendering.AppImages.Load("Assets/glyph-group2.png"),
                Width = 16,
                Height = 16,
                Margin = new Thickness(16, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });

            int unread;
            _unread.TryGetValue(room.Id, out unread);
            var label = string.IsNullOrWhiteSpace(room.Name) ? "Group conversation" : Displayable(room.Name);
            if (unread > 0) label += " (" + unread + ")";

            row.Children.Add(new GdiText
            {
                Text = label,
                FontSize = 12,
                Foreground = unread > 0 ? SectionColor : NameColor,
                Background = Colors.White,
                Margin = new Thickness(34, 0, 4, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });

            chevron.Cursor = Cursors.Hand;
            chevron.MouseLeftButtonDown += (s, e) =>
            {
                if (!_expanded.Remove(room.Id)) _expanded.Add(room.Id);
                Render();
                e.Handled = true;
            };

            if (_expanded.Contains(room.Id))
            {
                chevron.RenderTransform = new RotateTransform(90);
                chevron.RenderTransformOrigin = new Point(0.5, 0.5);
            }

            row.MouseLeftButtonDown += (s, e) =>
            {
                _selectedId = room.Id;
                Render();
                if (e.ClickCount >= 2) RoomActivated?.Invoke(room);
            };
            row.MouseRightButtonUp += (s, e) =>
            {
                e.Handled = true;
                RoomMenuRequested?.Invoke(room, row);
            };

            return row;
        }

        /// <summary>Members of an expanded group, like the client's contacts inside a group.</summary>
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
                var row = new Grid { Height = 20 };

                var memberStatus = string.IsNullOrEmpty(member.Status) ? PresenceStatus.Offline : member.Status;
                row.Children.Add(new System.Windows.Controls.Image
                {
                    Source = HearthLiveMessenger.App.Rendering.AppImages.Load("Assets/" + PresenceFile(memberStatus)),
                    Width = 12,
                    Height = 12,
                    Margin = new Thickness(34, 0, 0, 0),
                    HorizontalAlignment = HorizontalAlignment.Left,
                    VerticalAlignment = VerticalAlignment.Center,
                });

                row.Children.Add(new GdiText
                {
                    Text = string.IsNullOrWhiteSpace(member.DisplayName)
                        ? Displayable(member.Username)
                        : Displayable(member.DisplayName),
                    FontSize = 12,
                    Foreground = NameColor,
                    Background = Colors.White,
                    Margin = new Thickness(50, 0, 4, 0),
                    HorizontalAlignment = HorizontalAlignment.Left,
                    VerticalAlignment = VerticalAlignment.Center,
                });

                _host.Children.Add(row);
            }
        }

        private FrameworkElement BuildRow(Contact contact)
        {
            var selected = contact.User.Id == _selectedId;

            var row = new Grid
            {
                Height = 20,
                Background = selected
                    ? (Brush)new LinearGradientBrush(
                        Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xD6, 0xF0, 0xFD), 90)
                    : Brushes.Transparent,
                Cursor = Cursors.Hand,
            };

            if (selected)
            {
                row.Children.Add(new Border
                {
                    BorderBrush = new SolidColorBrush(SelectionBorder),
                    BorderThickness = new Thickness(1),
                    Margin = new Thickness(0, 0, 0, 0),
                });
            }

            row.Children.Add(new System.Windows.Controls.Image
            {
                Source = HearthLiveMessenger.App.Rendering.AppImages.Load("Assets/" + PresenceFile(contact.Status)),
                Width = 12,
                Height = 12,
                Margin = new Thickness(20, 0, 0, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });

            int contactUnread;
            _unread.TryGetValue(contact.User.Id, out contactUnread);
            var contactLabel = string.IsNullOrWhiteSpace(contact.User.DisplayName)
                ? Displayable(contact.User.Username)
                : Displayable(contact.User.DisplayName);
            if (contactUnread > 0) contactLabel += " (" + contactUnread + ")";

            row.Children.Add(new GdiText
            {
                Text = contactLabel,
                FontSize = 12,
                Foreground = contactUnread > 0 ? SectionColor : NameColor,
                Background = Colors.White,
                Margin = new Thickness(36, 0, 4, 0),
                HorizontalAlignment = HorizontalAlignment.Left,
                VerticalAlignment = VerticalAlignment.Center,
            });

            row.MouseLeftButtonDown += (s, e) =>
            {
                _selectedId = contact.User.Id;
                Render();
                if (e.ClickCount >= 2) ContactActivated?.Invoke(contact);
            };
            row.MouseRightButtonUp += (s, e) =>
            {
                e.Handled = true;
                ContactMenuRequested?.Invoke(contact, row);
            };
            row.MouseEnter += (s, e) => row.Background = new LinearGradientBrush(
                Color.FromRgb(0xF7, 0xFC, 0xFE), Color.FromRgb(0xE3, 0xF5, 0xFE), 90);
            row.MouseLeave += (s, e) =>
            {
                if (contact.User.Id != _selectedId) row.Background = Brushes.Transparent;
            };

            return row;
        }

        internal sealed class Contact
        {
            public Contact(HearthUser user) { User = user; }

            public HearthUser User { get; set; }

            public string Status
            {
                get
                {
                    var status = User.Status;
                    if (status == PresenceStatus.Online || status == PresenceStatus.Busy ||
                        status == PresenceStatus.Away) return status;
                    return PresenceStatus.Offline;
                }
            }
        }
    }

    /// <summary>
    /// The client's 10 px presence square. Vector for now: the four bitmaps are
    /// 16x16 cells in the status-menu capture and will replace this once the menu
    /// itself is rebuilt; colours are sampled from that capture.
    /// </summary>
    internal sealed class PresenceBadge : FrameworkElement
    {
        public static readonly DependencyProperty StatusProperty = DependencyProperty.Register(
            nameof(Status), typeof(string), typeof(PresenceBadge),
            new FrameworkPropertyMetadata(PresenceStatus.Offline, FrameworkPropertyMetadataOptions.AffectsRender));

        public string Status
        {
            get { return (string)GetValue(StatusProperty); }
            set { SetValue(StatusProperty, value); }
        }

        protected override void OnRender(DrawingContext dc)
        {
            var w = ActualWidth;
            var h = ActualHeight;
            if (w <= 0 || h <= 0) return;

            Color core, edge;
            switch (Status)
            {
                case PresenceStatus.Online:
                    core = Color.FromRgb(0x5A, 0xD3, 0x2E); edge = Color.FromRgb(0x2E, 0x8F, 0x13); break;
                case PresenceStatus.Busy:
                    core = Color.FromRgb(0xE8, 0x57, 0x4E); edge = Color.FromRgb(0xA8, 0x2A, 0x22); break;
                case PresenceStatus.Away:
                    core = Color.FromRgb(0xF2, 0xA5, 0x4C); edge = Color.FromRgb(0xB5, 0x6B, 0x18); break;
                default:
                    core = Color.FromRgb(0xD5, 0xDF, 0xE8); edge = Color.FromRgb(0x8B, 0x9B, 0xAB); break;
            }

            var rect = new Rect(0.5, 0.5, w - 1, h - 1);
            dc.DrawRoundedRectangle(
                new LinearGradientBrush(core, Shade(core), 90), new Pen(new SolidColorBrush(edge), 1), rect, 1.5, 1.5);
        }

        private static Color Shade(Color c)
        {
            return Color.FromRgb((byte)(c.R * 0.82), (byte)(c.G * 0.82), (byte)(c.B * 0.82));
        }
    }
}
