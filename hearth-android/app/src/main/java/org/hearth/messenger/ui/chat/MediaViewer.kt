package org.hearth.messenger.ui.chat

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.ChatBubble
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Download
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.size.Scale
import coil.request.CachePolicy
import coil.compose.AsyncImage
import coil.compose.AsyncImagePainter
import coil.compose.rememberAsyncImagePainter
import coil.request.ImageRequest
import coil.size.Size
import java.io.File
import java.io.OutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.HearthApp
import org.hearth.messenger.data.Attachment
import org.hearth.messenger.data.RoomMediaItem
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthSpinner
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.ViewerButton
import org.hearth.messenger.ui.hearth.hearthClick

/** How much of the top and bottom the viewer's bars take from what it shows. */
private val TopBar = 64.dp
private val StripBar = 70.dp

/** Who shared something: "You", or the name this chat knows them by. */
fun sharedBy(app: HearthApp, item: RoomMediaItem): String = when {
    item.userId.isBlank() -> ""
    item.userId == app.repo.me.value?.id -> "You"
    else -> app.repo.userName(item.userId)
}

/**
 * What was shared in a chat, full screen over it: photos and videos one after another (swipe, the arrow keys, or a tap in the strip along
 * the bottom), and PDFs and texts on their own. The desktop viewer is the same (viewer.rs). [media] is the browser's list when it was
 * opened from there; opened from a message, the list is loaded behind it and the neighbours appear when it is here.
 */
