package org.hearth.messenger.call

import kotlin.math.max
import kotlin.math.min

/**
 * How large everyone's camera picture is drawn on this phone right now, and so which of the three sizes a camera is sent in is worth having: a big one
 * costs the same to receive and unpack in a small tile as over the whole screen, and the sender makes it only if somebody asks for it.
 */
class PictureSizes {
    enum class Size { Small, Middle, Full }

    private class Tile(val who: String, val lines: Int)
    private val tiles = HashMap<Any, Tile>()
    private val asked = HashMap<String, Size>()
    private val lessSince = HashMap<String, Long>()

    /** [tile] shows [who] with this many lines. */
    fun shown(tile: Any, who: String, lines: Int) { tiles[tile] = Tile(who, lines) }
    fun gone(tile: Any) { tiles.remove(tile) }

    /** What [who] is asked for now: more at once, less only after [WAIT_MS], so a layout that changes back and forth does not make pictures jump. */
    fun look(who: String, visible: Boolean, now: Long): Size {
        val lines = if (visible) tiles.values.filter { it.who == who }.maxOfOrNull { it.lines } ?: 0 else 0
        val want = when { lines <= SMALL -> Size.Small; lines <= MIDDLE -> Size.Middle; else -> Size.Full }
        val have = asked[who]
        if (have == null || want >= have) { lessSince.remove(who); asked[who] = want; return want }
        if (now - lessSince.getOrPut(who) { now } < WAIT_MS) return have
        lessSince.remove(who)
        asked[who] = want
        return want
    }

    fun forget() { asked.clear(); lessSince.clear() }

    companion object {
        const val WAIT_MS = 5_000L
        // The sizes have 180, 360 and 720 lines. A little enlarging does not show.
        private const val SMALL = 200
        private const val MIDDLE = 420

        /** The lines (the shorter side) of a picture with this shape drawn into [w] x [h]: over all of it, or whole inside it. */
        fun lines(w: Int, h: Int, ratio: Float, fill: Boolean): Int {
            if (w <= 0 || h <= 0) return 0
            if (ratio <= 0f) return min(w, h)
            val width = if (fill) max(w.toFloat(), h * ratio) else min(w.toFloat(), h * ratio)
            return min(width, width / ratio).toInt()
        }
    }
}
