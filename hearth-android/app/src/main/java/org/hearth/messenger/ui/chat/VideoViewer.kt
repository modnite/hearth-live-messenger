package org.hearth.messenger.ui.chat

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.util.Log
import android.util.LruCache
import android.view.ViewGroup
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import kotlinx.coroutines.delay
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthSpinner
import org.hearth.messenger.ui.hearth.ViewerButton
import org.hearth.messenger.ui.callTimer
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.PlayerView
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.hearth.messenger.HearthApp
import org.hearth.messenger.data.Attachment
import org.hearth.messenger.hearth
import org.hearth.messenger.media.ChannelIo
import org.hearth.messenger.media.Native
import org.hearth.messenger.media.SoftPlayer
import org.hearth.messenger.media.WebFile
import org.hearth.messenger.media.softStill

private const val TAG = "VideoViewer"

/** What a video needs to be played or shown: where it can be read from, found out once. */
sealed interface VideoSource {
    data class Remote(val url: String) : VideoSource
    data class Local(val file: File) : VideoSource
}

/** A video from an encrypted chat is fetched as ciphertext and opened here with the group key; the clear copy only ever lives in the app's cache. */
suspend fun videoSource(app: HearthApp, a: Attachment, roomId: String): VideoSource? =
    if (a.encrypted == 0) VideoSource.Remote(app.store.server + "/api/attachments/" + a.id)
    else {
        val file = File(app.cacheDir, "videos").also { it.mkdirs() }.resolve(a.id + ".mp4")
        if (file.exists() && file.length() > 0L) VideoSource.Local(file)
        else {
            // The viewer is already open and black; show the transfer instead of a bare spinner.
            val relay = org.hearth.messenger.ui.Transfers.start(a.id)
            try {
                withContext(Dispatchers.IO) {
                    runCatching {
                        val clear = app.e2ee.openFile(roomId, a.envelope, app.api.downloadAttachment(a.id, relay::report)) ?: return@runCatching null
                        file.writeBytes(clear)
                        VideoSource.Local(file)
                    }.getOrNull()
                }
            } finally {
                relay.close()
                org.hearth.messenger.ui.Transfers.finish(a.id)
            }
        }
    }

/** A still from the first moments of a video, and how long it runs. Kept for the session so a chat scrolls without fetching again. */
object VideoThumbs {
    class Thumb(val bitmap: Bitmap?, val durationMs: Long)

    private val cache = LruCache<String, Thumb>(120)

