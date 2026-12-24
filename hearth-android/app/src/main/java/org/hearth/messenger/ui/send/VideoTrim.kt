package org.hearth.messenger.ui.send

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.view.ViewGroup
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.ui.PlayerView
import kotlin.math.abs
import kotlin.math.max
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.Clip
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.ViewerButton

/** The shortest a clip can be cut to. */
const val LeastClip = 500L

/** The clip after dragging its start or its end to [at]. */
fun dragClip(c: Clip, start: Boolean, at: Long, length: Long): Clip {
    val least = minOf(LeastClip, length)
    return if (start) c.copy(from = at.coerceIn(0, max(0, c.to - least))) else c.copy(to = at.coerceIn(minOf(length, c.from + least), length))
}

/** Length of a video and small frames spread over it, for the film strip. */
suspend fun loadFilm(context: Context, item: Outgoing, frames: Int = 10) = withContext(Dispatchers.IO) {
    runCatching {
        val r = MediaMetadataRetriever()
        try {
            r.setDataSource(context, item.uri)
            val length = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
            if (length > 0) item.ready(length)
            for (i in 0 until frames) {
                val b = r.getFrameAtTime((length * (i + 0.5f) / frames * 1000).toLong(), MediaMetadataRetriever.OPTION_CLOSEST_SYNC) ?: continue
                val k = 160f / max(b.width, b.height)
                val small = Bitmap.createScaledBitmap(b, max(1, (b.width * k).toInt()), max(1, (b.height * k).toInt()), true)
                withContext(Dispatchers.Main) { item.film += small }
            }
        } finally { r.release() }
    }
}

/** The video on the send screen: plays the part that is kept, from its start, silent when the sound is off. */
@Composable
internal fun VideoShown(item: Outgoing, player: ClipPlayer) {
    Box(Modifier.fillMaxSize().semantics { contentDescription = item.name }, contentAlignment = Alignment.Center) {
        AndroidView(
            factory = { ctx ->
                PlayerView(ctx).apply {
                    layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                    this.player = player.exo
                    useController = false
                    setKeepScreenOn(true)
                }
            },
            modifier = Modifier.fillMaxSize(),
        )
        Box(Modifier.fillMaxSize().pointerInput(player) { detectTapGestures { player.toggle() } })
        if (!player.playing) ViewerButton(player::toggle, size = 64.dp) { Icon(Icons.Filled.PlayArrow, "Play", Modifier.size(34.dp)) }
    }
}

/** Plays one waiting video between the ends of its clip. */
class ClipPlayer(context: Context, uri: Uri) {
    val exo: ExoPlayer = ExoPlayer.Builder(context).build().apply { setMediaItem(MediaItem.fromUri(uri)); prepare() }
    var playing by mutableStateOf(false)
        private set
    var at by mutableLongStateOf(0L)
        private set
    private var clip = Clip(0, Long.MAX_VALUE, false)

    fun set(c: Clip) {
        if (c.mute != clip.mute) exo.volume = if (c.mute) 0f else 1f
        clip = c
    }
    fun toggle() {
        if (exo.isPlaying) exo.pause()
        else { if (exo.currentPosition !in clip.from until clip.to - 60) exo.seekTo(clip.from); exo.play() }
        playing = exo.playWhenReady
    }
    /** Shows the picture at an end that is being dragged. */
    fun peek(ms: Long) { exo.pause(); playing = false; exo.seekTo(ms); at = ms }
    fun tick() {
        if (exo.playWhenReady && (exo.currentPosition >= clip.to || exo.playbackState == Player.STATE_ENDED)) { exo.pause(); exo.seekTo(clip.from) }
        playing = exo.playWhenReady
        at = exo.currentPosition
    }
}

@Composable
internal fun rememberClipPlayer(item: Outgoing): ClipPlayer {
    val context = LocalContext.current
    val player = remember(item) { ClipPlayer(context, item.uri) }
    DisposableEffect(player) { onDispose { player.exo.release() } }
    LaunchedEffect(player, item.clip) { item.clip?.let(player::set) }
    LaunchedEffect(player) { while (true) { player.tick(); delay(40) } }
    return player
}

