package org.hearth.messenger.ui.chat

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items as columnItems
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import coil.compose.AsyncImage
import coil.request.ImageRequest
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.Attachment
import org.hearth.messenger.data.RoomMediaItem
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.back
import org.hearth.messenger.ui.callTimer
import org.hearth.messenger.ui.fileSize
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HeaderTabs
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthEmpty
import org.hearth.messenger.ui.hearth.HearthError
import org.hearth.messenger.ui.hearth.HearthIconButton
import org.hearth.messenger.ui.hearth.HearthLoading
import org.hearth.messenger.ui.hearth.HearthSpinner
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.hearthClick
import org.hearth.messenger.ui.hearth.sky

private fun month(t: Long) = SimpleDateFormat("MMMM yyyy", Locale.getDefault()).format(Date(t))
private fun day(t: Long) = SimpleDateFormat("d MMM yyyy", Locale.getDefault()).format(Date(t))

private val Tabs = listOf("Photos and videos", "Files", "Voice")

/** Everything shared in a chat, newest first by month: photos and videos in a grid, files and voice messages in lists. The desktop window is the same (shared.rs). */
@Composable
fun SharedMediaScreen(nav: NavHostController, roomId: String) {
    val context = LocalContext.current
    val app = context.hearth
    val rooms by app.repo.rooms.collectAsState()
    val room = rooms.firstOrNull { it.id == roomId }
    val scope = rememberCoroutineScope()
    val media = remember(roomId) { RoomMedia(app, roomId) }
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var viewer by remember { mutableStateOf<RoomMediaItem?>(null) }
    val save = rememberSave(roomId)
    LaunchedEffect(roomId) { media.load() }

    val revision by app.e2ee.revision.collectAsState()
    val byTab = remember(media.items, revision) {
        media.items.filterNot { org.hearth.messenger.data.VoiceNotes.hidden(it.attachment, it.userId, it.createdAt, app.repo.me.value) }.groupBy { when (kindOf(app, it.attachment)) { MediaKind.Photo, MediaKind.Video -> 0; MediaKind.Voice -> 2; MediaKind.Sticker -> -1; else -> 1 } }
    }
    val shown = byTab[tab].orEmpty()
    val groups = remember(shown) { shown.groupBy { month(it.createdAt) } }
    val grid = rememberLazyGridState()
    val list = rememberLazyListState()
    LaunchedEffect(tab) { if (tab == 0) grid.scrollToItem(0) else list.scrollToItem(0) }
    // Older things load by themselves near the end, and while a tab is still too short to scroll.
    val none = shown.isEmpty()
    val nearEnd by remember(tab, none) { derivedStateOf {
        if (none) true
        else if (tab == 0) (grid.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= grid.layoutInfo.totalItemsCount - 12
        else (list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= list.layoutInfo.totalItemsCount - 6
    } }
    // Started from the screen's own scope, so the effect restarting (busy changes) does not cancel the request it started.
    LaunchedEffect(nearEnd, media.busy, media.items.size, tab) { if (nearEnd && !media.busy && media.more && !media.failed) scope.launch { media.load() } }

    fun open(m: RoomMediaItem) {
        val kind = kindOf(app, m.attachment)
        if (kind.visual || kind.document) viewer = m else save.start(context, m)
    }
    val title = room?.let { app.repo.title(it) }.orEmpty()
    val bars = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    val below = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + 8.dp
    Column(Modifier.fillMaxSize().background(H.Surface)) {
        TitleBar(if (title.isBlank()) "Shared in this chat" else "Shared with $title", onBack = { nav.back() })
        Box(Modifier.fillMaxWidth().sky()) {
            HeaderTabs(Tabs, tab, { tab = it }, Modifier.windowInsetsPadding(bars).horizontalScroll(rememberScrollState()).padding(horizontal = 10.dp, vertical = 9.dp))
        }
        val foot: @Composable () -> Unit = {
            Footer(shown.isEmpty(), media, when (tab) { 0 -> "No photos or videos yet"; 1 -> "No files yet"; else -> "No voice messages yet" }) { scope.launch { media.load() } }
        }
        // On its own while there is nothing yet: inside the list it would be the row the list holds on to, and the first page would open at its end.
        if (none) Box(Modifier.fillMaxWidth().windowInsetsPadding(bars)) { foot() }
        else if (tab == 0) {
            LazyVerticalGrid(
                columns = GridCells.Adaptive(minSize = 104.dp), state = grid, modifier = Modifier.fillMaxSize().windowInsetsPadding(bars),
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = below),
                horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                groups.forEach { (label, items) ->
                    item(key = label, span = { GridItemSpan(maxLineSpan) }) { Month(label) }
                    items(items, key = { it.id }) { m ->
                        Box(Modifier.aspectRatio(1f).clip(RoundedCornerShape(5.dp)).hearthClick({ open(m) })) { MediaThumb(m, roomId) }
                    }
                }
                item(key = "foot", span = { GridItemSpan(maxLineSpan) }) { foot() }
            }
        } else {
            LazyColumn(Modifier.fillMaxSize().windowInsetsPadding(bars), state = list, contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = below)) {
                groups.forEach { (label, items) ->
                    item(key = label) { Month(label) }
                    columnItems(items, key = { it.id }) { m ->
                        val from = sharedBy(app, m) + " · " + day(m.createdAt)
                        if (tab == 2) Box(Modifier.fillMaxWidth().padding(vertical = 9.dp)) { VoiceBubble(m.attachment, roomId, mine = false, from = from) }
                        else if (kindOf(app, m.attachment) == MediaKind.Audio) Box(Modifier.fillMaxWidth().padding(vertical = 7.dp)) { AudioBubble(m.attachment, roomId, mine = false, from = from) }
                        else FileRow(m, from, save, onSave = { save.start(context, m) }) { open(m) }
                        Box(Modifier.fillMaxWidth().height(1.dp).background(H.LineSoft))
                    }
                }
                item(key = "foot") { foot() }
            }
        }
    }
    save.failed?.let { n -> HearthDialog(title = n, confirm = "OK", showCancel = false, onConfirm = {}, onDismiss = { save.failed = null }) }
    viewer?.let {
        MediaViewer(roomId, it, media, onShowInChat = { id ->
            viewer = null
            ShowInChat.asked.value = ShowInChat.Ask(roomId, id)
            if (!nav.popBackStack("chat/{roomId}", inclusive = false)) nav.navigate("chat/$roomId")
        }) { viewer = null }
    }
}

