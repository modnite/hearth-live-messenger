using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using System.Windows.Threading;
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Stickers and GIFs from the Hearth server, in a popup by the composer (the same picker as the Linux client). Stickers: a
    /// strip of shelves (recent, favourites, each installed pack, + for the pack list) over the shelf's grid; search looks through
    /// every installed sticker by emoji and words, then the server's sticker search. GIFs: the server's GIF search (trending when
    /// empty). Click sends; right-click favourites.
    /// </summary>
    internal sealed class StickerPicker : Border
    {
        // Hearth desktop tokens (DesktopA board).
        private static Brush Ink { get { return Hearth.HearthResources.Brush("Caption"); } }
        private static Brush Section { get { return Hearth.HearthResources.Brush("Section"); } }
        private static Brush Muted { get { return Hearth.HearthResources.Brush("TextSoft"); } }
        private static Brush Line { get { return Hearth.HearthResources.Brush("Line"); } }
        private static Brush Field { get { return Hearth.HearthResources.Brush("InputFill"); } }
        private static Brush FieldLine { get { return Hearth.HearthResources.Brush("InputLine"); } }
        private static Brush Hover { get { return Hearth.HearthResources.Brush("Glow"); } }
        private static Brush On { get { return Hearth.HearthResources.Brush("NavOn"); } }
        private static Brush OnInk { get { return Hearth.HearthResources.Brush("NavOnText"); } }
        private static readonly Brush Star = Hex("#f2b632");
        private static Brush GifBack { get { return Hearth.HearthResources.Brush("Wall"); } }

        private const string RecentShelf = "recent", FavouriteShelf = "favourites", PacksShelf = "packs";

        private readonly StickerService _stickers;
        private readonly Action<Sticker> _onSticker;
        private readonly Action<GifItem> _onGif;
        private readonly TextBox _search;
        private readonly TextBlock _searchHint;
        private readonly StackPanel _shelves;
        private readonly ScrollViewer _shelfScroll;
        private readonly ScrollViewer _body;
        private readonly Border _shelfBar;
        private readonly Border _packsButton;
        private readonly Border _stickerTab, _gifTab, _emojiTab;
        private readonly FrameworkElement _emoji;
        private readonly Border _searchBox;
        private bool _emojiShown;
        private bool _gifs;
        private string _shelf;
        private CancellationTokenSource _searchCts;
        private DispatcherTimer _debounce;

        /// <summary>The one drawer behind the emoji button: Emoji, GIFs and Stickers (as on Hearth Live Messenger for Android).</summary>
        public StickerPicker(StickerService stickers, Action<Sticker> onSticker, Action<GifItem> onGif, FrameworkElement emoji = null)
        {
            _emoji = emoji;
            _stickers = stickers;
            _onSticker = onSticker;
            _onGif = onGif;
            Width = 392;
            Height = 360;
            Background = Hearth.HearthResources.Brush("Menu");
            BorderBrush = Hearth.HearthResources.Brush("MenuLine");
            BorderThickness = new Thickness(1);
            CornerRadius = new CornerRadius(10);
            Margin = new Thickness(0, 0, 8, 8);
            Effect = new DropShadowEffect { BlurRadius = 14, ShadowDepth = 3, Opacity = 0.25, Direction = 270 };
            TextOptions.SetTextFormattingMode(this, TextFormattingMode.Display);

            _stickerTab = Tab("Stickers", () => ShowTab(false));
            _gifTab = Tab("GIFs", () => ShowTab(true));
            var tabs = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(10, 10, 10, 0) };
            _emojiTab = Tab("Emoji", ShowEmoji);
            if (_emoji != null) tabs.Children.Add(_emojiTab);
            tabs.Children.Add(_stickerTab);
            tabs.Children.Add(_gifTab);

            _search = new TextBox
            {
                Height = 32,
                Padding = new Thickness(12, 0, 12, 0),
                Background = Brushes.Transparent,
                BorderThickness = new Thickness(0),
                Foreground = Ink,
                FontSize = 13,
                VerticalContentAlignment = VerticalAlignment.Center,
            };
            _searchHint = new TextBlock
            {
                Foreground = Hex("#8fa4b3"),
                FontSize = 13,
                Margin = new Thickness(16, 0, 0, 0),
                VerticalAlignment = VerticalAlignment.Center,
                IsHitTestVisible = false,
            };
            var searchGrid = new Grid();
            searchGrid.Children.Add(_searchHint);
            searchGrid.Children.Add(_search);
            var searchBox = _searchBox = new Border
            {
                Margin = new Thickness(10, 8, 10, 6),
                CornerRadius = new CornerRadius(16),
                Background = Field,
                BorderBrush = FieldLine,
                BorderThickness = new Thickness(1),
                Child = searchGrid,
            };
            _search.TextChanged += (s, e) =>
            {
                _searchHint.Visibility = string.IsNullOrEmpty(_search.Text) ? Visibility.Visible : Visibility.Collapsed;
                QueueSearch();
            };

            _shelves = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(8, 0, 2, 0) };
            _packsButton = ShelfButton(PacksShelf, new TextBlock
            {
                Text = "+",
                FontSize = 20,
                Foreground = Section,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, -3, 0, 0),
            }, "Sticker packs");
            _packsButton.Margin = new Thickness(0, 2, 8, 3);
            _shelfScroll = new ScrollViewer
            {
                // The wheel scrolls the strip sideways; no bar takes room from it.
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
                VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
                Content = _shelves,
            };
            _shelfScroll.PreviewMouseWheel += (s, e) =>
            {
                _shelfScroll.ScrollToHorizontalOffset(Math.Max(0, _shelfScroll.HorizontalOffset - e.Delta / 2.5));
                e.Handled = true;
            };
            var strip = new DockPanel();
            DockPanel.SetDock(_packsButton, Dock.Right);
            strip.Children.Add(_packsButton);
            strip.Children.Add(_shelfScroll);
            _shelfBar = new Border { BorderBrush = Line, BorderThickness = new Thickness(0, 0, 0, 1), Child = strip };

            _body = new ScrollViewer
            {
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                Padding = new Thickness(6, 4, 4, 4),
                // Clear of the rounded corner, which would cut the scroll bar's end.
                Margin = new Thickness(0, 0, 3, 7),
            };

            var dock = new DockPanel();
            DockPanel.SetDock(tabs, Dock.Top);
            DockPanel.SetDock(searchBox, Dock.Top);
            DockPanel.SetDock(_shelfBar, Dock.Top);
            dock.Children.Add(tabs);
            dock.Children.Add(searchBox);
            dock.Children.Add(_shelfBar);
            dock.Children.Add(_body);
            // Round the inside too, so the grid does not poke out of the corners.
            Child = new Border { CornerRadius = new CornerRadius(9), Background = Hearth.HearthResources.Brush("Menu"), Child = dock, ClipToBounds = true };

            _stickers.Changed += OnChanged;
            Unloaded += (s, e) => _stickers.Changed -= OnChanged;
            if (_emoji != null) ShowEmoji(); else ShowTab(false);
            if (!_stickers.Loaded) _ = _stickers.RefreshAsync();
        }

        /// <summary>Opens the picker above anchor; it closes when a sticker or GIF is chosen, on Esc, or on a click elsewhere.</summary>
        public static Popup Show(UIElement anchor, StickerService stickers, Action<Sticker> onSticker, Action<GifItem> onGif)
        {
            var popup = new Popup
            {
                PlacementTarget = anchor,
                Placement = PlacementMode.Top,
                StaysOpen = true,
                AllowsTransparency = true,
                HorizontalOffset = -60,
                VerticalOffset = -4,
            };
            popup.Child = new StickerPicker(stickers,
                s => { popup.IsOpen = false; onSticker(s); },
                g => { popup.IsOpen = false; onGif(g); });
            popup.KeyDown += (s, e) =>
            {
                if (e.Key == Key.Escape) popup.IsOpen = false;
            };
            popup.IsOpen = true;
            return popup;
        }

        private static Brush Hex(string hex)
        {
            var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex));
            brush.Freeze();
            return brush;
        }

        private void OnChanged()
        {
            Dispatcher.BeginInvoke(new Action(() =>
            {
                if (_gifs || _emojiShown) return;
                BuildShelves();
                if (string.IsNullOrWhiteSpace(_search.Text)) ShowShelf(_shelf);
            }));
        }

        // ---------------------------------------------------------------- tabs and shelves

        private Border Tab(string label, Action onClick)
        {
            var tab = new Border
            {
                CornerRadius = new CornerRadius(12),
                Padding = new Thickness(14, 3, 14, 4),
                Margin = new Thickness(0, 0, 4, 0),
                Cursor = Cursors.Hand,
                Child = new TextBlock { Text = label, FontSize = 12.5, FontWeight = FontWeights.SemiBold },
            };
            tab.MouseLeftButtonUp += (s, e) => onClick();
            return tab;
        }

        private void ShowEmoji()
        {
            _emojiShown = true;
            _gifs = false;
            foreach (var pair in new[] { Tuple.Create(_stickerTab, false), Tuple.Create(_gifTab, false), Tuple.Create(_emojiTab, true) })
            {
                pair.Item1.Background = pair.Item2 ? On : Brushes.Transparent;
                ((TextBlock)pair.Item1.Child).Foreground = pair.Item2 ? OnInk : Section;
            }
            _searchBox.Visibility = Visibility.Collapsed;
            _shelfBar.Visibility = Visibility.Collapsed;
            _body.Content = _emoji;
        }

        private void ShowTab(bool gifs)
        {
            _emojiShown = false;
            _searchBox.Visibility = Visibility.Visible;
            _gifs = gifs;
            foreach (var pair in new[] { Tuple.Create(_stickerTab, !gifs), Tuple.Create(_gifTab, gifs), Tuple.Create(_emojiTab, false) })
            {
                pair.Item1.Background = pair.Item2 ? On : Brushes.Transparent;
                ((TextBlock)pair.Item1.Child).Foreground = pair.Item2 ? OnInk : Section;
            }
            _search.Text = string.Empty;
            _shelfBar.Visibility = gifs ? Visibility.Collapsed : Visibility.Visible;
            var label = _stickers.Gifs == null ? "GIFs" : _stickers.Gifs.Label;
            _searchHint.Text = gifs ? "Search " + label : "Search stickers";
            if (gifs)
            {
                _ = SearchGifsAsync("gif", string.Empty, null);
            }
            else
            {
                BuildShelves();
                ShowShelf(_shelf ?? (_stickers.State.Recents.Count > 0 ? RecentShelf : FirstPackId()));
            }
        }

        private string FirstPackId()
        {
            var first = _stickers.State.Packs.FirstOrDefault();
            return first == null ? FavouriteShelf : first.Id;
        }

        private void BuildShelves()
        {
            _shelves.Children.Clear();
            var state = _stickers.State;
            _shelves.Children.Add(ShelfButton(RecentShelf, ClockIcon(), "Recent"));
            _shelves.Children.Add(ShelfButton(FavouriteShelf, StarIcon(), "Favourites"));
            foreach (var pack in state.Packs)
            {
                var cover = new AnimatedPicture { Width = 28, Height = 28 };
                if (pack.Cover != null) _ = LoadAsync(cover, pack.Cover.Thumb);
                _shelves.Children.Add(ShelfButton(pack.Id, cover, pack.Title));
            }
        }

        private Border ShelfButton(string id, UIElement icon, string tip)
        {
            var button = new Border
            {
                Width = 38,
                Height = 38,
                Margin = new Thickness(0, 2, 2, 3),
                CornerRadius = new CornerRadius(8),
                Background = id == _shelf ? On : Brushes.Transparent,
                Cursor = Cursors.Hand,
                Child = icon,
                Tag = id,
                ToolTip = tip,
            };
            button.MouseEnter += (s, e) => { if (_shelf != id) button.Background = Hover; };
            button.MouseLeave += (s, e) => button.Background = _shelf == id ? On : Brushes.Transparent;
            button.MouseLeftButtonUp += (s, e) =>
            {
                _search.Text = string.Empty;
                ShowShelf(id);
            };
            return button;
        }

        private void ShowShelf(string id)
        {
            _shelf = id;
            foreach (var child in _shelves.Children.OfType<Border>().Concat(new[] { _packsButton }))
                child.Background = Equals(child.Tag, id) ? On : Brushes.Transparent;

            var state = _stickers.State;
            var list = new StackPanel();
            if (!_stickers.Supported)
            {
                list.Children.Add(Note("This server has no sticker packs."));
            }
            else if (id == PacksShelf)
            {
                _ = ShowPacksAsync(list);
            }
            else if (id == RecentShelf)
            {
                list.Children.Add(Heading("Recent"));
                list.Children.Add(Grid(state.Recents));
            }
            else if (id == FavouriteShelf)
            {
                list.Children.Add(Heading("Favourites"));
                list.Children.Add(Grid(state.Favourites.Concat(state.Mine.Where(m => state.Favourites.All(f => f.Id != m.Id)))));
            }
            else
            {
                var pack = state.Packs.FirstOrDefault(p => p.Id == id);
                if (pack != null)
                {
                    list.Children.Add(Heading(pack.Title));
                    list.Children.Add(Grid(pack.Stickers ?? new List<Sticker>()));
                }
            }
            _body.Content = list;
            _body.ScrollToTop();
        }

        // ---------------------------------------------------------------- the pack list

        private async Task ShowPacksAsync(StackPanel list)
        {
            List<StickerPack> all;
            try
            {
                all = await _stickers.Api.GetStickerPacksAsync().ConfigureAwait(true);
            }
            catch (Exception ex)
            {
                list.Children.Add(Note(ex.Message));
                return;
            }
            if (_shelf != PacksShelf) return;
            var mine = _stickers.State.Packs;
            list.Children.Clear();
            list.Children.Add(Heading("Your packs"));
            for (var i = 0; i < mine.Count; i++) list.Children.Add(PackRow(mine[i], true, i, mine.Count));
            var more = all.Where(p => mine.All(m => m.Id != p.Id)).ToList();
            if (more.Count > 0)
            {
                list.Children.Add(Heading("More packs"));
                foreach (var pack in more) list.Children.Add(PackRow(pack, false, 0, 0));
            }
        }

        private UIElement PackRow(StickerPack pack, bool installed, int index, int count)
        {
            var cover = new AnimatedPicture { Width = 36, Height = 36, VerticalAlignment = VerticalAlignment.Center };
            if (pack.Cover != null) _ = LoadAsync(cover, pack.Cover.Thumb);
            var title = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(10, 0, 6, 0) };
            title.Children.Add(new TextBlock { Text = pack.Title, FontSize = 13, Foreground = Ink, TextTrimming = TextTrimming.CharacterEllipsis });
            title.Children.Add(new TextBlock { Text = pack.Credit, FontSize = 11, Foreground = Muted, TextTrimming = TextTrimming.CharacterEllipsis });

            var actions = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            if (installed)
            {
                actions.Children.Add(SmallButton("▲", index > 0, () => _ = Do(() => _stickers.MoveAsync(pack.Id, -1))));
                actions.Children.Add(SmallButton("▼", index < count - 1, () => _ = Do(() => _stickers.MoveAsync(pack.Id, 1))));
                actions.Children.Add(Pill("Remove", false, () => _ = Do(() => _stickers.SetInstalledAsync(pack.Id, false))));
            }
            else
            {
                actions.Children.Add(Pill("Add", true, () => _ = Do(() => _stickers.SetInstalledAsync(pack.Id, true))));
            }

            var row = new DockPanel { Margin = new Thickness(8, 3, 8, 3), Height = 44, LastChildFill = true };
            DockPanel.SetDock(cover, Dock.Left);
            DockPanel.SetDock(actions, Dock.Right);
            row.Children.Add(cover);
            row.Children.Add(actions);
            row.Children.Add(title);
            return row;
        }

        private async Task Do(Func<Task> action)
        {
            try { await action().ConfigureAwait(true); }
            catch (Exception) { /* the refresh shows what the server has */ }
            if (_shelf == PacksShelf) ShowShelf(PacksShelf);
        }

        private static UIElement SmallButton(string glyph, bool enabled, Action onClick)
        {
            var b = new Border
            {
                Width = 24,
                Height = 24,
                Margin = new Thickness(0, 0, 4, 0),
                CornerRadius = new CornerRadius(12),
                Background = Brushes.Transparent,
                Opacity = enabled ? 1 : 0.3,
                Cursor = enabled ? Cursors.Hand : Cursors.Arrow,
                Child = new TextBlock { Text = glyph, FontSize = 10, Foreground = Section, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center },
            };
            if (enabled)
            {
                b.MouseEnter += (s, e) => b.Background = Hover;
                b.MouseLeave += (s, e) => b.Background = Brushes.Transparent;
                b.MouseLeftButtonUp += (s, e) => onClick();
            }
            return b;
        }

        private static UIElement Pill(string label, bool primary, Action onClick)
        {
            var b = new Border
            {
                CornerRadius = new CornerRadius(12),
                Padding = new Thickness(12, 3, 12, 4),
                Background = primary ? new LinearGradientBrush(
                    (Color)ColorConverter.ConvertFromString("#49a9d6"), (Color)ColorConverter.ConvertFromString("#2f93c4"), 90) : (Brush)Brushes.White,
                BorderBrush = primary ? Hex("#2f93c4") : FieldLine,
                BorderThickness = new Thickness(1),
                Cursor = Cursors.Hand,
                Child = new TextBlock { Text = label, FontSize = 12, FontWeight = FontWeights.SemiBold, Foreground = primary ? Brushes.White : Section },
            };
            b.MouseLeftButtonUp += (s, e) => onClick();
            return b;
        }

        // ---------------------------------------------------------------- grids

        private UIElement Grid(IEnumerable<Sticker> stickers)
        {
            var wrap = new WrapPanel { Orientation = Orientation.Horizontal };
            foreach (var sticker in stickers) wrap.Children.Add(StickerCell(sticker));
            return wrap;
        }

        private UIElement StickerCell(Sticker sticker)
        {
            var picture = new AnimatedPicture { Width = 56, Height = 56 };
            _ = LoadAsync(picture, sticker.Thumb);
            var cell = new Border
            {
                Width = 69,
                Height = 69,
                Margin = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                Background = Brushes.Transparent,
                Cursor = Cursors.Hand,
                Child = picture,
            };
            if (!string.IsNullOrEmpty(sticker.Emoji)) cell.ToolTip = sticker.Emoji;
            cell.MouseEnter += (s, e) => cell.Background = Hover;
            cell.MouseLeave += (s, e) => cell.Background = Brushes.Transparent;
            cell.MouseLeftButtonUp += (s, e) => _onSticker(sticker);
            var favourite = new MenuItem();
            favourite.Click += (s, e) => _ = _stickers.ToggleFavouriteAsync(sticker);
            cell.ContextMenu = new ContextMenu();
            cell.ContextMenu.Items.Add(favourite);
            cell.ContextMenuOpening += (s, e) =>
                favourite.Header = _stickers.IsFavourite(sticker.Id) ? "Remove from favourites" : "Add to favourites";
            return cell;
        }

        private Border GifCell(GifItem gif, bool sticker)
        {
            var preview = gif.Preview ?? gif.Full;
            var width = sticker ? 69.0 : 116.0;
            var height = sticker ? 69.0 : (preview != null && preview.Width > 0 ? Math.Min(160, Math.Max(60, width * preview.Height / preview.Width)) : 90);
            var picture = new AnimatedPicture { Width = width - 6, Height = height - 6, Stretch = sticker ? Stretch.Uniform : Stretch.UniformToFill };
            _ = LoadAsync(picture, preview == null ? null : preview.Url);
            var cell = new Border
            {
                Width = width,
                Height = height,
                Margin = new Thickness(1),
                CornerRadius = new CornerRadius(8),
                ClipToBounds = true,
                Background = sticker ? Brushes.Transparent : GifBack,
                Cursor = Cursors.Hand,
                Child = picture,
            };
            if (!string.IsNullOrEmpty(gif.Title)) cell.ToolTip = gif.Title;
            cell.MouseEnter += (s, e) => cell.Opacity = 0.85;
            cell.MouseLeave += (s, e) => cell.Opacity = 1;
            cell.MouseLeftButtonUp += (s, e) => _onGif(gif);
            return cell;
        }

        private static UIElement Heading(string text)
        {
            var block = new TextBlock
            {
                Text = (text ?? string.Empty).ToUpperInvariant(),
                FontSize = 11,
                FontWeight = FontWeights.SemiBold,
                Foreground = Section,
                Margin = new Thickness(6, 8, 6, 4),
            };
            return block;
        }

        private static UIElement Note(string text)
        {
            return new TextBlock { Text = text, FontSize = 12, Foreground = Muted, Margin = new Thickness(8, 12, 8, 12), TextWrapping = TextWrapping.Wrap };
        }

        private async Task LoadAsync(AnimatedPicture picture, string url)
        {
            try
            {
                var bytes = await _stickers.PictureAsync(url).ConfigureAwait(true);
                if (!await picture.SetBytesAsync(bytes).ConfigureAwait(true)) picture.Visibility = Visibility.Hidden;
            }
            catch (Exception)
            {
                picture.Visibility = Visibility.Hidden;
            }
        }

        // ---------------------------------------------------------------- search

        private void QueueSearch()
        {
            if (_debounce == null)
            {
                _debounce = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(350) };
                _debounce.Tick += (s, e) =>
                {
                    _debounce.Stop();
                    RunSearch();
                };
            }
            _debounce.Stop();
            _debounce.Start();
        }

        private void RunSearch()
        {
            var query = (_search.Text ?? string.Empty).Trim();
            if (_gifs)
            {
                _ = SearchGifsAsync("gif", query, null);
                return;
            }
            if (query.Length == 0)
            {
                ShowShelf(_shelf);
                return;
            }
            var state = _stickers.State;
            var local = state.Packs.SelectMany(p => p.Stickers ?? new List<Sticker>())
                .Concat(state.Mine)
                .Where(s => s.Matches(query))
                .GroupBy(s => s.Id).Select(g => g.First())
                .Take(60).ToList();
            var list = new StackPanel();
            if (local.Count > 0)
            {
                list.Children.Add(Heading("Your stickers"));
                list.Children.Add(Grid(local));
            }
            var web = new StackPanel();
            list.Children.Add(web);
            _body.Content = list;
            _body.ScrollToTop();
            if (_stickers.Gifs != null && _stickers.Gifs.Enabled) _ = SearchGifsAsync("sticker", query, web);
        }

        /// <summary>Fills target (or the whole body) with the server's GIF or sticker search for query.</summary>
        private async Task SearchGifsAsync(string kind, string query, StackPanel target)
        {
            if (_searchCts != null) _searchCts.Cancel();
            var cts = _searchCts = new CancellationTokenSource();
            var list = target ?? new StackPanel();
            if (target == null)
            {
                _body.Content = list;
                _body.ScrollToTop();
            }
            GifPage page;
            try
            {
                page = await _stickers.Api.SearchGifsAsync(kind, query, 1, cts.Token).ConfigureAwait(true);
            }
            catch (OperationCanceledException)
            {
                return;
            }
            catch (HearthException ex) when ((int)ex.StatusCode == 503 || (int)ex.StatusCode == 404)
            {
                if (target == null) list.Children.Add(Note("GIF search is off on this server."));
                return;
            }
            catch (Exception ex)
            {
                if (target == null) list.Children.Add(Note(ex.Message));
                return;
            }
            if (cts.IsCancellationRequested) return;
            if (page.Items.Count == 0)
            {
                if (target == null) list.Children.Add(Note("Nothing found."));
                return;
            }
            if (target != null) list.Children.Add(Heading(_stickers.Gifs != null && _stickers.Gifs.Provider == "klipy" ? "KLIPY" : "Web"));
            if (kind == "sticker")
            {
                var wrap = new WrapPanel();
                foreach (var item in page.Items) wrap.Children.Add(GifCell(item, true));
                list.Children.Add(wrap);
            }
            else
            {
                // Three columns, each filled to the shortest, so GIFs of every shape sit close.
                var columns = new[] { new StackPanel(), new StackPanel(), new StackPanel() };
                var heights = new double[3];
                foreach (var item in page.Items)
                {
                    var cell = GifCell(item, false);
                    var c = Array.IndexOf(heights, heights.Min());
                    columns[c].Children.Add(cell);
                    heights[c] += cell.Height + 2;
                }
                var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
                foreach (var column in columns) row.Children.Add(column);
                list.Children.Add(row);
            }
        }

        // ---------------------------------------------------------------- icons

        private static UIElement StarIcon()
        {
            return new Path
            {
                Data = Geometry.Parse("M10,1 L12.6,7 L19,7.3 L14,11.4 L15.7,17.7 L10,14.2 L4.3,17.7 L6,11.4 L1,7.3 L7.4,7 Z"),
                Fill = Star,
                Width = 20,
                Height = 20,
                Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }

        private static UIElement ClockIcon()
        {
            return new Path
            {
                Data = Geometry.Parse("M10,1.5 A8.5,8.5 0 1 1 9.99,1.5 Z M10,5 L10,10 L13.5,12"),
                Stroke = Section,
                StrokeThickness = 1.8,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                Width = 20,
                Height = 20,
                Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }
    }
}
