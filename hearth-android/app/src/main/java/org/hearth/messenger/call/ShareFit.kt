package org.hearth.messenger.call

import android.util.Log
import io.livekit.android.room.track.CustomVideoPreset
import io.livekit.android.room.track.VideoCaptureParameter
import io.livekit.android.room.track.VideoEncoding
import java.util.concurrent.atomic.AtomicInteger
import livekit.org.webrtc.VideoFrame
import livekit.org.webrtc.VideoProcessor
import livekit.org.webrtc.VideoSink

/** A shared screen goes out in this size too. Whoever has a slow line gets it from the call server; the whole one wouldn't get through. */
internal val SMALL_SHARE = CustomVideoPreset(VideoCaptureParameter(960, 540, 15), VideoEncoding(450_000, 15))

/**
 * How big my shared screen goes out. WebRTC never makes a shared screen smaller, so on a slow line a video or a game came out as a few
 * pictures a second. Here a screen that moves gets smaller until its pictures get through, and one that stands still goes out whole, so that
 * text stays readable. "Sharp text" always goes out whole. The same rule and numbers are in the desktop app (sharefit.rs).
 */
class ShareFit : VideoProcessor {
    /** Pictures a second that go out at most. Android gives as many as the screen draws. */
    @Volatile var fps = 60
    /** Off: always whole. */
    @Volatile var on = true
    private val taken = AtomicInteger()
    @Volatile private var size = SIZES[0]
    @Volatile private var sink: VideoSink? = null

    private var level = 0
    private var choppy = 0
    private var good = 0
    private var patience = PATIENCE
    private var sinceTry: Int? = null
    private var busy = 0
    private var moving = false
    private var lastAt = 0L
    private var lastSent = 0L
    private var lastLine = 0.0
    /** My line still goes up, so a larger size that didn't fit may fit soon. */
    private var growing = false

    override fun setSink(sink: VideoSink?) { this.sink = sink }
    override fun onCapturerStarted(success: Boolean) = Unit
    override fun onCapturerStopped() = Unit

    override fun onFrameCaptured(frame: VideoFrame) {
        taken.incrementAndGet()
        val to = sink ?: return
        val part = size
        if (part == 1.0) { to.onFrame(frame); return }
        val b = frame.buffer
        val small = b.cropAndScale(0, 0, b.width, b.height, even(b.width * part), even(b.height * part))
        val out = VideoFrame(small, frame.rotation, frame.timestampNs)
        try { to.onFrame(out) } finally { out.release() }
    }

    private fun even(n: Double) = (n.toInt() and 1.inv()).coerceAtLeast(2)

    /** About once a second. [sent]: all pictures encoded so far in the whole size. [line]: what WebRTC thinks my line takes. */
    fun look(now: Long, sent: Long, line: Double) {
        val rise = line / lastLine.coerceAtLeast(1.0)
        // WebRTC goes up by at most 8 % a second, or in jumps after a test, for as long as nothing gets stuck.
        growing = rise > 1.05
        lastLine = line
        val (at, before) = lastAt to lastSent
        lastAt = now; lastSent = sent
        val captured = taken.getAndSet(0)
        if (at == 0L || now <= at) return
        val per = 1000.0 / (now - at)
        val out = (sent - before) * per
        if (unknown(captured * per, out, rise)) { choppy = 0; return }
        val was = size
        size = if (on) step(captured * per, out) else SIZES[0]
        if (size != was) Log.i("Call", "screen share: ${sent - before} of $captured pictures got out, now ${(size * 100).toInt()}% of its size")
    }

    /**
     * Whether these pictures say nothing about my line. The whole size isn't sent while everybody watching gets the small one, and every line
     * looks slow at first, while WebRTC still finds out what it takes ([rise]: this second's against the last one's).
     */
    internal fun unknown(all: Double, sent: Double, rise: Double) = all >= MOVES && sent < all * ENOUGH &&
        (sent == 0.0 || rise > 1.1 || (rise > 1.05 && sent > all * ENOUGH / 2))

    /** Both in pictures a second. Android only gives a new picture when something on the screen changed, so few of them mean it stands still. */
    internal fun step(all: Double, sent: Double): Double {
        val captured = all.coerceAtMost(fps.toDouble())
        sinceTry = sinceTry?.plus(1)
        busy = if (captured >= MOVES) busy + 1 else 0
        if (busy >= 2) moving = true else if (captured < STILL) moving = false
        if (!moving) { choppy = 0; return SIZES[0] }
        if (sent < captured * ENOUGH) {
            good = 0
            if (++choppy >= CHOPPY_LOOKS && level < SIZES.lastIndex) {
                level++; choppy = 0
                // The larger size didn't fit after all: wait longer before the next try.
                patience = if ((sinceTry ?: PATIENCE) < PATIENCE && !growing) (patience * 2).coerceIn(PATIENCE, PATIENCE_MOST) else FIRST_TRY
                sinceTry = null
            }
        } else {
            choppy = 0
            if (++good >= patience && level > 0) { level--; good = 0; sinceTry = 0 }
        }
        return SIZES[level]
    }

    private companion object {
        val SIZES = doubleArrayOf(1.0, 2.0 / 3, 0.5)
        const val ENOUGH = 0.7
        const val CHOPPY_LOOKS = 2
        /** The first seconds of a share are always slow, whatever the line. */
        const val FIRST_TRY = 4
        const val PATIENCE = 15
        const val PATIENCE_MOST = 300
        const val MOVES = 8.0
        const val STILL = 5.0
    }
}
