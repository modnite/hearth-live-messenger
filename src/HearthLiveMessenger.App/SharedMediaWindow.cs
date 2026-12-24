using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using HearthLiveMessenger.App.Hearth;
using HearthLiveMessenger.App.Infrastructure;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>Everything shared in one chat: photos as a tile wall, files as a list. Matches Hearth Live Messenger for Android's Shared screen.</summary>
    public sealed class SharedMediaWindow : Window
    {
        private readonly HearthAccount _account;
        private readonly Room _room;
        private readonly Func<Attachment, Task> _open;
        private readonly WrapPanel _photos = new WrapPanel { Margin = new Thickness(12, 4, 12, 12) };
        private readonly HStack _files = new HStack { Margin = new Thickness(12, 4, 12, 12), Spacing = 2 };
        private readonly ScrollViewer _scroll = new ScrollViewer();
        private readonly TextBlock _empty;
        private readonly Button _photosTab;
        private readonly Button _filesTab;
        private List<MediaItem> _items = new List<MediaItem>();
        private bool _showFiles;

        public SharedMediaWindow(HearthAccount account, Room room, string title, Func<Attachment, Task> open)
        {
            _account = account;
            _room = room;
            _open = open;
            Title = "Shared · " + title;
            Width = 460;
            Height = 520;
            MinWidth = 340;
            MinHeight = 300;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            Style = HearthParts.S("Window");
            KeyDown += (s, e) => { if (e.Key == Key.Escape) Close(); };

            var band = new Border { Style = HearthParts.S("SkyStyle"), Padding = new Thickness(16, 12, 16, 12) };
            var head = new DockPanel();
            head.Children.Add(HearthParts.Text("Shared", 19));
            var tabs = new HStack { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Right };
            _photosTab = HearthParts.Pill("Photos", () => ShowTab(false));
            _filesTab = HearthParts.Pill("Files", () => ShowTab(true));
            tabs.Children.Add(_photosTab);
            tabs.Children.Add(_filesTab);
            DockPanel.SetDock(tabs, Dock.Right);
            head.Children.Insert(0, tabs);
            band.Child = head;

            _empty = HearthParts.Text("Nothing shared yet", 12.5, "TextSoft");
            _empty.HorizontalAlignment = HorizontalAlignment.Center;
            _empty.Margin = new Thickness(0, 40, 0, 0);
            _empty.Visibility = (false) ? Visibility.Visible : Visibility.Collapsed;

            var body = new StackPanel();
            body.Children.Add(_empty);
            body.Children.Add(_photos);
            body.Children.Add(_files);
            _scroll.Content = body;

            var root = new DockPanel();
            DockPanel.SetDock(band, Dock.Top);
            root.Children.Add(band);
            root.Children.Add(_scroll);
            root.Res(Panel.BackgroundProperty, "Wall");
            Content = root;

            Loaded += async (s, e) => await LoadAsync();
            ShowTab(false);
        }

        private async Task LoadAsync()
        {
            try
            {
                _items = await _account.Session.Api.GetMediaAsync(_room.Id, null, 120) ?? new List<MediaItem>();
            }
            catch (Exception)
            {
                _items = new List<MediaItem>();
            }
            ShowTab(_showFiles);
        }

        private static bool IsPicture(Attachment a)
        {
            var mime = a.RealMime ?? a.Mime ?? string.Empty;
            return mime.StartsWith("image/", StringComparison.OrdinalIgnoreCase);
        }

        private void ShowTab(bool files)
        {
            _showFiles = files;
            HearthParts.SetPrimary(_photosTab, !files);
            HearthParts.SetPrimary(_filesTab, files);
            _photos.Children.Clear();
            _files.Children.Clear();
            var list = _items.Where(i => IsPicture(i) != files).ToList();
            _empty.Visibility = (list.Count == 0) ? Visibility.Visible : Visibility.Collapsed;
            _empty.Text = files ? "No files yet" : "No photos yet";
            foreach (var item in list)
            {
                if (files) _files.Children.Add(FileRow(item));
                else _photos.Children.Add(PhotoTile(item));
            }
        }

        private FrameworkElement PhotoTile(MediaItem item)
        {
            var image = new Image { Stretch = Stretch.UniformToFill };
            var tile = new Border
            {
                Width = 102,
                Height = 102,
                Margin = new Thickness(3),
                CornerRadius = new CornerRadius(8),
                ClipToBounds = true,
                Cursor = Cursors.Hand,
                Child = image,
            };
            tile.Res(Border.BackgroundProperty, "InputFill");
            tile.MouseLeftButtonUp += (s, e) => { _ = _open(item); };
            _ = LoadThumbAsync(item, image);
            return tile;
        }

        private async Task LoadThumbAsync(Attachment item, Image target)
        {
            try
            {
                var bytes = await _account.Session.DownloadAttachmentAsync(_room.Id, item);
                if (bytes == null || bytes.Length == 0) return;
                var image = new BitmapImage();
                using (var stream = new MemoryStream(bytes))
                {
                    image.BeginInit();
                    image.CacheOption = BitmapCacheOption.OnLoad;
                    image.DecodePixelWidth = 204;
                    image.StreamSource = stream;
                    image.EndInit();
                }
                image.Freeze();
                target.Source = image;
            }
            catch (Exception)
            {
            }
        }

        private FrameworkElement FileRow(MediaItem item)
        {
            var row = new Border { Style = HearthParts.S("Row"), Padding = new Thickness(10, 7, 10, 7), Cursor = Cursors.Hand };
            var line = new DockPanel();
            var when = DateTimeOffset.FromUnixTimeMilliseconds(item.CreatedAt).ToLocalTime().ToString("d MMM");
            var right = HearthParts.Text(ConversationWindow.FormatSize(item.Size) + " · " + when, 11.5, "TextSoft");
            DockPanel.SetDock(right, Dock.Right);
            line.Children.Add(right);
            line.Children.Add(HearthParts.Text(item.Filename ?? item.Id));
            row.Child = line;
            row.MouseLeftButtonUp += (s, e) => { _ = _open(item); };
            return row;
        }
    }
}
