package org.hearth.messenger.media

import android.content.Context
import android.graphics.Bitmap
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/** Plays a video with the app's own library, for the ones the phone has no decoder for. The sound is the clock, as in the desktop app. */
class SoftPlayer(context: Context, private val side: Int, private val source: () -> MediaIo) {
    var playing by mutableStateOf(true)
        private set
    /** Milliseconds. */
    var position by mutableLongStateOf(0L)
        private set
    var length by mutableLongStateOf(0L)
        private set
    var picture by mutableStateOf<Bitmap?>(null)
        private set
    var failed by mutableStateOf(false)
        private set

    private sealed interface Cmd {
        data object Toggle : Cmd
        data object Pause : Cmd
        data object Stop : Cmd
        data class Seek(val to: Double) : Cmd
    }

    private val commands = LinkedBlockingQueue<Cmd>()
    private val audio = context.getSystemService(AudioManager::class.java)
    private val attributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build()
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attributes)
        .setOnAudioFocusChangeListener { if (it < 0) commands.add(Cmd.Pause) }.build()

    init {
        Thread({
            try { run() } catch (e: Exception) { Log.e("SoftPlayer", "stopped", e); failed = true }
            audio.abandonAudioFocusRequest(focus)
        }, "soft-video").start()
    }

    fun toggle() { commands.add(Cmd.Toggle) }
    fun pause() { commands.add(Cmd.Pause) }
    fun seek(ms: Long) { commands.add(Cmd.Seek(ms / 1000.0)) }
    fun release() { commands.add(Cmd.Stop) }

    /** The time the video is at: the sound's place, or the phone's clock for a video without sound. */
    private interface Clock {
        fun now(): Double
        fun play()
        fun pause()
        fun seek(to: Double)
        fun close() {}
    }

    private class Wall : Clock {
        private var base = 0.0
        private var since = 0L
        override fun now() = base + if (since == 0L) 0.0 else (SystemClock.elapsedRealtimeNanos() - since) / 1e9
        override fun play() { if (since == 0L) since = SystemClock.elapsedRealtimeNanos() }
        override fun pause() { base = now(); since = 0L }
        override fun seek(to: Double) { base = to; if (since != 0L) since = SystemClock.elapsedRealtimeNanos() }
    }

    /** Feeds the sound to the speaker on its own thread, silence where there is none, so that it can be the clock from start to end. */
    private inner class Speaker(private val track: Track) : Clock {
        private val out = AudioTrack.Builder().setAudioAttributes(attributes)
            .setAudioFormat(AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build())
            .setBufferSizeInBytes(maxOf(AudioTrack.getMinBufferSize(RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT), RATE / 5 * 4))
            .build()
        private val lock = Object()
        private var base = 0.0
        private var on = false
        private var closed = false
        private var fresh = 0 // goes up with every seek, so that sound read before one is thrown away

        private val feeder = Thread({
            val b = ShortArray(2048)
            var at = b.size
            var of = 0
            while (true) {
                synchronized(lock) {
                    while (!on && !closed) lock.wait()
                    if (closed) return@Thread
                    if (of != fresh) { of = fresh; at = b.size }
                    if (at >= b.size) {
                        val n = track.sound(b).coerceAtLeast(0)
                        b.fill(0, n * 2)
                        at = 0
                    }
                    at += out.write(b, at, b.size - at, AudioTrack.WRITE_NON_BLOCKING).coerceAtLeast(0)
                }
                if (at < b.size) Thread.sleep(10)
            }
        }, "soft-sound").apply { start() }

        override fun now() = synchronized(lock) { base + (out.playbackHeadPosition.toLong() and 0xffffffffL) / RATE.toDouble() }
        override fun play() { synchronized(lock) { on = true; out.play(); lock.notifyAll() } }
        override fun pause() { synchronized(lock) { on = false; out.pause() } }
        override fun seek(to: Double) {
            synchronized(lock) {
                out.pause()
                out.flush() // the place starts from nothing again
                base = to
                track.seek(to)
                fresh++
                if (on) out.play()
            }
        }
        override fun close() {
            synchronized(lock) { closed = true; lock.notifyAll() }
            feeder.join()
            out.release()
            track.close()
        }
    }

    private fun run() {
        val video = Track.open(source(), threads = Runtime.getRuntime().availableProcessors().coerceIn(1, 6)) ?: run { failed = true; return }
        var clock: Clock = Wall()
        try {
            length = (video.length * 1000).toLong()
            Track.open(source(), sound = true)?.let { t -> clock = runCatching { Speaker(t) }.getOrElse { t.close(); Wall() } }
            play(video, clock)
        } finally {
            clock.close()
            video.close()
        }
    }

    private fun play(video: Track, clock: Clock) {
        // one is on screen, one may still be on its way out, one is being drawn
        val ring = arrayOfNulls<Bitmap>(3)
        var turn = 0
        fun show() {
            video.draw(side) { w, h ->
                turn = (turn + 1) % ring.size
                ring[turn]?.takeIf { it.width == w && it.height == h } ?: Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).also { ring[turn] = it }
            }?.let { picture = it }
        }

        var on = true
        var ended = false
        var find: Double? = 0.0 // after a seek, pictures before this are decoded but not shown
        var due = video.next() // the time of the decoded picture waiting to be shown; below 0 at the end
        if (due < 0) { failed = true; return }
        audio.requestAudioFocus(focus)
        while (true) {
            val now = clock.now()
            val wait = when {
                find != null -> 0L
                !on || ended -> 60_000L
                due < 0 -> 20L
                else -> ((due - now) * 1000).toLong().coerceIn(0L, 50L)
            }
            val cmd = if (wait == 0L) commands.poll() else commands.poll(wait, TimeUnit.MILLISECONDS)
            var go: Double? = null
            when (cmd) {
                Cmd.Stop -> return
                Cmd.Pause -> { on = false; clock.pause(); playing = false }
                Cmd.Toggle -> {
                    on = !on
                    playing = on
                    if (!on) clock.pause()
                    else {
                        audio.requestAudioFocus(focus)
                        if (ended) go = 0.0 else clock.play()
                    }
                }
                is Cmd.Seek -> {
                    // while dragging, only the last place counts
                    var to: Cmd.Seek = cmd
                    while (commands.peek() is Cmd.Seek) to = commands.poll() as Cmd.Seek
                    go = to.to
                }
                null -> {}
            }
            if (go != null) {
                clock.pause()
                clock.seek(go)
                video.hurry(false)
                video.seek(go)
                due = video.next()
                find = go
                ended = false
                position = (go * 1000).toLong()
                continue
            }
            if (cmd != null) continue
            find?.let { to ->
                if (due >= 0 && due + 0.001 < to) {
                    val t = video.next()
                    // past the last picture the last one stays
                    due = if (t < 0) to else t
                    return@let
                }
                if (due >= 0) { show(); due = video.next() }
                find = null
                if (on) clock.play()
            }
            if (find != null || !on || ended) continue
            val at = clock.now()
            position = (at * 1000).toLong()
            if (due >= 0 && due <= at) {
                video.hurry(at - due > LATE)
                // a late picture is left out when the next one is due too, but now and then one is shown
                val was = due
                if (at - was < LATE || SystemClock.elapsedRealtime() - shown > 200) { show(); shown = SystemClock.elapsedRealtime() }
                due = video.next()
                length = maxOf(length, (was * 1000).toLong())
            } else if (due < 0 && position >= length) {
                ended = true
                on = false
                clock.pause()
                position = length
                playing = false
            }
        }
    }

    private var shown = 0L

    private companion object {
        const val RATE = 48000
        /** Seconds the picture may fall behind the sound before pictures are left out. */
        const val LATE = 0.25
    }
}