@Composable
fun MediaViewer(roomId: String, start: RoomMediaItem, media: RoomMedia? = null, onShowInChat: ((String) -> Unit)? = null, onClose: () -> Unit) {
    val app = LocalContext.current.hearth
    if (!kindOf(app, start.attachment).visual) {
        FullScreenDialog(onClose) {
            Box(Modifier.fillMaxSize().background(Color(0xFF2A2E33))) {
                Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top)).padding(top = TopBar)) {
                    DocumentPage(start, roomId)
                }
                ViewerTop(start, roomId, start.filename.ifBlank { "File" }, listOf(sharedBy(app, start), dayOf(start.createdAt)).filter { it.isNotBlank() }.joinToString(", "), onShowInChat, onClose)
            }
        }
        return
    }

    val list = media ?: remember(roomId) { RoomMedia(app, roomId) }
    val revision by app.e2ee.revision.collectAsState()
    val visual = remember(list.items, revision) { list.items.filter { kindOf(app, it.attachment).visual } }
    val found = visual.any { it.id == start.id }
    val pages = if (found) visual else listOf(start)
    // Opened from further back in the chat than the first page: go on until it turns up.
    LaunchedEffect(found, list.items.size, list.more) { if (!found && list.more && !list.failed) list.load() }

    FullScreenDialog(onClose) {
        val scope = rememberCoroutineScope()
        val latest by rememberUpdatedState(pages)
        val pager = rememberPagerState(initialPage = pages.indexOfFirst { it.id == start.id }.coerceAtLeast(0)) { latest.size }
        // The one on screen, by id: when the list arrives around it, the pager is put back on it.
        var current by remember { mutableStateOf(start.id) }
        LaunchedEffect(pages) {
            val at = pages.indexOfFirst { it.id == current }
            if (at >= 0 && at != pager.currentPage) pager.scrollToPage(at)
        }
        LaunchedEffect(pager.settledPage, pages) {
            // only a page the list and the pager agree on counts as a move
            if (!pager.isScrollInProgress) pages.getOrNull(pager.settledPage)?.let { if (found || it.id == start.id) current = it.id }
            if (found && pager.settledPage > pages.size - 12 && list.more && !list.failed) list.load()
        }
        val item = pages.getOrNull(pager.currentPage) ?: start
        val video = kindOf(app, item.attachment) == MediaKind.Video
        var bars by remember { mutableStateOf(true) }
        var zoomed by remember { mutableStateOf(false) }
        var mouse by remember { mutableStateOf(false) }
        fun step(by: Int) {
            val to = pager.currentPage + by
            if (to in pages.indices) scope.launch { pager.animateScrollToPage(to) }
        }
        val focus = remember { FocusRequester() }
        LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
        val strip = pages.size > 1
        Box(
            Modifier.fillMaxSize().background(Color.Black).focusRequester(focus)
                .onPreviewKeyEvent { e ->
                    if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    when (e.key) {
                        Key.DirectionLeft -> { step(-1); true }
                        Key.DirectionRight -> { step(1); true }
                        Key.Escape -> { onClose(); true }
                        else -> false
                    }
                }
                .focusable()
                // A mouse (DeX) cannot swipe: it gets arrows.
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) { val e = awaitPointerEvent(PointerEventPass.Initial); mouse = e.changes.any { it.type == PointerType.Mouse } }
                    }
                },
        ) {
            Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
                HorizontalPager(
                    pager, Modifier.fillMaxSize(), userScrollEnabled = !zoomed, beyondViewportPageCount = 1, pageSpacing = 16.dp,
                    key = { latest.getOrNull(it)?.id ?: "gone-$it" },
                ) { page ->
                    val m = pages.getOrNull(page) ?: return@HorizontalPager
                    val here = page == pager.settledPage && m.id == item.id
                    if (kindOf(app, m.attachment) == MediaKind.Video) {
                        Box(Modifier.fillMaxSize().padding(top = if (bars) TopBar else 0.dp, bottom = if (strip && bars) StripBar else 0.dp)) {
                            VideoPage(m.attachment, roomId, here, bars, { if (here) bars = it }, 0.dp)
                        }
                    } else {
                        PhotoPage(m.attachment, roomId, here, onTap = { bars = !bars }, onZoom = { if (here) zoomed = it }, Modifier.fillMaxSize())
                    }
                }
            }
            AnimatedVisibility(bars, enter = fadeIn(), exit = fadeOut()) {
                ViewerTop(item, roomId, sharedBy(app, item), timeOf(item.createdAt), onShowInChat, onClose)
            }
            if (mouse && bars) {
                val side = Modifier.windowInsetsPadding(WindowInsets.safeDrawing).padding(12.dp)
                if (pager.currentPage > 0) ViewerButton({ step(-1) }, Modifier.align(Alignment.CenterStart).then(side)) { Icon(Icons.AutoMirrored.Filled.KeyboardArrowLeft, "Newer", Modifier.size(28.dp)) }
                if (pager.currentPage < pages.lastIndex) ViewerButton({ step(1) }, Modifier.align(Alignment.CenterEnd).then(side)) { Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, "Older", Modifier.size(28.dp)) }
            }
            if (strip) AnimatedVisibility(bars, Modifier.align(Alignment.BottomCenter), enter = fadeIn(), exit = fadeOut()) {
                Strip(pages, pager.currentPage, roomId) { i -> scope.launch { pager.scrollToPage(i) } }
            }
        }
    }
}

private fun timeOf(t: Long) = if (t <= 0) "" else SimpleDateFormat("d MMMM yyyy, HH:mm", Locale.getDefault()).format(Date(t))
private fun dayOf(t: Long) = if (t <= 0) "" else SimpleDateFormat("d MMMM yyyy", Locale.getDefault()).format(Date(t))