    suspend fun of(app: HearthApp, a: Attachment): Thumb? {
        cache.get(a.id)?.let { return it }
        return withContext(Dispatchers.IO) {
            val own = runCatching {
                val retriever = MediaMetadataRetriever()
                try {
                    retriever.setDataSource(app.store.server + "/api/attachments/" + a.id, mapOf("Cookie" to "hearth_session=" + app.store.cookie))
                    val duration = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
                    val frame = retriever.getFrameAtTime(500_000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    val scaled = frame?.let {
                        val k = 640f / maxOf(it.width, it.height)
                        if (k < 1f) Bitmap.createScaledBitmap(it, (it.width * k).toInt().coerceAtLeast(1), (it.height * k).toInt().coerceAtLeast(1), true) else it
                    }
                    Thumb(scaled, duration)
                } finally {
                    retriever.release()
                }
            }.getOrNull()
            // what the phone can't read, the app's own library may
            val thumb = own?.takeIf { it.bitmap != null }
                ?: runCatching { softStill(WebFile(app.client, app.store.server + "/api/attachments/" + a.id, a.size).open(), 640) }.getOrNull()?.let { Thumb(it.first, it.second) }
                ?: own
            thumb?.also { cache.put(a.id, it) }
        }
    }
}

/**
 * One video in the viewer. It is only opened while it is the one on screen ([active]); beside it, it is its first picture. A tap shows
 * or hides the controls, which the viewer's own bars follow ([controls]), and they step aside by themselves while it plays.
 */
@OptIn(UnstableApi::class)
@Composable
fun VideoPage(attachment: Attachment, roomId: String, active: Boolean, controls: Boolean, onControls: (Boolean) -> Unit, bottomInset: Dp) {
    val app = LocalContext.current.hearth
    if (!active) {
        val thumb by produceState<VideoThumbs.Thumb?>(null, attachment.id) { if (attachment.encrypted == 0) value = VideoThumbs.of(app, attachment) }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            thumb?.bitmap?.let { androidx.compose.foundation.Image(it.asImageBitmap(), attachment.filename, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.Fit) }
        }
        return
    }
    val context = LocalContext.current
    val view = androidx.compose.ui.platform.LocalView.current
    val latestControls by androidx.compose.runtime.rememberUpdatedState(onControls)
    var tries by remember { mutableIntStateOf(0) }
    var failed by remember { mutableStateOf(false) }
    val source by produceState<VideoSource?>(null, attachment.id, tries) {
        failed = false
        value = videoSource(app, attachment, roomId)
        failed = value == null
    }
    val player = remember {
        ExoPlayer.Builder(context)
            // The app's own HTTP client, so the request carries the sign-in cookie and the server can answer byte ranges (seeking).
            .setMediaSourceFactory(DefaultMediaSourceFactory(OkHttpDataSource.Factory(app.client)))
            .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true)
            .setHandleAudioBecomingNoisy(true)
            .build()
    }
    DisposableEffect(source) {
        when (val s = source) {
            is VideoSource.Remote -> player.setMediaItem(MediaItem.fromUri(s.url))
            is VideoSource.Local -> player.setMediaItem(MediaItem.fromUri(Uri.fromFile(s.file)))
            null -> return@DisposableEffect onDispose { }
        }
        player.prepare()
        player.playWhenReady = true
        onDispose { }
    }
    // A prepare failure or a suppressed player used to look exactly like a dead button:
    // black screen, no audio, controller still offering play. Say what happened instead.
    val playError = remember { mutableStateOf<PlaybackException?>(null) }
    val suppression = remember { mutableStateOf(0) }
    // Plays instead of the phone's own player once that one turned out not to know the format.
    var soft by remember { mutableStateOf<SoftPlayer?>(null) }
    fun takeOver(): Boolean {
        val from = source
        if (soft != null) return true
        if (!Native.ready || from == null) return false
        player.stop()
        val open: () -> org.hearth.messenger.media.MediaIo = when (from) {
            is VideoSource.Remote -> WebFile(app.client, from.url, attachment.size).let { f -> { f.open() } }
            is VideoSource.Local -> { { ChannelIo.of(from.file) } }
        }
        soft = SoftPlayer(context.applicationContext, 1280, open)
        return true
    }
    DisposableEffect(Unit) { onDispose { soft?.release() } }
    DisposableEffect(player) {
        val listener = object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) {
                Log.e(TAG, "playback failed: ${error.errorCodeName}: ${error.message}", error)
                // 2xxx is reading the file: another player would not get further
                val network = error.errorCode in PlaybackException.ERROR_CODE_IO_UNSPECIFIED until PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED
                if (network || !takeOver()) playError.value = error
            }

            /** A picture or a sound the phone has no decoder for is no error to its player: it just leaves it out. */
            override fun onTracksChanged(tracks: Tracks) {
                if (tracks.isEmpty) return
                val picture = tracks.isTypeSupported(C.TRACK_TYPE_VIDEO, true)
                val sound = !tracks.containsType(C.TRACK_TYPE_AUDIO) || tracks.isTypeSupported(C.TRACK_TYPE_AUDIO, true)
                if (!picture || !sound) takeOver()
            }

            override fun onPlaybackSuppressionReasonChanged(reason: Int) {
                Log.w(TAG, "playback suppressed: reason=$reason")
                suppression.value = reason
            }
        }
        player.addListener(listener)
        onDispose { player.removeListener(listener) }
    }
    DisposableEffect(Unit) { onDispose { player.release() } }
    // Hearth's own controls over the picture: a tap shows or hides them, and they step aside on their own while the video plays.
    var playing by remember { mutableStateOf(false) }
    var position by remember { mutableLongStateOf(0L) }
    var length by remember { mutableLongStateOf(0L) }
    LaunchedEffect(player) {
        while (true) {
            val s = soft
            if (s != null) {
                playing = s.playing
                position = s.position
                length = s.length
            } else {
                playing = player.isPlaying || (player.playWhenReady && player.playbackState == Player.STATE_BUFFERING)
                position = player.currentPosition.coerceAtLeast(0L)
                length = player.duration.takeIf { it > 0 } ?: 0L
            }
            delay(200)
        }
    }
    LaunchedEffect(controls, playing) { if (controls && playing) { delay(2600); latestControls(false) } }
    LaunchedEffect(playing) { if (!playing) latestControls(true) }
        Box(Modifier.fillMaxSize()) {
            AndroidView(
                factory = { ctx ->
                    PlayerView(ctx).apply {
                        layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                        this.player = player
                        useController = false
                        setKeepScreenOn(true)
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )
            soft?.let { s ->
                androidx.compose.runtime.DisposableEffect(s) {
                    view.keepScreenOn = true
                    onDispose { view.keepScreenOn = false }
                }
                s.picture?.let { b ->
                    Box(Modifier.fillMaxSize().background(Color.Black)) {
                        androidx.compose.foundation.Image(remember(b) { b.asImageBitmap() }, null, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.Fit)
                    }
                }
            }
            val latestShown by androidx.compose.runtime.rememberUpdatedState(controls)
            Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { latestControls(!latestShown) } })
            val ready = source != null && playError.value == null && soft?.failed != true
            androidx.compose.animation.AnimatedVisibility(ready && controls, Modifier.fillMaxSize(), enter = fadeIn(), exit = fadeOut()) {
                Box(Modifier.fillMaxSize()) {
                    ViewerButton({ val s = soft; if (s != null) s.toggle() else if (player.isPlaying) player.pause() else { if (player.playbackState == Player.STATE_ENDED) player.seekTo(0); player.play() }; latestControls(true) }, Modifier.align(Alignment.Center), size = 64.dp) {
                        Icon(if (playing) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (playing) "Pause" else "Play", Modifier.size(34.dp))
                    }
                    Row(
                        Modifier.align(Alignment.BottomCenter).padding(bottom = bottomInset).fillMaxWidth()
                            .background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.55f))))
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Text(callTimer(position), style = H.small.copy(color = Color.White))
                        Scrubber(if (length > 0) position.toFloat() / length else 0f, Modifier.weight(1f)) { f -> soft?.seek((f * length).toLong()) ?: player.seekTo((f * length).toLong()); position = (f * length).toLong(); latestControls(true) }
                        Text(callTimer(length), style = H.small.copy(color = Color.White.copy(alpha = 0.75f)))
                    }
                }
            }
            if (failed) ViewerNote(if (attachment.encrypted != 0) "This was sent encrypted, and this phone doesn't have the key yet." else "It could not be downloaded.", "Try again") { tries++ }
            else if (source == null) {
                val download = org.hearth.messenger.ui.Transfers.downloads[attachment.id]
                if (download != null && download.total > 0L) {
                    Column(
                        Modifier.align(Alignment.Center).fillMaxWidth().padding(horizontal = 40.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        org.hearth.messenger.ui.TransferBar(
                            (download.done.toFloat() / download.total.toFloat()).coerceIn(0f, 1f),
                            Modifier.fillMaxWidth(),
                            track = Color.White.copy(alpha = 0.25f),
                            fill = Color.White,
                        )
                        Spacer(Modifier.height(8.dp))
                        Text(
                            "${org.hearth.messenger.ui.fileSize(download.done)} of ${org.hearth.messenger.ui.fileSize(download.total)}",
                            style = H.small.copy(color = Color.White.copy(alpha = 0.8f)),
                        )
                    }
                } else HearthSpinner(Modifier.align(Alignment.Center), size = 36.dp, color = Color.White, track = Color.White.copy(alpha = 0.2f))
            }
            if (playError.value != null || soft?.failed == true) {
                Text(
                    "This video could not be played.",
                    style = H.body.copy(color = Color.White.copy(alpha = 0.85f)),
                    modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = bottomInset + 64.dp, start = 24.dp, end = 24.dp),
                )
            }
            if (soft == null && playError.value == null && suppression.value != 0) {
                Text(
                    "Paused while a call or another app has the sound.",
                    style = H.body.copy(color = Color.White.copy(alpha = 0.85f)),
                    modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = bottomInset + 64.dp, start = 24.dp, end = 24.dp),
                )
            }
        }
}

/** The video's seek bar: a thin white track with an accent fill and a round knob; tap or drag anywhere on it. */
@Composable
private fun Scrubber(fraction: Float, modifier: Modifier = Modifier, onSeek: (Float) -> Unit) {
    var widthPx by remember { mutableIntStateOf(1) }
    val f = fraction.coerceIn(0f, 1f)
    Box(
        modifier.height(28.dp).onSizeChanged { widthPx = it.width.coerceAtLeast(1) }
            .pointerInput(Unit) { detectTapGestures { o -> onSeek((o.x / widthPx).coerceIn(0f, 1f)) } }
            .pointerInput(Unit) { detectHorizontalDragGestures { change, _ -> onSeek((change.position.x / widthPx).coerceIn(0f, 1f)) } },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(Color.White.copy(alpha = 0.3f)))
        Box(Modifier.fillMaxWidth(f).height(4.dp).clip(RoundedCornerShape(2.dp)).background(H.Accent))
        Box(Modifier.offset(x = with(LocalDensity.current) { (widthPx * f).toDp() } - 7.dp).size(14.dp).clip(CircleShape).background(Color.White))
    }
}
