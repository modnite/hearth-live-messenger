package org.hearth.messenger.ui.chat

import android.widget.Toast
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import java.nio.ByteBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.hearth.messenger.data.MediaKind
import org.hearth.messenger.data.OnlineItem
import org.hearth.messenger.data.SignalFormat
import org.hearth.messenger.data.SignalPack
import org.hearth.messenger.data.SignalPackRef
import org.hearth.messenger.data.SignalStickerRef
import org.hearth.messenger.data.Sticker
import org.hearth.messenger.data.StickerState
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.SearchPill

/** How a sticker picture is drawn: from its address (Coil). Render tests put in pictures from files. */
val LocalStickerPicture = androidx.compose.runtime.staticCompositionLocalOf<@Composable (String?, String?, Modifier) -> Unit> {
    { url, description, modifier -> AsyncImage(model = url, contentDescription = description, contentScale = ContentScale.Fit, modifier = modifier) }
}

@Composable
fun StickerImage(url: String?, description: String?, modifier: Modifier) = LocalStickerPicture.current(url, description, modifier)

/** What the strip under the search can show. */
sealed interface Shelf {
    data object Recent : Shelf
    data object Favourites : Shelf
    data class Pack(val id: String) : Shelf
    data class Signal(val ref: SignalPackRef) : Shelf
    data object Klipy : Shelf
}

