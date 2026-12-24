using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using HearthLiveMessenger.App.Rendering;
using HearthLiveMessenger.Core;

namespace HearthLiveMessenger.App
{
    /// <summary>
    /// Stickers and GIFs from the Hearth server, in a popup by the composer. Stickers: a strip of shelves (recent, favourites, each
    /// installed pack, + for the pack list) over the shelf's grid; search looks through every installed sticker by emoji and words,
    /// then the server's sticker search. GIFs: the server's GIF search (trending when empty). Click sends; right-click favourites.
    /// </summary>
    internal sealed class StickerPicker : Border
    {
        // Hearth desktop tokens (DesktopA board).
        private static IBrush Ink => Hearth.HearthResources.Brush("Caption");
        private static IBrush Section => Hearth.HearthResources.Brush("Section");
        private static IBrush Muted => Hearth.HearthResources.Brush("TextSoft");
        private static IBrush Line => Hearth.HearthResources.Brush("Line");
        private static IBrush Field => Hearth.HearthResources.Brush("InputFill");
        private static IBrush FieldLine => Hearth.HearthResources.Brush("InputLine");
        private static IBrush Hover => Hearth.HearthResources.Brush("Glow");
        private static IBrush On => Hearth.HearthResources.Brush("NavOn");
        private static IBrush OnInk => Hearth.HearthResources.Brush("NavOnText");
        private static readonly IBrush Star = new SolidColorBrush(Color.Parse("#f2b632"));

        private const string RecentShelf = "recent", FavouriteShelf = "favourites", PacksShelf = "packs";

        private readonly StickerService _stickers;
        private readonly Action<Sticker> _onSticker;
        private readonly Action<GifItem> _onGif;
        private readonly TextBox _search;
        private readonly StackPanel _shelves;
        private readonly ScrollViewer _body;
        private readonly Border _shelfBar;
        private readonly Border _packsButton;
        private readonly Border _stickerTab, _gifTab, _emojiTab;
        private readonly Control _emoji;
        private bool _gifs;
        private bool _emojiShown;
        private string _shelf;
        private CancellationTokenSource _searchCts;
        private DispatcherTimer _debounce;
        private List<StickerPack> _allPacks;

        /// <summary>The one drawer behind the emoji button: Emoji, GIFs and Stickers (as on Hearth Live Messenger for Android).</summary>
        public StickerPicker(StickerService stickers, Action<Sticker> onSticker, Action<GifItem> onGif, Control emoji = null)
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
            BoxShadow = BoxShadows.Parse("0 4 14 0 #40000000");
            ClipToBounds = true;

            _emojiTab = Tab("Emoji", ShowEmoji);
            _stickerTab = Tab("Stickers", () => ShowTab(false));
            _gifTab = Tab("GIFs", () => ShowTab(true));
            var tabs = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Margin = new Thickness(10, 10, 10, 0) };
            if (_emoji != null) tabs.Children.Add(_emojiTab);
            tabs.Children.Add(_gifTab);
            tabs.Children.Add(_stickerTab);

            _search = new TextBox
            {
                Margin = new Thickness(10, 8, 10, 6),
                Height = 32,
                Padding = new Thickness(14, 6),
                CornerRadius = new CornerRadius(16),
                Background = Field,
                BorderBrush = FieldLine,
                BorderThickness = new Thickness(1),
                Foreground = Ink,
                FontSize = 13,
                VerticalContentAlignment = VerticalAlignment.Center,
            };
            _search.TextChanged += (s, e) => QueueSearch();