@Composable
private fun Month(label: String) = Text(label, style = H.section, modifier = Modifier.padding(start = 2.dp, top = 11.dp, bottom = 5.dp))

@Composable
private fun Footer(empty: Boolean, media: RoomMedia, emptyText: String, onRetry: () -> Unit) {
    when {
        media.failed -> HearthError("Could not load what was shared.", onRetry = onRetry)
        media.busy || media.more -> HearthLoading(minHeight = 80.dp)
        empty -> HearthEmpty(emptyText)
    }
}

/** A photo or video as a square, filling the box it is in: how long a video runs in the corner, a lock on one this phone cannot open. */
@Composable
fun MediaThumb(m: RoomMediaItem, roomId: String, small: Boolean = false) {
    val context = LocalContext.current
    val app = context.hearth
    val a = m.attachment
    val video = kindOf(app, a) == MediaKind.Video
    Box(Modifier.fillMaxSize().background(H.Sky3), contentAlignment = Alignment.Center) {
        val fill = Modifier.fillMaxSize()
        var length = 0L
        when {
            video -> {
                val thumb by produceState<VideoThumbs.Thumb?>(null, a.id) { if (a.encrypted == 0) value = VideoThumbs.of(app, a) }
                length = thumb?.durationMs ?: 0L
                val b = thumb?.bitmap
                if (b != null) Image(b.asImageBitmap(), a.filename, fill, contentScale = ContentScale.Crop)
                else if (a.encrypted != 0) Icon(Icons.Filled.Lock, null, tint = H.TextSoft, modifier = Modifier.size(if (small) 16.dp else 24.dp))
            }
            a.encrypted != 0 -> {
                val revision by app.e2ee.revision.collectAsState()
                val b by produceState(SealedThumbs.cache.get(a.id), a.id, revision) { if (value == null) value = SealedThumbs.of(app, a, roomId) }
                b?.let { Image(it.asImageBitmap(), a.filename, fill, contentScale = ContentScale.Crop) }
                    ?: Icon(Icons.Filled.Lock, null, tint = H.TextSoft, modifier = Modifier.size(if (small) 16.dp else 24.dp))
            }
            else -> {
                // One size for the grid and the strip, so the picture is read once.
                val request = remember(a.id) { ImageRequest.Builder(context).data(app.store.server + "/api/attachments/" + a.id).size(360).crossfade(true).build() }
                AsyncImage(model = request, contentDescription = a.filename, contentScale = ContentScale.Crop, modifier = fill)
            }
        }
        if (video && !small) Row(
            Modifier.align(Alignment.BottomEnd).padding(5.dp).clip(RoundedCornerShape(50)).background(Color.Black.copy(alpha = 0.6f)).padding(start = 3.dp, end = if (length > 0) 7.dp else 3.dp, top = 1.dp, bottom = 1.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Filled.PlayArrow, "Video", Modifier.size(15.dp), tint = Color.White)
            if (length > 0) Text(callTimer(length), style = H.tiny.copy(color = Color.White))
        }
    }
}