/**
 * Stickers kept on the Hearth server, the same on every device of the account: recent, favourites, the installed packs, Signal packs the
 * account follows, and KLIPY search through the server. A tap picks (the drawer shows it large, with Send); press and hold adds to (or takes from) favourites. The + opens the
 * pack list. Falls back to the phone's own favourites on a server without stickers.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun StickerPicker(
    onSend: (Sticker) -> Unit,
    onSendOnline: (OnlineItem) -> Unit,
    onSendBytes: (ByteArray, String, String) -> Unit,
    onSendFavourite: (java.io.File) -> Unit,
    onOpenSettings: () -> Unit,
    availableHeight: Dp? = null,
    onSearching: (Boolean) -> Unit = {},
) {
    val context = LocalContext.current
    val app = context.hearth
    val sync = app.serverStickers
    LaunchedEffect(Unit) { sync.start(); org.hearth.messenger.data.GifSearch.refresh(app.repo.api) }
    val supported by sync.supported.collectAsState()
    if (!supported) {
        MediaPicker(MediaKind.Sticker, onSendFavourite, onSendOnline, onSendBytes, onOpenSettings, availableHeight, onSearching)
        return
    }
    val state by sync.state.collectAsState()
    StickerShelves(
        state = state,
        resolve = { app.repo.api.url(it) },
        onSend = onSend,
        onSendOnline = onSendOnline,
        onSendBytes = onSendBytes,
        onFavourite = { s ->
            val on = !sync.isFavourite(s.id)
            sync.favourite(s, on)
            Toast.makeText(context, if (on) "Added to favourites" else "Removed from favourites", Toast.LENGTH_SHORT).show()
        },
        onSignalFavourite = { ref, id, emoji ->
            val pack = SignalPack(ref.id, ref.key, emptyList())
            val on = !sync.isSignalFavourite(ref.id, id)
            sync.signalFavourite(pack, id, emoji, on)
            Toast.makeText(context, if (on) "Added to favourites" else "Removed from favourites", Toast.LENGTH_SHORT).show()
        },
        onKeepOnline = { item ->
            runCatching { sync.keep(app.online.download(item), OnlineMediaMime(item)) }
                .onSuccess { Toast.makeText(context, "Added to favourites", Toast.LENGTH_SHORT).show() }
                .onFailure { Toast.makeText(context, it.message ?: "Could not keep that.", Toast.LENGTH_SHORT).show() }
        },
        search = { kind, q -> app.online.sources.first { it.id == "klipy" }.search(kind, q) },
        signalSticker = { ref, id -> app.online.signal.sticker(SignalPack(ref.id, ref.key, emptyList()), id) },
        signalManifest = { ref -> app.online.signal.manifest(SignalPack(ref.id, ref.key, emptyList())) },
        onOpenStore = onOpenSettings,
        availableHeight = availableHeight,
        onSearching = onSearching,
    )
}

private fun OnlineMediaMime(item: OnlineItem) = org.hearth.messenger.data.OnlineMedia.mime(item)

/** The picker itself, free of the app object so it can be drawn with sample data. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun StickerShelves(
    state: StickerState?,
    resolve: (String) -> String,
    onSend: (Sticker) -> Unit,
    onSendOnline: (OnlineItem) -> Unit,
    onSendBytes: (ByteArray, String, String) -> Unit,
    onFavourite: (Sticker) -> Unit,
    onSignalFavourite: (SignalPackRef, Int, String) -> Unit,
    onKeepOnline: suspend (OnlineItem) -> Unit,
    search: suspend (MediaKind, String) -> List<OnlineItem>,
    signalSticker: suspend (SignalPackRef, Int) -> ByteArray,
    signalManifest: suspend (SignalPackRef) -> org.hearth.messenger.data.SignalManifest,
    onOpenStore: () -> Unit,
    availableHeight: Dp? = null,
    onSearching: (Boolean) -> Unit = {},
    initialShelf: Shelf? = null,
    initialQuery: String = "",
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf(initialQuery) }
    LaunchedEffect(query.isNotBlank()) { onSearching(query.isNotBlank()) }
    val hasRecent = !state?.recents.isNullOrEmpty()
    var shelf by remember { mutableStateOf(initialShelf ?: if (hasRecent) Shelf.Recent else Shelf.Favourites) }
    val tile = 72.dp

    Column(Modifier.fillMaxWidth().then(if (availableHeight != null) Modifier.height(availableHeight) else Modifier.heightIn(min = 300.dp))) {
        // Search across every installed pack (by emoji and words), then KLIPY below.
        // Same place and size as the emoji and GIF search: full width, the drawer's own padding, 6 dp below.
        SearchPill(query, { query = it }, if (shelf == Shelf.Klipy) "Search ${org.hearth.messenger.data.GifSearch.label}" else "Search stickers", Modifier.fillMaxWidth().padding(bottom = 8.dp))
        if (query.isBlank()) ShelfStrip(state, shelf, { shelf = it }, resolve, signalManifest, signalSticker, onOpenStore)
        Box(Modifier.fillMaxWidth().weight(1f)) {
            val grid: LazyGridScope.() -> Unit = when {
                query.isNotBlank() -> {
                    val q = query.trim().lowercase()
                    val local = remember(state, q) {
                        val all = (state?.favourites.orEmpty() + state?.mine.orEmpty() + state?.packs.orEmpty().flatMap { it.stickers }).distinctBy { it.id }
                        all.filter { it.emoji == q || it.emoji.contains(q) || it.keywords.lowercase().contains(q) }.take(60)
                    }
                    val online by produceState<List<OnlineItem>?>(null, q) {
                        value = null; delay(350)
                        value = try { search(MediaKind.Sticker, q) } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
                    }
                    ({
                        stickerItems(local, resolve, tile, onSend, onFavourite)
                        val found = online
                        if (found == null) item(span = { GridItemSpan(maxLineSpan) }) { Spinner() }
                        else if (found.isEmpty() && local.isEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { org.hearth.messenger.ui.hearth.HearthEmpty("Nothing found") }
                        else if (found.isNotEmpty()) {
                            item(span = { GridItemSpan(maxLineSpan) }) { Heading(org.hearth.messenger.data.GifSearch.label.uppercase()) }
                            onlineItems(found, tile, onSendOnline) { scope.launch { onKeepOnline(it) } }
                        }
                    })
                }
                shelf == Shelf.Recent -> ({
                    if (state?.recents.isNullOrEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { EmptyShelf("No recent stickers") }
                    stickerItems(state?.recents.orEmpty(), resolve, tile, onSend, onFavourite)
                })
                shelf == Shelf.Favourites -> ({
                    if (state?.favourites.isNullOrEmpty() && state?.signalFavourites.isNullOrEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { EmptyShelf("No favourites yet") }
                    stickerItems(state?.favourites.orEmpty(), resolve, tile, onSend, onFavourite)
                    val signalFavs = state?.signalFavourites.orEmpty()
                    items(signalFavs.size, key = { "sf" + signalFavs[it].packId + signalFavs[it].stickerId }) { i ->
                        val f = signalFavs[i]
                        val ref = SignalPackRef(f.packId, f.key)
                        SignalCell(ref, f.stickerId, tile, signalSticker, onSendBytes) { onSignalFavourite(ref, f.stickerId, f.emoji) }
                    }
                })
                shelf is Shelf.Pack -> {
                    val pack = state?.packs?.firstOrNull { it.id == (shelf as Shelf.Pack).id }
                    ({
                        if (pack != null) {
                            item(span = { GridItemSpan(maxLineSpan) }) { Heading(pack.title) }
                            stickerItems(pack.stickers, resolve, tile, onSend, onFavourite)
                        }
                    })
                }
                shelf is Shelf.Signal -> {
                    val ref = (shelf as Shelf.Signal).ref
                    val manifest by produceState<org.hearth.messenger.data.SignalManifest?>(null, ref.id) { value = runCatching { signalManifest(ref) }.getOrNull() }
                    ({
                        val m = manifest
                        if (m == null) item(span = { GridItemSpan(maxLineSpan) }) { Spinner() }
                        else {
                            item(span = { GridItemSpan(maxLineSpan) }) { Heading(m.title.ifBlank { ref.title }) }
                            items(m.stickers.size, key = { "s" + m.stickers[it].id }) { i ->
                                val s = m.stickers[i]
                                SignalCell(ref, s.id, tile, signalSticker, onSendBytes) { onSignalFavourite(ref, s.id, s.emoji) }
                            }
                        }
                    })
                }
                else -> {
                    val trending by produceState<List<OnlineItem>?>(null) {
                        value = try { search(MediaKind.Sticker, "") } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
                    }
                    ({
                        val t = trending
                        if (t == null) item(span = { GridItemSpan(maxLineSpan) }) { Spinner() }
                        else onlineItems(t, tile, onSendOnline) { scope.launch { onKeepOnline(it) } }
                    })
                }
            }
            LazyVerticalGrid(
                columns = GridCells.Adaptive(tile),
                modifier = Modifier.fillMaxSize().padding(horizontal = 8.dp),
                contentPadding = PaddingValues(top = 4.dp, bottom = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
                content = grid,
            )
        }
    }
}

@Composable
private fun Heading(text: String) =
    Text(text.uppercase(), style = H.caps.copy(fontSize = 11.sp), modifier = Modifier.padding(start = 6.dp, top = 8.dp, bottom = 2.dp))

@Composable
private fun Spinner() = Box(Modifier.fillMaxWidth().height(96.dp), contentAlignment = Alignment.Center) {
    org.hearth.messenger.ui.hearth.HearthSpinner()
}

/** The strip of shelves: recent, favourites, each pack's cover, Signal packs, KLIPY, and + for the pack list. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ShelfStrip(
    state: StickerState?, shelf: Shelf, onShelf: (Shelf) -> Unit, resolve: (String) -> String,
    signalManifest: suspend (SignalPackRef) -> org.hearth.messenger.data.SignalManifest,
    signalSticker: suspend (SignalPackRef, Int) -> ByteArray, onOpenStore: () -> Unit,
) {
    Box(Modifier.fillMaxWidth()) {
        LazyRow(
            Modifier.fillMaxWidth().height(46.dp), contentPadding = PaddingValues(horizontal = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            item { ShelfButton(shelf == Shelf.Recent, { onShelf(Shelf.Recent) }) { Icon(Icons.Filled.History, "Recent", tint = H.Section, modifier = Modifier.size(22.dp)) } }
            item { ShelfButton(shelf == Shelf.Favourites, { onShelf(Shelf.Favourites) }) { Icon(Icons.Filled.Star, "Favourites", tint = Color(0xFFE9A31A), modifier = Modifier.size(22.dp)) } }
            val packs = state?.packs.orEmpty()
            items(packs.size, key = { "p" + packs[it].id }) { i ->
                val p = packs[i]
                ShelfButton(shelf == Shelf.Pack(p.id), { onShelf(Shelf.Pack(p.id)) }) {
                    val cover = p.cover ?: p.stickers.firstOrNull()
                    if (cover != null) StickerImage(resolve(cover.thumb), p.title, Modifier.size(30.dp))
                    else Text(p.title.take(1), style = H.bold)
                }
            }
            val signal = state?.signalPacks.orEmpty()
            items(signal.size, key = { "s" + signal[it].id }) { i ->
                val ref = signal[i]
                ShelfButton(shelf == Shelf.Signal(ref), { onShelf(Shelf.Signal(ref)) }) {
                    val cover by produceState<ByteArray?>(null, ref.id) {
                        value = runCatching { val m = signalManifest(ref); signalSticker(ref, m.cover) }.getOrNull()
                    }
                    BytesPicture(cover, Modifier.size(30.dp))
                }
            }
            item {
                Box(
                    Modifier.size(36.dp).clip(CircleShape).background(H.Surface).border(1.dp, H.Line, CircleShape).combinedClickable(onClick = onOpenStore),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Filled.Add, "Sticker packs", tint = H.Accent, modifier = Modifier.size(20.dp)) }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ShelfButton(selected: Boolean, onClick: () -> Unit, wide: Boolean = false, content: @Composable () -> Unit) {
    Box(Modifier.height(46.dp).then(if (wide) Modifier.width(60.dp) else Modifier.width(46.dp)).combinedClickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Box(
            Modifier.size(if (wide) 56.dp else 38.dp, 38.dp).clip(RoundedCornerShape(10.dp)).background(if (selected) H.NavOn else Color.Transparent),
            contentAlignment = Alignment.Center,
        ) { content() }
        if (selected) Box(Modifier.align(Alignment.BottomCenter).width(22.dp).height(3.dp).clip(RoundedCornerShape(2.dp)).background(H.Accent))
    }
}

@OptIn(ExperimentalFoundationApi::class)
private fun LazyGridScope.stickerItems(list: List<Sticker>, resolve: (String) -> String, tile: Dp, onSend: (Sticker) -> Unit, onHold: (Sticker) -> Unit) {
    items(list.size, key = { "k" + list[it].id }) { i ->
        val s = list[i]
        StickerImage(resolve(s.thumb), s.emoji.ifBlank { "Sticker" }, Modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp)).combinedClickable(onClick = { onSend(s) }, onLongClick = { onHold(s) }).padding(6.dp))
    }
}

@OptIn(ExperimentalFoundationApi::class)
private fun LazyGridScope.onlineItems(list: List<OnlineItem>, tile: Dp, onSend: (OnlineItem) -> Unit, onHold: (OnlineItem) -> Unit) {
    items(list.size, key = { "o" + list[it].id }) { i ->
        val item = list[i]
        StickerImage(item.previewUrl, item.title.ifBlank { "Sticker" }, Modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp)).combinedClickable(onClick = { onSend(item) }, onLongClick = { onHold(item) }).padding(6.dp))
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SignalCell(
    ref: SignalPackRef, id: Int, tile: Dp, signalSticker: suspend (SignalPackRef, Int) -> ByteArray,
    onSendBytes: (ByteArray, String, String) -> Unit, onHold: () -> Unit,
) {
    val bytes by produceState<ByteArray?>(null, ref.id, id) { value = runCatching { signalSticker(ref, id) }.getOrNull() }
    val b = bytes
    BytesPicture(b, Modifier.aspectRatio(1f).clip(RoundedCornerShape(12.dp)).combinedClickable(
        enabled = b != null,
        onClick = { if (b != null) onSendBytes(b, "sticker-signal-${ref.id.take(8)}-$id.${SignalFormat.extension(b)}", if (SignalFormat.extension(b) == "png") "image/png" else "image/webp") },
        onLongClick = onHold,
    ).padding(6.dp))
}

@Composable
private fun BytesPicture(bytes: ByteArray?, modifier: Modifier) {
    val context = LocalContext.current
    if (bytes == null) Box(modifier, contentAlignment = Alignment.Center) { org.hearth.messenger.ui.hearth.HearthSpinner(size = 16.dp) }
    else AsyncImage(
        model = remember(bytes) { coil.request.ImageRequest.Builder(context).data(ByteBuffer.wrap(bytes)).build() },
        contentDescription = "Sticker", contentScale = ContentScale.Fit, modifier = modifier,
    )
}

@Composable
private fun EmptyShelf(text: String) {
    Box(Modifier.fillMaxWidth().padding(vertical = 36.dp), contentAlignment = Alignment.Center) {
        Text(text, style = H.body.copy(color = H.TextSoft))
    }
}