/** The film strip: drag its ends to trim. Under it, how much is kept. */
@Composable
internal fun TrimBar(item: Outgoing, player: ClipPlayer, modifier: Modifier) {
    val clip = item.clip ?: return
    val length = item.length
    val now by rememberUpdatedState(clip)
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Canvas(
            Modifier.fillMaxWidth().height(50.dp).semantics { contentDescription = "Trim" }.pointerInput(item) {
                val edge = 13.dp.toPx()
                fun time(x: Float) = ((x - edge) / (size.width - 2 * edge) * length).toLong()
                fun place(ms: Long) = edge + ms.toFloat() / length * (size.width - 2 * edge)
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    val x = down.position.x
                    val start = abs(x - place(now.from)) <= abs(x - place(now.to))
                    // The finger holds the end where it took it, so nothing jumps.
                    val off = place(if (start) now.from else now.to) - x
                    drag(down.id) { c ->
                        c.consume()
                        item.clip = dragClip(now, start, time(c.position.x + off), length)
                        item.clip?.let { player.peek(if (start) it.from else (it.to - 40).coerceAtLeast(it.from)) }
                    }
                    player.peek(now.from)
                }
            },
        ) {
            val edge = 13.dp.toPx()
            val inner = size.width - 2 * edge
            val round = CornerRadius(7.dp.toPx())
            val film = Path().apply { addRoundRect(RoundRect(Rect(edge, 2.dp.toPx(), size.width - edge, size.height - 2.dp.toPx()), CornerRadius(4.dp.toPx()))) }
            clipPath(film) {
                drawRect(Glass)
                val n = 10
                item.film.forEachIndexed { i, b ->
                    val w = inner / n
                    val h = size.height
                    // each frame fills its place, cut in the middle
                    val k = max(w / b.width, h / b.height)
                    val sw = (w / k).toInt().coerceIn(1, b.width)
                    val sh = (h / k).toInt().coerceIn(1, b.height)
                    drawImage(b.asImageBitmap(), IntOffset((b.width - sw) / 2, (b.height - sh) / 2), IntSize(sw, sh), IntOffset((edge + i * w).toInt(), 0), IntSize(w.toInt() + 1, h.toInt()))
                }
            }
            val a = edge + clip.from.toFloat() / length * inner
            val b = edge + clip.to.toFloat() / length * inner
            drawRect(Color.Black.copy(alpha = 0.65f), Offset(edge, 0f), Size(a - edge, size.height))
            drawRect(Color.Black.copy(alpha = 0.65f), Offset(b, 0f), Size(size.width - edge - b, size.height))
            val line = 3.dp.toPx()
            val frame = Path().apply {
                fillType = PathFillType.EvenOdd
                addRoundRect(RoundRect(Rect(a - edge, 0f, b + edge, size.height), round))
                addRect(Rect(a, line, b, size.height - line))
            }
            drawPath(frame, Color(0xFF2F93C4))
            for (x in listOf(a - edge / 2, b + edge / 2)) drawLine(Color.White, Offset(x, size.height * 0.32f), Offset(x, size.height * 0.68f), 2.dp.toPx(), StrokeCap.Round)
            if (player.playing) {
                val x = edge + player.at.coerceIn(clip.from, clip.to).toFloat() / length * inner
                drawLine(Color.White, Offset(x, 0f), Offset(x, size.height), 2.5.dp.toPx(), StrokeCap.Round)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(5.dp), modifier = Modifier.padding(bottom = 2.dp)) {
            Text(clipTime(clip.to - clip.from), style = H.small.copy(color = Color.White))
            if (item.trimmed) Text("of ${clipTime(length)}", style = H.small.copy(color = Color.White.copy(alpha = 0.63f)))
        }
    }
}

/** 0:10, and under ten seconds 0:04.5. */
fun clipTime(ms: Long): String {
    val tenths = (ms + 50) / 100
    val s = tenths / 10
    return "%d:%02d".format(s / 60, s % 60) + if (s < 10) ".${tenths % 10}" else ""
}
