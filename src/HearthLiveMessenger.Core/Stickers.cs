using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;

namespace HearthLiveMessenger.Core
{
    // Sticker packs live on the Hearth server (1.3.0+). Each account's installed packs, their order, favourites, recently sent
    // and own stickers are kept there and follow the person to every device; the server says "stickers.changed" when they move.
    // GIF and sticker search also goes through the server, which holds the only key (or uses its own SearXNG), so no app has one.

    public sealed class Sticker
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("packId")] public string PackId { get; set; }
        [JsonProperty("mine")] public bool Mine { get; set; }
        [JsonProperty("emoji")] public string Emoji { get; set; }
        [JsonProperty("keywords")] public string Keywords { get; set; }
        [JsonProperty("width")] public int Width { get; set; }
        [JsonProperty("height")] public int Height { get; set; }
        [JsonProperty("animated")] public bool Animated { get; set; }
        [JsonProperty("url")] public string Url { get; set; }
        [JsonProperty("thumb")] public string Thumb { get; set; }

        /// <summary>The attachment name a sent sticker gets, which every client shows as a sticker.</summary>
        public string FileName { get { return "sticker-" + Id + ".webp"; } }

        public bool Matches(string query)
        {
            if (string.IsNullOrWhiteSpace(query)) return true;
            var q = query.Trim();
            if (!string.IsNullOrEmpty(Emoji) && Emoji.Contains(q)) return true;
            return !string.IsNullOrEmpty(Keywords) && Keywords.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0;
        }
    }

    public sealed class StickerPack
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("title")] public string Title { get; set; }
        [JsonProperty("author")] public string Author { get; set; }
        [JsonProperty("licence")] public string Licence { get; set; }
        [JsonProperty("source")] public string Source { get; set; }
        [JsonProperty("isDefault")] public bool IsDefault { get; set; }
        [JsonProperty("animated")] public bool Animated { get; set; }
        [JsonProperty("count")] public int Count { get; set; }
        [JsonProperty("cover")] public Sticker Cover { get; set; }
        [JsonProperty("installed")] public bool Installed { get; set; }
        [JsonProperty("stickers")] public List<Sticker> Stickers { get; set; }

        /// <summary>"Author · Licence", the licence cut before any long explanation.</summary>
        public string Credit
        {
            get
            {
                var licence = Licence ?? string.Empty;
                var cut = licence.IndexOf(" — ", StringComparison.Ordinal);
                if (cut > 0) licence = licence.Substring(0, cut);
                return string.Join(" · ", new[] { Author, licence }.Where(s => !string.IsNullOrWhiteSpace(s)));
            }
        }
    }

    public sealed class StickerState
    {
        [JsonProperty("rev")] public long Rev { get; set; }
        [JsonProperty("packs")] public List<StickerPack> Packs { get; set; } = new List<StickerPack>();
        [JsonProperty("favourites")] public List<Sticker> Favourites { get; set; } = new List<Sticker>();
        [JsonProperty("recents")] public List<Sticker> Recents { get; set; } = new List<Sticker>();
        [JsonProperty("mine")] public List<Sticker> Mine { get; set; } = new List<Sticker>();
    }

    public sealed class StickerPacksEnvelope
    {
        [JsonProperty("packs")] public List<StickerPack> Packs { get; set; }
    }

    public sealed class RevEnvelope
    {
        [JsonProperty("rev")] public long Rev { get; set; }
    }

    public sealed class GifMedia
    {
        [JsonProperty("url")] public string Url { get; set; }
        [JsonProperty("width")] public int Width { get; set; }
        [JsonProperty("height")] public int Height { get; set; }
        [JsonProperty("mime")] public string Mime { get; set; }
    }

    public sealed class GifItem
    {
        [JsonProperty("id")] public string Id { get; set; }
        [JsonProperty("title")] public string Title { get; set; }
        [JsonProperty("preview")] public GifMedia Preview { get; set; }
        [JsonProperty("full")] public GifMedia Full { get; set; }

        public string FileName
        {
            get
            {
                var mime = Full == null ? null : Full.Mime;
                var ext = mime == "image/webp" ? ".webp" : mime == "image/png" ? ".png" : ".gif";
                var safe = Regex.Replace(Id ?? "gif", "[^A-Za-z0-9_-]", "");
                if (safe.Length > 40) safe = safe.Substring(0, 40);
                return (safe.Length == 0 ? "gif" : safe) + ext;
            }
        }
    }

    public sealed class GifPage
    {
        [JsonProperty("items")] public List<GifItem> Items { get; set; } = new List<GifItem>();
        [JsonProperty("page")] public int Page { get; set; }
        [JsonProperty("hasNext")] public bool HasNext { get; set; }
    }

    public sealed class GifStatus
    {
        [JsonProperty("enabled")] public bool Enabled { get; set; }
        [JsonProperty("provider")] public string Provider { get; set; }
        [JsonProperty("placeholder")] public string Placeholder { get; set; }

        /// <summary>KLIPY wants its own name on the search box; the web search is just GIFs.</summary>
        public string Label { get { return Provider == "klipy" ? "KLIPY" : "GIFs"; } }
    }

    public sealed partial class HearthApiClient
    {
        public Task<StickerState> GetMyStickersAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<StickerState>("api/stickers/me", ct);
        }

        public async Task<List<StickerPack>> GetStickerPacksAsync(CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<StickerPacksEnvelope>("api/stickers/packs", ct).ConfigureAwait(false);
            return env.Packs ?? new List<StickerPack>();
        }

        public async Task<StickerPack> GetStickerPackAsync(string packId, CancellationToken ct = default(CancellationToken))
        {
            var env = await GetJsonAsync<StickerPackEnvelope>("api/stickers/packs/" + Escape(packId), ct).ConfigureAwait(false);
            return env.Pack;
        }

        private sealed class StickerPackEnvelope
        {
            [JsonProperty("pack")] public StickerPack Pack { get; set; }
        }

        public Task<RevEnvelope> SetStickerPackInstalledAsync(string packId, bool installed, CancellationToken ct = default(CancellationToken))
        {
            var path = "api/stickers/me/packs/" + Escape(packId);
            return installed ? SendAsync<RevEnvelope>(JsonRequest(HttpMethod.Put, path, new { }), null, ct) : DeleteJsonAsync<RevEnvelope>(path, ct);
        }

        public Task<RevEnvelope> OrderStickerPacksAsync(IEnumerable<string> packIds, CancellationToken ct = default(CancellationToken))
        {
            return SendAsync<RevEnvelope>(JsonRequest(HttpMethod.Put, "api/stickers/me/order", new { packs = packIds.ToArray() }), null, ct);
        }

        public Task<RevEnvelope> SetStickerFavouriteAsync(string stickerId, bool favourite, CancellationToken ct = default(CancellationToken))
        {
            var path = "api/stickers/me/favourites/" + Escape(stickerId);
            return favourite ? SendAsync<RevEnvelope>(JsonRequest(HttpMethod.Put, path, new { }), null, ct) : DeleteJsonAsync<RevEnvelope>(path, ct);
        }

        public Task<RevEnvelope> StickerUsedAsync(string stickerId, CancellationToken ct = default(CancellationToken))
        {
            return PostJsonAsync<RevEnvelope>("api/stickers/me/recents/" + Escape(stickerId), new { }, ct);
        }

        /// <summary>Posts the sticker as an ordinary picture message. Encrypted chats answer 409: send the picture sealed instead.</summary>
        public async Task<Message> SendStickerAsync(string roomId, string stickerId, string replyTo = null, CancellationToken ct = default(CancellationToken))
        {
            var payload = new Dictionary<string, object> { { "stickerId", stickerId } };
            if (!string.IsNullOrEmpty(replyTo)) payload["replyTo"] = replyTo;
            var env = await PostJsonAsync<MessageEnvelope>("api/rooms/" + Escape(roomId) + "/stickers", payload, ct).ConfigureAwait(false);
            return env.Message;
        }

        /// <summary>Keeps a picture (PNG, GIF, WebP, JPEG) as one of the person's own stickers; the server converts it.</summary>
        public Task<Sticker> AddMyStickerAsync(System.IO.Stream content, string fileName, string mimeType, CancellationToken ct = default(CancellationToken))
        {
            return UploadMyStickerAsync(content, fileName, mimeType, ct);
        }

        private async Task<Sticker> UploadMyStickerAsync(System.IO.Stream content, string fileName, string mimeType, CancellationToken ct)
        {
            var env = await UploadAsync<MySticker>("api/stickers/me/mine", content, fileName, mimeType, new Dictionary<string, string>(), ct).ConfigureAwait(false);
            return env.Sticker;
        }

        public Task<RevEnvelope> DeleteMyStickerAsync(string stickerId, CancellationToken ct = default(CancellationToken))
        {
            return DeleteJsonAsync<RevEnvelope>("api/stickers/me/mine/" + Escape(stickerId), ct);
        }

        public Task<GifStatus> GetGifStatusAsync(CancellationToken ct = default(CancellationToken))
        {
            return GetJsonAsync<GifStatus>("api/gifs/status", ct);
        }

        /// <summary>kind is "gif" or "sticker". An empty query asks for what is trending.</summary>
        public Task<GifPage> SearchGifsAsync(string kind, string query, int page = 1, CancellationToken ct = default(CancellationToken))
        {
            var p = page.ToString(CultureInfo.InvariantCulture);
            var path = string.IsNullOrWhiteSpace(query)
                ? "api/gifs/trending?kind=" + kind + "&page=" + p
                : "api/gifs/search?kind=" + kind + "&page=" + p + "&q=" + Uri.EscapeDataString(query.Trim());
            return GetJsonAsync<GifPage>(path, ct);
        }

        private sealed class MySticker
        {
            [JsonProperty("sticker")] public Sticker Sticker { get; set; }
        }
    }

    /// <summary>
    /// One account's stickers, kept current: Refresh on start and whenever the server says "stickers.changed" (Changed fires on
    /// whatever thread the answer came on). Supported turns false on a server without sticker packs, so the apps can hide them.
    /// </summary>
    public sealed class StickerService
    {
        private readonly HearthApiClient _api;
        private readonly object _gate = new object();
        private StickerState _state = new StickerState();
        private int _refreshing;

        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<HearthApiClient, StickerService> ByApi =
            new System.Runtime.CompilerServices.ConditionalWeakTable<HearthApiClient, StickerService>();
        private static readonly HttpClient Web = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
        private const int MaxWebBytes = 12 * 1024 * 1024;

        private readonly Dictionary<string, byte[]> _bytes = new Dictionary<string, byte[]>();
        private readonly LinkedList<string> _order = new LinkedList<string>();

        public StickerService(HearthApiClient api)
        {
            _api = api;
            Supported = true;
        }

        /// <summary>One service per signed-in account, shared by every window of it.</summary>
        public static StickerService For(HearthApiClient api)
        {
            return ByApi.GetValue(api, a => new StickerService(a));
        }

        public HearthApiClient Api { get { return _api; } }

        /// <summary>
        /// A picture's bytes, kept for a while. Server paths ("/api/...") go with the account's session; https addresses (GIF search
        /// results on other sites) go without any cookie, and are refused past 12 MB.
        /// </summary>
        public async Task<byte[]> PictureAsync(string url, CancellationToken ct = default(CancellationToken))
        {
            if (string.IsNullOrEmpty(url)) return null;
            lock (_bytes)
            {
                byte[] hit;
                if (_bytes.TryGetValue(url, out hit)) return hit;
            }
            byte[] data;
            if (url.StartsWith("/", StringComparison.Ordinal))
            {
                data = await _api.GetBytesAsync(url.TrimStart('/'), ct).ConfigureAwait(false);
            }
            else if (url.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            {
                using (var resp = await Web.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
                {
                    resp.EnsureSuccessStatusCode();
                    var length = resp.Content.Headers.ContentLength;
                    if (length.HasValue && length.Value > MaxWebBytes) throw new InvalidOperationException("That picture is too big.");
                    data = await resp.Content.ReadAsByteArrayAsync().ConfigureAwait(false);
                    if (data.Length > MaxWebBytes) throw new InvalidOperationException("That picture is too big.");
                }
            }
            else
            {
                return null;
            }
            lock (_bytes)
            {
                if (!_bytes.ContainsKey(url))
                {
                    _bytes[url] = data;
                    _order.AddLast(url);
                    while (_order.Count > 400)
                    {
                        _bytes.Remove(_order.First.Value);
                        _order.RemoveFirst();
                    }
                }
            }
            return data;
        }

        public event Action Changed;

        public bool Supported { get; private set; }

        /// <summary>How the server searches GIFs (null until known, or on a server without GIF search).</summary>
        public GifStatus Gifs { get; private set; }
        public bool Loaded { get; private set; }

        public StickerState State { get { lock (_gate) return _state; } }

        public bool IsFavourite(string stickerId)
        {
            return State.Favourites.Any(s => s.Id == stickerId);
        }

        /// <summary>The server sticker a received attachment name stands for ("sticker-&lt;id&gt;.webp"), or null.</summary>
        public static string StickerIdFromFileName(string fileName)
        {
            var m = Regex.Match(fileName ?? string.Empty, "^sticker-([A-Za-z0-9_-]{8,32})\\.webp$");
            return m.Success ? m.Groups[1].Value : null;
        }

        public async Task RefreshAsync()
        {
            if (Interlocked.Exchange(ref _refreshing, 1) == 1) return;
            try
            {
                var state = await _api.GetMyStickersAsync().ConfigureAwait(false);
                lock (_gate) _state = state ?? new StickerState();
                Supported = true;
                Loaded = true;
                if (Gifs == null)
                {
                    try { Gifs = await _api.GetGifStatusAsync().ConfigureAwait(false); }
                    catch (Exception) { /* an older server: no GIF search */ }
                }
            }
            catch (HearthException e) when (e.StatusCode == HttpStatusCode.NotFound)
            {
                Supported = false;
            }
            catch (Exception)
            {
                // Offline: keep what we had.
            }
            finally
            {
                Interlocked.Exchange(ref _refreshing, 0);
            }
            var handler = Changed;
            if (handler != null) handler();
        }

        /// <summary>Called for a "stickers.changed" frame: refetch when the server's count is ahead of ours.</summary>
        public Task OnServerChangedAsync(long rev)
        {
            return rev > State.Rev ? RefreshAsync() : Task.FromResult(0);
        }

        public async Task ToggleFavouriteAsync(Sticker sticker)
        {
            var on = !IsFavourite(sticker.Id);
            lock (_gate)
            {
                // Show it at once; the refresh that follows puts the server's word in.
                if (on) _state.Favourites.Insert(0, sticker);
                else _state.Favourites.RemoveAll(s => s.Id == sticker.Id);
            }
            var handler = Changed;
            if (handler != null) handler();
            try { await _api.SetStickerFavouriteAsync(sticker.Id, on).ConfigureAwait(false); }
            catch (Exception) { /* the refresh below shows the truth */ }
            await RefreshAsync().ConfigureAwait(false);
        }

        public async Task SetInstalledAsync(string packId, bool installed)
        {
            await _api.SetStickerPackInstalledAsync(packId, installed).ConfigureAwait(false);
            await RefreshAsync().ConfigureAwait(false);
        }

        public async Task MoveAsync(string packId, int delta)
        {
            var ids = State.Packs.Select(p => p.Id).ToList();
            var at = ids.IndexOf(packId);
            var to = at + delta;
            if (at < 0 || to < 0 || to >= ids.Count) return;
            ids.RemoveAt(at);
            ids.Insert(to, packId);
            await _api.OrderStickerPacksAsync(ids).ConfigureAwait(false);
            await RefreshAsync().ConfigureAwait(false);
        }

        /// <summary>
        /// Sends a sticker. Returns null when the server posted it; otherwise (an encrypted chat) the sticker's bytes, which the
        /// window sends sealed like any picture, after which it should call <see cref="UsedAsync"/>.
        /// </summary>
        public async Task<byte[]> SendAsync(string roomId, Sticker sticker, string replyTo = null)
        {
            try
            {
                await _api.SendStickerAsync(roomId, sticker.Id, replyTo).ConfigureAwait(false);
                return null;
            }
            catch (HearthException e) when (e.StatusCode == HttpStatusCode.Conflict)
            {
                return await _api.GetBytesAsync(sticker.Url.TrimStart('/')).ConfigureAwait(false);
            }
        }

        public async Task UsedAsync(string stickerId)
        {
            try { await _api.StickerUsedAsync(stickerId).ConfigureAwait(false); }
            catch (Exception) { }
        }
    }
}
