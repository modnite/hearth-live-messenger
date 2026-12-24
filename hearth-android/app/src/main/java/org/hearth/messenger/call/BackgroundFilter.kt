package org.hearth.messenger.call

import kotlin.math.max
import kotlin.math.min

/** What stands behind you in a call: your room, your room blurred, or one plain colour. */
enum class CallBackground(val key: String, val label: String) {
    Off("off", "Off"), Blur("blur", "Blur"), Remove("remove", "Remove");

    companion object {
        /** What can stand there instead of the room (ARGB). The same colours as on Windows and Linux. */
        val Colours = listOf(0xFF2F6F94, 0xFF3D5A4A, 0xFF6A4F73, 0xFF8A5A3C, 0xFF39434D, 0xFFE6EAED).map { it.toInt() }
        fun of(key: String?) = entries.firstOrNull { it.key == key } ?: Off
    }
}

/** Finds the person: [find] gets an upright [SIZE] x [SIZE] picture (R G B, 0 to 1) and fills in how sure it is of each spot, 0 to 1. */
interface PersonFinder : AutoCloseable {
    fun find(rgb: FloatArray, mask: FloatArray)
    companion object { const val SIZE = 256 }
}

/**
 * Blurs or removes the room in one camera picture, on the processor. The picture is the one the call sends: three planes (brightness, and colour
 * at half size) without padding, lying the way the camera sits in the phone ([apply]'s rotation says how to turn it upright). The desktop app does
 * the same in hearth-call/src/background.rs.
 */
class BackgroundFilter(private val finder: PersonFinder) : AutoCloseable {
    private val n = PersonFinder.SIZE
    private val rgb = FloatArray(n * n * 3)
    private val found = FloatArray(n * n)
    /** Eased from picture to picture, so the edge does not flicker. */
    private val mask = FloatArray(n * n)
    private var known = false
    private var key = 0L

    // The picture made small (sw x sh): brightness, colours, and how much of the person is there.
    private var sw = 0
    private var sh = 0
    private var sy = FloatArray(0)
    private var su = FloatArray(0)
    private var sv = FloatArray(0)
    private var sm = FloatArray(0)
    private var room = FloatArray(0)
    private var spare = FloatArray(0)

    private var averageMs = 0f
    private var skipped = false

    /** False: it could not, and the picture still shows the room, so it must not go anywhere. */
    fun apply(y: ByteArray, u: ByteArray, v: ByteArray, w: Int, h: Int, rotation: Int, what: CallBackground, colour: Int): Boolean {
        if (what == CallBackground.Off) return true
        if (w < 32 || h < 32) return false
        val began = System.nanoTime()
        val half = max(1, min(w, h) / 360) // the colours are at half size already
        val f = half * 2
        val now = (w.toLong() shl 32) or (h.toLong() shl 12) or rotation.toLong()
        if (now != key) { key = now; known = false; resize(w / f, h / f) }
        val cw = (w + 1) / 2
        val ch = (h + 1) / 2
        shrink(y, w, f, sy); shrink(u, cw, half, su); shrink(v, cw, half, sv)
        // On a phone that can't keep up, the person is looked for in every second picture only.
        val reuse = averageMs > SLOW_MS && !skipped && known
        skipped = reuse
        if (!reuse && !findPerson(rotation)) return false
        maskToSmall(rotation)
        if (what == CallBackground.Blur) blur() else {
            val r = colour shr 16 and 255
            val g = colour shr 8 and 255
            val b = colour and 255
            sy.fill(16f + 0.257f * r + 0.504f * g + 0.098f * b)
            su.fill(128f - 0.148f * r - 0.291f * g + 0.439f * b)
            sv.fill(128f + 0.439f * r - 0.368f * g - 0.071f * b)
        }
        blend(y, w, h, f, sy); blend(u, cw, ch, half, su); blend(v, cw, ch, half, sv)
        if (!reuse) {
            val ms = (System.nanoTime() - began) / 1e6f
            averageMs = if (averageMs == 0f) ms else averageMs * 0.9f + ms * 0.1f
        }
        return true
    }

    override fun close() = finder.close()

    private fun resize(w: Int, h: Int) {
        sw = w; sh = h
        sy = FloatArray(w * h); su = FloatArray(w * h); sv = FloatArray(w * h); sm = FloatArray(w * h); room = FloatArray(w * h); spare = FloatArray(w * h)
    }

    /** Averages f x f squares of a plane. */
    private fun shrink(from: ByteArray, w: Int, f: Int, to: FloatArray) {
        val share = 1f / (f * f)
        val sums = IntArray(sw)
        for (row in 0 until sh) {
            sums.fill(0)
            for (k in 0 until f) {
                var at = (row * f + k) * w
                for (x in 0 until sw) {
                    var s = 0
                    for (i in 0 until f) s += from[at++].toInt() and 255
                    sums[x] += s
                }
            }
            for (x in 0 until sw) to[row * sw + x] = sums[x] * share
        }
    }