            _shelves = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 2, Margin = new Thickness(8, 0, 2, 0) };
            _packsButton = ShelfButton(PacksShelf, new TextBlock
            {
                Text = "+",
                FontSize = 20,
                Foreground = Section,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            }, "Sticker packs");
            _packsButton.Margin = new Thickness(0, 2, 8, 3);
            var shelfScroll = new ScrollViewer
            {
                // The wheel scrolls the strip sideways; no bar takes room from it.
                HorizontalScrollBarVisibility = ScrollBarVisibility.Hidden,
                VerticalScrollBarVisibility = ScrollBarVisibility.Disabled,
                Content = _shelves,
            };
            shelfScroll.PointerWheelChanged += (s, e) =>
            {
                shelfScroll.Offset = new Vector(Math.Max(0, shelfScroll.Offset.X - e.Delta.Y * 48), 0);
                e.Handled = true;
            };
            var strip = new DockPanel();
            DockPanel.SetDock(_packsButton, Dock.Right);
            strip.Children.Add(_packsButton);
            strip.Children.Add(shelfScroll);
            _shelfBar = new Border
            {
                BorderBrush = Line,
                BorderThickness = new Thickness(0, 0, 0, 1),
                Child = strip,
            };

            _body = new ScrollViewer { HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled, Padding = new Thickness(6, 4, 4, 4), Margin = new Thickness(0, 0, 3, 7) };

            var dock = new DockPanel();
            DockPanel.SetDock(tabs, Dock.Top);
            DockPanel.SetDock(_search, Dock.Top);
            DockPanel.SetDock(_shelfBar, Dock.Top);
            dock.Children.Add(tabs);
            dock.Children.Add(_search);
            dock.Children.Add(_shelfBar);
            dock.Children.Add(_body);
            Child = dock;

            _stickers.Changed += OnChanged;
            DetachedFromVisualTree += (s, e) => _stickers.Changed -= OnChanged;
            if (_emoji != null) ShowEmoji(); else ShowTab(false);
            if (!_stickers.Loaded) _ = _stickers.RefreshAsync();
        }

        private void OnChanged()
        {
            Dispatcher.UIThread.Post(() =>
            {
                if (_gifs || _emojiShown) return;
                BuildShelves();
                if (string.IsNullOrWhiteSpace(_search.Text)) ShowShelf(_shelf);
            });
        }

        // ---------------------------------------------------------------- tabs and shelves

        private Border Tab(string label, Action onClick)
        {
            var tab = new Border
            {
                CornerRadius = new CornerRadius(12),
                Padding = new Thickness(14, 3),
                Cursor = new Cursor(StandardCursorType.Hand),
                Child = new TextBlock { Text = label, FontSize = 12.5, FontWeight = FontWeight.SemiBold },
            };
            tab.PointerReleased += (s, e) => onClick();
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
            _search.IsVisible = false;
            _shelfBar.IsVisible = false;
            _body.Content = _emoji;
        }

        private void ShowTab(bool gifs)
        {
            _gifs = gifs;
            _emojiShown = false;
            _search.IsVisible = true;
            foreach (var pair in new[] { Tuple.Create(_stickerTab, !gifs), Tuple.Create(_gifTab, gifs), Tuple.Create(_emojiTab, false) })
            {
                pair.Item1.Background = pair.Item2 ? On : Brushes.Transparent;
                ((TextBlock)pair.Item1.Child).Foreground = pair.Item2 ? OnInk : Section;
            }
            _search.Text = string.Empty;
            _shelfBar.IsVisible = !gifs;
            var label = _stickers.Gifs == null ? "GIFs" : _stickers.Gifs.Label;
            _search.Watermark = gifs ? "Search " + label : "Search stickers";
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

        private Border ShelfButton(string id, Control icon, string tip)
        {
            var button = new Border
            {
                Width = 38,
                Height = 38,
                Margin = new Thickness(0, 2, 0, 3),
                CornerRadius = new CornerRadius(8),
                Background = id == _shelf ? On : Brushes.Transparent,
                Cursor = new Cursor(StandardCursorType.Hand),
                Child = icon,
                Tag = id,
            };
            ToolTip.SetTip(button, tip);
            button.PointerEntered += (s, e) => { if (_shelf != id) button.Background = Hover; };
            button.PointerExited += (s, e) => button.Background = _shelf == id ? On : Brushes.Transparent;
            button.PointerReleased += (s, e) =>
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
            _body.Offset = default(Vector);
        }

        // ---------------------------------------------------------------- the pack list

        private async Task ShowPacksAsync(StackPanel list)
        {
            try
            {
                _allPacks = await _stickers.Api.GetStickerPacksAsync();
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
            var more = _allPacks.Where(p => mine.All(m => m.Id != p.Id)).ToList();
            if (more.Count > 0)
            {
                list.Children.Add(Heading("More packs"));
                foreach (var pack in more) list.Children.Add(PackRow(pack, false, 0, 0));
            }
        }

        private Control PackRow(StickerPack pack, bool installed, int index, int count)
        {
            var cover = new AnimatedPicture { Width = 36, Height = 36, VerticalAlignment = VerticalAlignment.Center };
            if (pack.Cover != null) _ = LoadAsync(cover, pack.Cover.Thumb);
            var title = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(10, 0, 6, 0) };
            title.Children.Add(new TextBlock { Text = pack.Title, FontSize = 13, Foreground = Ink, TextTrimming = TextTrimming.CharacterEllipsis });
            title.Children.Add(new TextBlock { Text = pack.Credit, FontSize = 11, Foreground = Muted, TextTrimming = TextTrimming.CharacterEllipsis });

            var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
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

            var row = new DockPanel { Margin = new Thickness(8, 3, 8, 3), Height = 44 };
            DockPanel.SetDock(cover, Dock.Left);
            DockPanel.SetDock(actions, Dock.Right);
            row.Children.Add(cover);
            row.Children.Add(actions);
            row.Children.Add(title);
            return row;
        }

        private async Task Do(Func<Task> action)
        {
            try { await action(); }
            catch (Exception) { /* the refresh shows what the server has */ }
            if (_shelf == PacksShelf) ShowShelf(PacksShelf);
        }

        private static Control SmallButton(string glyph, bool enabled, Action onClick)
        {
            var b = new Border
            {
                Width = 24,
                Height = 24,
                CornerRadius = new CornerRadius(12),
                Background = Brushes.Transparent,
                Opacity = enabled ? 1 : 0.3,
                Cursor = enabled ? new Cursor(StandardCursorType.Hand) : Cursor.Default,
                Child = new TextBlock { Text = glyph, FontSize = 10, Foreground = Section, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center },
            };
            if (enabled)
            {
                b.PointerEntered += (s, e) => b.Background = Hover;
                b.PointerExited += (s, e) => b.Background = Brushes.Transparent;
                b.PointerReleased += (s, e) => onClick();
            }
            return b;
        }

        private static Control Pill(string label, bool primary, Action onClick)
        {
            var b = new Border
            {
                CornerRadius = new CornerRadius(12),
                Padding = new Thickness(12, 3),
                Background = primary ? new LinearGradientBrush
                {
                    StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
                    EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
                    GradientStops = { new GradientStop(Color.Parse("#49a9d6"), 0), new GradientStop(Color.Parse("#2f93c4"), 1) },
                } : (IBrush)Brushes.White,
                BorderBrush = primary ? new SolidColorBrush(Color.Parse("#2f93c4")) : FieldLine,
                BorderThickness = new Thickness(1),
                Cursor = new Cursor(StandardCursorType.Hand),
                Child = new TextBlock { Text = label, FontSize = 12, FontWeight = FontWeight.SemiBold, Foreground = primary ? Brushes.White : Section },
            };
            b.PointerReleased += (s, e) => onClick();
            return b;
        }

        // ---------------------------------------------------------------- grids

        private Control Grid(IEnumerable<Sticker> stickers)
        {
            var wrap = new WrapPanel { Orientation = Orientation.Horizontal };
            foreach (var sticker in stickers) wrap.Children.Add(StickerCell(sticker));
            return wrap;
        }

        private Control StickerCell(Sticker sticker)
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
                Cursor = new Cursor(StandardCursorType.Hand),
                Child = picture,
            };
            if (!string.IsNullOrEmpty(sticker.Emoji)) ToolTip.SetTip(cell, sticker.Emoji);
            cell.PointerEntered += (s, e) => cell.Background = Hover;
            cell.PointerExited += (s, e) => cell.Background = Brushes.Transparent;
            cell.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton == MouseButton.Left) _onSticker(sticker);
            };
            var favourite = new MenuItem { Header = _stickers.IsFavourite(sticker.Id) ? "Remove from favourites" : "Add to favourites" };
            favourite.Click += (s, e) => _ = _stickers.ToggleFavouriteAsync(sticker);
            cell.ContextMenu = new ContextMenu { Items = { favourite } };
            cell.ContextRequested += (s, e) =>
                favourite.Header = _stickers.IsFavourite(sticker.Id) ? "Remove from favourites" : "Add to favourites";
            return cell;
        }

        private Control GifCell(GifItem gif, bool sticker)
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
                Background = sticker ? Brushes.Transparent : (IBrush)Hearth.HearthResources.Brush("Wall"),
                Cursor = new Cursor(StandardCursorType.Hand),
                Child = picture,
            };
            if (!string.IsNullOrEmpty(gif.Title)) ToolTip.SetTip(cell, gif.Title);
            cell.PointerEntered += (s, e) => cell.Opacity = 0.85;
            cell.PointerExited += (s, e) => cell.Opacity = 1;
            cell.PointerReleased += (s, e) =>
            {
                if (e.InitialPressMouseButton == MouseButton.Left) _onGif(gif);
            };
            return cell;
        }

        private static Control Heading(string text)
        {
            return new TextBlock
            {
                Text = (text ?? string.Empty).ToUpperInvariant(),
                FontSize = 11,
                FontWeight = FontWeight.SemiBold,
                LetterSpacing = 0.6,
                Foreground = Section,
                Margin = new Thickness(6, 8, 6, 4),
            };
        }

        private static Control Note(string text)
        {
            return new TextBlock { Text = text, FontSize = 12, Foreground = Muted, Margin = new Thickness(8, 12), TextWrapping = TextWrapping.Wrap };
        }

        private async Task LoadAsync(AnimatedPicture picture, string url)
        {
            try
            {
                var bytes = await _stickers.PictureAsync(url);
                if (!await picture.SetBytesAsync(bytes)) picture.IsVisible = false;
            }
            catch (Exception)
            {
                picture.IsVisible = false;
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
            _body.Offset = default(Vector);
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
                _body.Offset = default(Vector);
            }
            GifPage page;
            try
            {
                page = await _stickers.Api.SearchGifsAsync(kind, query, 1, cts.Token);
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
            var sticker = kind == "sticker";
            if (sticker)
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
                    heights[c] += ((Border)cell).Height + 2;
                }
                var row = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
                foreach (var column in columns) row.Children.Add(column);
                list.Children.Add(row);
            }
        }

        // ---------------------------------------------------------------- icons

        private static Control StarIcon()
        {
            return new Avalonia.Controls.Shapes.Path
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

        private static Control ClockIcon()
        {
            return new Avalonia.Controls.Shapes.Path
            {
                Data = Geometry.Parse("M10,1.5 A8.5,8.5 0 1 1 9.99,1.5 Z M10,5 L10,10 L13.5,12"),
                Stroke = Section,
                StrokeThickness = 1.8,
                StrokeLineCap = PenLineCap.Round,
                Width = 20,
                Height = 20,
                Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }
    }
}
