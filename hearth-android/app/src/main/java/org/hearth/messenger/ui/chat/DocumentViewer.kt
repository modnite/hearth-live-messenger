package org.hearth.messenger.ui.chat

import android.graphics.Bitmap
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.RoomMediaItem
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthSpinner

/** Longer texts open in another app. */
private const val TextMax = 1 shl 20

private sealed interface Doc {
    class Pdf(val file: PdfFile) : Doc
    class Words(val parts: List<String>) : Doc
    class Failed(val why: String) : Doc
}

/** An open PDF. Android's renderer has one page open at a time and is not safe to call from two threads. */
private class PdfFile(private val file: File) {
    private val fd = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    private val pdf = try { PdfRenderer(fd) } catch (e: Exception) { fd.close(); throw e }
    private val lock = Mutex()
    private var closed = false

    /** Width over height of every page. */
    val shapes: List<Float> = (0 until pdf.pageCount).map { i -> pdf.openPage(i).use { it.width.toFloat() / it.height.coerceAtLeast(1) } }

    suspend fun draw(page: Int, width: Int): Bitmap? = withContext(Dispatchers.IO) {
        lock.withLock {
            if (closed) return@withLock null
            runCatching {
                pdf.openPage(page).use { p ->
                    val w = width.coerceIn(1, 3000)
                    val h = (w / shapes[page]).toInt().coerceIn(1, 6000)
                    Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { it.eraseColor(android.graphics.Color.WHITE); p.render(it, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY) }
                }
            }.getOrNull()
        }
    }

    suspend fun close() = withContext(Dispatchers.IO) {
        lock.withLock { closed = true; runCatching { pdf.close() }; runCatching { fd.close() }; file.delete(); Unit }
    }
}

/** A PDF's pages or a text file, below the viewer's top bar. */
@Composable
internal fun DocumentPage(item: RoomMediaItem, roomId: String) {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    val a = item.attachment
    var doc by remember(item.id) { mutableStateOf<Doc?>(null) }
    LaunchedEffect(item.id) {
        doc = try {
            if (kindOf(app, a) == MediaKind.Text && a.size > TextMax) Doc.Failed("This text is too long to show here.")
            else {
                val bytes = clearBytes(app, a, roomId)
                when {
                    bytes == null -> Doc.Failed("This was sent encrypted, and this phone doesn't have the key yet.")
                    kindOf(app, a) == MediaKind.Pdf -> withContext(Dispatchers.IO) {
                        val file = File.createTempFile("page", ".pdf", context.cacheDir)
                        runCatching { file.writeBytes(bytes); Doc.Pdf(PdfFile(file)) }.getOrElse { file.delete(); Doc.Failed("This PDF can't be shown here.") }
                    }
                    else -> withContext(Dispatchers.Default) { Doc.Words(bytes.decodeToString().removePrefix("\uFEFF").replace("\r", "").split('\n').chunked(30).map { it.joinToString("\n") }) }
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Doc.Failed("It could not be downloaded.")
        }
    }
    DisposableEffect(item.id) {
        onDispose { (doc as? Doc.Pdf)?.let { d -> CoroutineScope(Dispatchers.IO).launch { d.file.close() } } }
    }
    when (val d = doc) {
        null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { HearthSpinner(size = 36.dp, color = Color.White, track = Color.White.copy(alpha = 0.2f)) }
        is Doc.Failed -> ViewerNote(d.why, "Open with another app") { scope.launch { openFile(context, a, roomId) { doc = Doc.Failed(it) } } }
        is Doc.Words -> SelectionContainer {
            LazyColumn(
                Modifier.fillMaxSize().padding(horizontal = 14.dp).background(Color.White),
                contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 18.dp, bottom = 40.dp),
            ) { items(d.parts) { Text(it, style = H.body.copy(color = Color(0xFF333333))) } }
        }
        is Doc.Pdf -> Pages(d.file)
    }
}

/** The pages one under another; a pinch makes them wider than the screen. */
@Composable
private fun Pages(pdf: PdfFile) {
    val list = rememberLazyListState()
    val sideways = rememberScrollState()
    var scale by remember { mutableFloatStateOf(1f) }
    val at by remember { derivedStateOf {
        val info = list.layoutInfo
        info.visibleItemsInfo.lastOrNull { it.offset <= info.viewportEndOffset / 2 }?.index ?: 0
    } }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth
        val density = androidx.compose.ui.platform.LocalDensity.current
        // Drawn again, sharper, once the pinch has settled on a size.
        val sharp by produceState(1f, scale) { kotlinx.coroutines.delay(250); value = scale.coerceAtMost(2.5f) }
        val pixels = with(density) { ((wide - 28.dp).toPx() * sharp).toInt() }
        Box(
            Modifier.fillMaxSize().pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    do {
                        val e = awaitPointerEvent(PointerEventPass.Initial)
                        if (e.changes.count { it.pressed } > 1) {
                            val by = e.calculateZoom()
                            val s = (scale * by).coerceIn(1f, 4f)
                            val grew = s / scale
                            if (grew != 1f) {
                                val c = e.calculateCentroid()
                                scale = s
                                sideways.dispatchRawDelta((sideways.value + c.x) * (grew - 1))
                                list.dispatchRawDelta((list.firstVisibleItemScrollOffset + c.y) * (grew - 1))
                            }
                            e.changes.forEach { it.consume() }
                        }
                    } while (e.changes.any { it.pressed })
                }
            }.horizontalScroll(sideways, enabled = scale > 1f),
        ) {
            LazyColumn(
                Modifier.width(wide * scale).fillMaxHeight(), state = list,
                contentPadding = PaddingValues(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 64.dp), verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(pdf.shapes.size) { i ->
                    val drawn by produceState<Bitmap?>(null, i, pixels) { pdf.draw(i, pixels)?.let { value = it } }
                    Box(Modifier.fillMaxWidth().aspectRatio(pdf.shapes[i].coerceIn(0.05f, 20f)).background(Color.White)) {
                        drawn?.let { Image(it.asImageBitmap(), "Page ${i + 1}", Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds) }
                    }
                }
            }
        }
        Text(
            "${at + 1} of ${pdf.shapes.size}", style = H.small.copy(color = Color.White),
            modifier = Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = 16.dp)
                .clip(RoundedCornerShape(50)).background(Color.Black.copy(alpha = 0.72f)).padding(horizontal = 14.dp, vertical = 5.dp),
        )
    }
}