/** Close, who shared it and when, "show in chat" and save. */
@Composable
private fun ViewerTop(item: RoomMediaItem, roomId: String, title: String, line: String, onShowInChat: ((String) -> Unit)?, onClose: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.45f))
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top))
            .height(TopBar).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ViewerButton(onClose) { Icon(Icons.Filled.Close, "Close") }
        Column(Modifier.weight(1f)) {
            if (title.isNotBlank()) Text(title, style = H.body.copy(color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (line.isNotBlank()) Text(line, style = H.small.copy(color = Color.White.copy(alpha = 0.7f)), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (onShowInChat != null && item.messageId.isNotBlank()) ViewerButton({ onShowInChat(item.messageId) }) { Icon(Icons.Filled.ChatBubble, "Show in chat", Modifier.size(19.dp)) }
        SaveButton(item, roomId)
    }
}

/** Saves to the phone: photos and videos into the gallery, files into Downloads. It turns into a tick when the file is there. */
@Composable
private fun SaveButton(item: RoomMediaItem, roomId: String) {
    val context = LocalContext.current
    val save = rememberSave(roomId)
    ViewerButton({ save.start(context, item) }) {
        when {
            save.busy == item.id -> HearthSpinner(size = 20.dp, color = Color.White, track = Color.White.copy(alpha = 0.25f))
            save.done == item.id -> Icon(Icons.Filled.Check, "Saved")
            else -> Icon(Icons.Filled.Download, "Save")
        }
    }
    save.failed?.let { org.hearth.messenger.ui.hearth.HearthDialog(title = it, confirm = "OK", showCancel = false, onConfirm = {}, onDismiss = { save.failed = null }) }
}

/** Saving one shared thing at a time; the viewer's button and the file list's use it. */
class Save(private val start: (Context, RoomMediaItem) -> Unit) {
    var busy by mutableStateOf<String?>(null)
    var done by mutableStateOf<String?>(null)
    var failed by mutableStateOf<String?>(null)
    fun start(context: Context, item: RoomMediaItem) { if (busy == null) start.invoke(context, item) }
}

@Composable
fun rememberSave(roomId: String): Save {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    // Before Android 10 an app may not add to the gallery without access to all files, so there the person picks the place.
    val waiting = remember { arrayOfNulls<RoomMediaItem>(1) }
    val holder = remember { arrayOfNulls<Save>(1) }
    fun run(item: RoomMediaItem, write: suspend () -> Unit) {
        val s = holder[0] ?: return
        scope.launch {
            s.busy = item.id
            try {
                write()
                s.done = item.id
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                s.failed = "It could not be saved."
            } finally {
                s.busy = null
            }
        }
    }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri: Uri? ->
        val item = waiting[0]
        waiting[0] = null
        if (uri != null && item != null) run(item) { withContext(Dispatchers.IO) { app.contentResolver.openOutputStream(uri)!!.use { copyTo(app, item.attachment, roomId, it) } } }
    }
    return remember(roomId) {
        Save { _, item ->
            if (Build.VERSION.SDK_INT >= 29) run(item) { saveToPhone(app, item.attachment, roomId) }
            else { waiting[0] = item; pick.launch(item.filename.ifBlank { item.id }) }
        }.also { holder[0] = it }
    }
}

/** A plain file goes straight from the server to where it is saved; only a sealed one has to be held whole to be opened. */
internal suspend fun copyTo(app: HearthApp, a: Attachment, roomId: String, out: OutputStream) {
    if (a.encrypted != 0) out.write(clearBytes(app, a, roomId) ?: error("no key"))
    else {
        val request = okhttp3.Request.Builder().url(app.store.server + "/api/attachments/" + a.id).build()
        app.client.newCall(request).execute().use { r ->
            check(r.isSuccessful) { "HTTP ${r.code}" }
            r.body!!.byteStream().copyTo(out)
        }
    }
}

@androidx.annotation.RequiresApi(29)
private suspend fun saveToPhone(app: HearthApp, a: Attachment, roomId: String) = withContext(Dispatchers.IO) {
    val mime = realMime(app, a).ifBlank { "application/octet-stream" }
    val (table, folder) = when (kindOf(app, a)) {
        MediaKind.Photo -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI to Environment.DIRECTORY_PICTURES + "/Hearth"
        MediaKind.Video -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI to Environment.DIRECTORY_MOVIES + "/Hearth"
        else -> MediaStore.Downloads.EXTERNAL_CONTENT_URI to Environment.DIRECTORY_DOWNLOADS
    }
    val about = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, File(a.filename).name.ifBlank { a.id })
        put(MediaStore.MediaColumns.MIME_TYPE, mime)
        put(MediaStore.MediaColumns.RELATIVE_PATH, folder)
        put(MediaStore.MediaColumns.IS_PENDING, 1)
    }
    val uri = app.contentResolver.insert(table, about) ?: error("no place to save it")
    try {
        app.contentResolver.openOutputStream(uri)!!.use { copyTo(app, a, roomId, it) }
        app.contentResolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
    } catch (e: Throwable) {
        runCatching { app.contentResolver.delete(uri, null, null) }
        throw e
    }
}