/** Small pictures of sealed photos, kept for the session: opening one again costs a download. */
private object SealedThumbs {
    val cache = android.util.LruCache<String, android.graphics.Bitmap>(120)

    suspend fun of(app: org.hearth.messenger.HearthApp, a: Attachment, roomId: String): android.graphics.Bitmap? = try {
        val bytes = clearBytes(app, a, roomId)
        withContext(Dispatchers.Default) {
            bytes?.let { b ->
                val size = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
                android.graphics.BitmapFactory.decodeByteArray(b, 0, b.size, size)
                val by = (minOf(size.outWidth, size.outHeight) / 360).coerceAtLeast(1).takeHighestOneBit()
                android.graphics.BitmapFactory.decodeByteArray(b, 0, b.size, android.graphics.BitmapFactory.Options().apply { inSampleSize = by })
            }
        }?.also { cache.put(a.id, it) }
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }
}

/** The word and colour on a file's badge; the same as the desktop's. */
private fun badge(name: String): Pair<String, Color> {
    val ext = name.substringAfterLast('.', "").uppercase().takeIf { it.length in 1..4 } ?: "FILE"
    return ext to when (ext) {
        "PDF" -> Color(0xFFD9534F)
        "ZIP", "RAR", "7Z", "GZ", "TAR" -> Color(0xFFB9820B)
        "DOC", "DOCX", "ODT", "RTF" -> Color(0xFF3B6FE0)
        "XLS", "XLSX", "CSV", "ODS", "GPX" -> Color(0xFF2E8E46)
        else -> Color(0xFF5E707D)
    }
}

@Composable
private fun FileRow(m: RoomMediaItem, from: String, save: Save, onSave: () -> Unit, onOpen: () -> Unit) {
    val (word, fill) = badge(m.filename)
    Row(Modifier.fillMaxWidth().hearthClick(onOpen).padding(horizontal = 4.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Box(Modifier.size(36.dp, 40.dp).clip(RoundedCornerShape(5.dp)).background(fill), contentAlignment = Alignment.Center) {
            Text(word, style = H.tiny.copy(color = Color.White, fontWeight = FontWeight.SemiBold), maxLines = 1)
        }
        Column(Modifier.weight(1f)) {
            Text(m.filename.ifBlank { "File" }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = H.bold)
            Text("${fileSize(m.size)} · $from", style = H.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        HearthIconButton(onSave) {
            when {
                save.busy == m.id -> HearthSpinner(size = 20.dp)
                save.done == m.id -> Icon(Icons.Filled.Check, "Saved", tint = H.Section)
                else -> Icon(Icons.Filled.Download, "Save", tint = H.Section)
            }
        }
    }
}