    private fun findPerson(rotation: Int): Boolean {
        // The finder looks at the whole picture, upright, pressed into a square.
        for (ty in 0 until n) for (tx in 0 until n) {
            val ux = (tx + 0.5f) / n
            val uy = (ty + 0.5f) / n
            val bx = when (rotation) { 90 -> uy; 180 -> 1 - ux; 270 -> 1 - uy; else -> ux }
            val by = when (rotation) { 90 -> 1 - ux; 180 -> 1 - uy; 270 -> ux; else -> uy }
            val at = min((by * sh).toInt(), sh - 1) * sw + min((bx * sw).toInt(), sw - 1)
            val l = 1.164f * (sy[at] - 16f)
            val u = su[at] - 128f
            val v = sv[at] - 128f
            val o = (ty * n + tx) * 3
            rgb[o] = ((l + 1.596f * v) / 255f).coerceIn(0f, 1f)
            rgb[o + 1] = ((l - 0.392f * u - 0.813f * v) / 255f).coerceIn(0f, 1f)
            rgb[o + 2] = ((l + 2.017f * u) / 255f).coerceIn(0f, 1f)
        }
        finder.find(rgb, found)
        if (found.any { !it.isFinite() }) { known = false; return false }
        if (!known) { found.copyInto(mask); known = true; return true }
        for (i in mask.indices) {
            val step = found[i] - mask[i]
            // Follow real movement at once, ease the small wobble of the edge.
            mask[i] += step * (0.45f + (if (step < 0) -step else step) * 0.55f)
        }
        return true
    }

    private fun maskToSmall(rotation: Int) {
        for (y in 0 until sh) for (x in 0 until sw) {
            val bx = (x + 0.5f) / sw
            val by = (y + 0.5f) / sh
            val ux = when (rotation) { 90 -> 1 - by; 180 -> 1 - bx; 270 -> by; else -> bx }
            val uy = when (rotation) { 90 -> bx; 180 -> 1 - by; 270 -> 1 - bx; else -> by }
            val px = (ux * n - 0.5f).coerceIn(0f, n - 1f)
            val py = (uy * n - 0.5f).coerceIn(0f, n - 1f)
            val x0 = px.toInt()
            val y0 = py.toInt()
            val x1 = min(x0 + 1, n - 1)
            val y1 = min(y0 + 1, n - 1)
            val up = mask[y0 * n + x0] + (mask[y0 * n + x1] - mask[y0 * n + x0]) * (px - x0)
            val low = mask[y1 * n + x0] + (mask[y1 * n + x1] - mask[y1 * n + x0]) * (px - x0)
            // A firmer edge than the finder gives.
            val t = ((up + (low - up) * (py - y0) - 0.35f) / 0.5f).coerceIn(0f, 1f)
            sm[y * sw + x] = t * t * (3 - 2 * t)
        }
    }

    /** Blurs the room only: the person does not smear into it as a glow. */
    private fun blur() {
        for (i in sm.indices) {
            // A trace is kept so a spot deep inside the person still has a colour.
            val r = max(1 - sm[i], 0.002f)
            room[i] = r
            sy[i] *= r; su[i] *= r; sv[i] *= r
        }
        soften(sy); soften(su); soften(sv); soften(room)
        for (i in room.indices) {
            val k = 1f / room[i]
            sy[i] *= k; su[i] *= k; sv[i] *= k
        }
    }

    private fun soften(p: FloatArray) {
        val r = max(2, min(sw, sh) / 24)
        repeat(2) { averageAndTurn(p, spare, sw, sh, r); averageAndTurn(spare, p, sh, sw, r) }
    }

    /** Averages every spot with r neighbours each side along its row, writing rows as columns. */
    private fun averageAndTurn(from: FloatArray, to: FloatArray, w: Int, h: Int, r: Int) {
        val share = 1f / (2 * r + 1)
        for (y in 0 until h) {
            val row = y * w
            var sum = 0f
            for (k in -r..r) sum += from[row + k.coerceIn(0, w - 1)]
            for (x in 0 until w) {
                to[x * h + y] = max(sum * share, 1e-6f)
                sum += from[row + min(x + r + 1, w - 1)] - from[row + max(x - r, 0)]
            }
        }
    }

    /** Lays the person over the new room, in one plane of the full picture. Whole numbers only: this runs for every pixel. */
    private fun blend(p: ByteArray, w: Int, h: Int, f: Int, back: FloatArray) {
        val left = IntArray(w)
        val part = IntArray(w)
        for (x in 0 until w) {
            val at = ((x + 0.5f) / f - 0.5f).coerceIn(0f, sw - 1f)
            left[x] = min(at.toInt(), sw - 2)
            part[x] = ((at - left[x]) * 256).toInt()
        }
        val backs = IntArray(sw)
        val masks = IntArray(sw)
        for (y in 0 until h) {
            val at = ((y + 0.5f) / f - 0.5f).coerceIn(0f, sh - 1f)
            val top = min(at.toInt(), sh - 2) * sw
            val fy = at - top / sw
            for (x in 0 until sw) {
                backs[x] = ((back[top + x] + (back[top + sw + x] - back[top + x]) * fy) * 256).toInt()
                masks[x] = ((sm[top + x] + (sm[top + sw + x] - sm[top + x]) * fy) * 256 + 0.5f).toInt()
            }
            val row = y * w
            for (x in 0 until w) {
                val i = left[x]
                val m0 = masks[i]
                val m1 = masks[i + 1]
                if (m0 >= 256 && m1 >= 256) continue // all person
                val m = m0 + ((m1 - m0) * part[x] shr 8)
                val b = backs[i] + ((backs[i + 1] - backs[i]) * part[x] shr 8)
                val own = (p[row + x].toInt() and 255) shl 8
                p[row + x] = ((b * 256 + (own - b) * m + 32768) shr 16).coerceIn(0, 255).toByte()
            }
        }
    }

    private companion object { const val SLOW_MS = 24f }
}