/** A photo or GIF, fitted. Pinch, double tap or the mouse wheel zooms; zoomed in, a drag moves it instead of turning the page. */
@Composable
private fun PhotoPage(a: Attachment, roomId: String, here: Boolean, onTap: () -> Unit, onZoom: (Boolean) -> Unit, modifier: Modifier) {
    val context = LocalContext.current
    val app = context.hearth
    var tries by remember { mutableIntStateOf(0) }
    val revision by app.e2ee.revision.collectAsState()
    // A sealed picture is fetched and opened here; a plain one the image loader reads by its address (and keeps).
    var sealed by remember(a.id) { mutableStateOf<ByteArray?>(null) }
    var failed by remember(a.id) { mutableStateOf(false) }
    if (a.encrypted != 0) LaunchedEffect(a.id, tries, revision) {
        if (sealed != null) return@LaunchedEffect
        failed = false
        sealed = try { clearBytes(app, a, roomId) } catch (e: CancellationException) { throw e } catch (e: Exception) { null }
        failed = sealed == null
    }
    val data: Any? = if (a.encrypted != 0) sealed else app.store.server + "/api/attachments/" + a.id
    // Made for the screen it is on (a bigger one would be shrunk again while drawing, which looks rough), and in full once it is zoomed into.
    val screen = context.resources.displayMetrics
    val request = remember(data, tries, screen.widthPixels, screen.heightPixels) { ImageRequest.Builder(context).data(data).size(Size(screen.widthPixels, screen.heightPixels)).scale(Scale.FIT).crossfade(true).build() }
    val painter = rememberAsyncImagePainter(request)
    val broken = failed || (data != null && painter.state is AsyncImagePainter.State.Error)

    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    val zoomChanged by rememberUpdatedState(onZoom)
    val tapped by rememberUpdatedState(onTap)
    fun zoomTo(s: Float, o: Offset) { scale = s; offset = if (s == 1f) Offset.Zero else o; zoomChanged(s > 1f) }
    LaunchedEffect(here) { if (!here) zoomTo(1f, Offset.Zero) }
    Box(
        modifier
            .pointerInput(Unit) { coroutineScope {
                fun held(o: Offset, s: Float) = Offset(o.x.coerceIn(-size.width * (s - 1) / 2, size.width * (s - 1) / 2), o.y.coerceIn(-size.height * (s - 1) / 2, size.height * (s - 1) / 2))
                // Keeps the point under the fingers (or the mouse) where it is.
                fun around(at: Offset, by: Float, pan: Offset) {
                    val s = (scale * by).coerceIn(1f, 6f)
                    val from = at - Offset(size.width / 2f, size.height / 2f)
                    zoomTo(s, held((offset - from) * (s / scale) + from + pan, s))
                }
                launch {
                    detectTapGestures(onDoubleTap = { at -> if (scale > 1f) zoomTo(1f, Offset.Zero) else around(at, 2.5f, Offset.Zero) }, onTap = { tapped() })
                }
                launch {
                    awaitPointerEventScope {
                        while (true) {
                            val e = awaitPointerEvent()
                            if (e.type == PointerEventType.Scroll) {
                                val c = e.changes.first()
                                around(c.position, if (c.scrollDelta.y < 0) 1.2f else 1 / 1.2f, Offset.Zero)
                                c.consume()
                            }
                        }
                    }
                }
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val e = awaitPointerEvent()
                        val fingers = e.changes.count { it.pressed }
                        // One finger on a fitted picture belongs to the pager.
                        if (fingers > 1 || (scale > 1f && fingers == 1)) {
                            val by = e.calculateZoom()
                            val pan = e.calculatePan()
                            if (by != 1f || pan != Offset.Zero) {
                                around(e.calculateCentroid(useCurrent = false), by, pan)
                                e.changes.forEach { if (it.positionChanged()) it.consume() }
                            }
                        }
                    } while (e.changes.any { it.pressed })
                }
            } },
        contentAlignment = Alignment.Center,
    ) {
        if (broken) ViewerNote(if (a.encrypted != 0) "This was sent encrypted, and this phone doesn't have the key yet." else "It could not be downloaded.", "Try again") { tries++ }
        else {
            val zoomed = Modifier.fillMaxSize().graphicsLayer(scaleX = scale, scaleY = scale, translationX = offset.x, translationY = offset.y)
            Image(painter, a.filename, zoomed, contentScale = ContentScale.Fit)
            if (scale > 1f) {
                val full = remember(data, tries) { ImageRequest.Builder(context).data(data).size(Size(4096, 4096)).memoryCachePolicy(CachePolicy.DISABLED).build() }
                AsyncImage(full, null, zoomed, contentScale = ContentScale.Fit)
            }
            if (data == null || painter.state is AsyncImagePainter.State.Loading) HearthSpinner(size = 36.dp, color = Color.White, track = Color.White.copy(alpha = 0.2f))
        }
    }
}

/** What went wrong, in the middle of the dark, with one thing to do about it. */
@Composable
internal fun ViewerNote(text: String, action: String, onAction: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(32.dp), verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text, style = H.body.copy(color = Color.White.copy(alpha = 0.85f), textAlign = androidx.compose.ui.text.style.TextAlign.Center))
        PillButton(action, onClick = onAction)
    }
}

/** The ones around the one on screen; it stays in the middle. */
@Composable
private fun Strip(pages: List<RoomMediaItem>, current: Int, roomId: String, onPick: (Int) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().background(Color.Black.copy(alpha = 0.45f)).windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))) {
        val state = rememberLazyListState(current)
        val at by rememberUpdatedState(current)
        val last by rememberUpdatedState(pages.lastIndex)
        val pick by rememberUpdatedState(onPick)
        LaunchedEffect(current, pages.size) {
            if (kotlin.math.abs(state.firstVisibleItemIndex - current) > 20) state.scrollToItem(current) else state.animateScrollToItem(current)
        }
        LazyRow(
            state = state,
            // A mouse wheel moves through them, one for each notch; a touchpad's small moves add up to one. The desktop viewer does the same.
            modifier = Modifier.fillMaxWidth().height(StripBar).pointerInput(Unit) {
                awaitPointerEventScope {
                    var turned = 0f
                    var to = 0
                    var asked = 0L
                    while (true) {
                        val e = awaitPointerEvent(PointerEventPass.Initial)
                        if (e.type != PointerEventType.Scroll) continue
                        val c = e.changes.first()
                        val by = if (kotlin.math.abs(c.scrollDelta.y) >= kotlin.math.abs(c.scrollDelta.x)) c.scrollDelta.y else c.scrollDelta.x
                        c.consume()
                        if (by * turned < 0) turned = 0f
                        turned += by
                        val steps = turned.toInt()
                        if (steps == 0) continue
                        turned = 0f
                        // The pager is a moment behind quick turns: those count on from the one last asked for.
                        val from = if (c.uptimeMillis - asked < 300) to else at
                        to = (from + steps).coerceIn(0, last)
                        asked = c.uptimeMillis
                        if (to != from) pick(to)
                    }
                }
            },
            contentPadding = PaddingValues(horizontal = ((maxWidth - 46.dp) / 2).coerceAtLeast(0.dp)),
            horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            itemsIndexed(pages, key = { _, m -> m.id }) { i, m ->
                val on = i == current
                Box(
                    Modifier.size(46.dp).then(if (on) Modifier.border(2.dp, Color.White, RoundedCornerShape(7.dp)).padding(3.dp) else Modifier)
                        .clip(RoundedCornerShape(5.dp)).alpha(if (on) 1f else 0.6f).hearthClick({ onPick(i) }),
                ) { MediaThumb(m, roomId, small = true) }
            }
        }
    }
}
