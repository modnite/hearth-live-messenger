package org.hearth.messenger.ui.send

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * What is done to a photo before it goes, kept apart from the picture itself so everything can be undone. The desktop app has the same
 * rules in photo_edit.rs: change both together.
 *
 * Points are in the picture's own space: its longer side is 1 long, whatever its size in pixels. The "frame" is the picture after turning
 * and flipping, straightened and enlarged just enough to have no empty corners; the crop is a part of the frame, from 0 to 1.
 */
data class Pt(val x: Float, val y: Float)

data class Box(val l: Float, val t: Float, val r: Float, val b: Float) {
    val w get() = r - l
    val h get() = b - t
    companion object { val Full = Box(0f, 0f, 1f, 1f) }
}

/** x' = a·x + c·y + e, y' = b·x + d·y + f */
data class Affine(val a: Float, val b: Float, val c: Float, val d: Float, val e: Float, val f: Float) {
    fun map(p: Pt) = Pt(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    /** This one after [o]. */
    operator fun times(o: Affine) = Affine(
        a * o.a + c * o.b, b * o.a + d * o.b, a * o.c + c * o.d, b * o.c + d * o.d, a * o.e + c * o.f + e, b * o.e + d * o.f + f,
    )
    fun inverse(): Affine {
        val det = a * d - b * c
        return Affine(d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det)
    }
    /** How much longer a line gets. */
    val scale get() = hypot(a, b)

    companion object {
        fun move(x: Float, y: Float) = Affine(1f, 0f, 0f, 1f, x, y)
        fun scale(x: Float, y: Float = x) = Affine(x, 0f, 0f, y, 0f, 0f)
        fun turn(degrees: Float): Affine {
            val r = degrees * PI.toFloat() / 180
            return Affine(cos(r), sin(r), -sin(r), cos(r), 0f, 0f)
        }
    }
}

enum class HideKind { Pixels, Blur, Black }

sealed interface Mark
/** Lines drawn on the picture: a pen stroke, an arrow (shaft and head), a box or a ring. */
data class Ink(val lines: List<List<Pt>>, val closed: Boolean, val width: Float, val color: Int, val marker: Boolean = false) : Mark
/** A covered part: four corners. */
data class Hide(val corners: List<Pt>, val kind: HideKind) : Mark
/** Words, always upright, centred on [at]. [size] is the letter size. */
data class Words(val at: Pt, val text: String, val size: Float, val color: Int, val boxed: Boolean) : Mark

data class PhotoEdit(
    /** The picture's size, the longer side 1. */
    val w: Float, val h: Float,
    /** Quarter turns clockwise, then a flip left to right, then the straightening, clockwise. */
    val quarter: Int = 0, val flip: Boolean = false, val angle: Float = 0f,
    val crop: Box = Box.Full,
    val marks: List<Mark> = emptyList(),
) {
    val frameW get() = if (quarter % 2 == 0) w else h
    val frameH get() = if (quarter % 2 == 0) h else w
    val untouched get() = quarter == 0 && !flip && angle == 0f && crop == Box.Full && marks.isEmpty()

    /** From the picture's space to the frame's, both with the same unit. */
    fun toFrame(): Affine {
        val r = abs(angle) * PI.toFloat() / 180
        val long = max(frameW / frameH, frameH / frameW)
        val cover = cos(r) + long * sin(r)
        return Affine.move(frameW / 2, frameH / 2) * Affine.scale(cover) * Affine.turn(angle) *
            Affine.scale(if (flip) -1f else 1f, 1f) * Affine.turn(90f * quarter) * Affine.move(-w / 2, -h / 2)
    }

    fun turnLeft() = copy(
        // seen in a mirror, a turn goes the other way
        quarter = (quarter + if (flip) 1 else 3) % 4,
        crop = Box(crop.t, 1 - crop.r, crop.b, 1 - crop.l),
    )

    fun flipped() = copy(flip = !flip, angle = -angle, crop = Box(1 - crop.r, crop.t, 1 - crop.l, crop.b))

    /** The largest crop of [ratio] (longer side to shorter, lying the way the frame lies) around the middle; null is the whole frame. */
    fun cropTo(ratio: Float?): PhotoEdit {
        if (ratio == null) return copy(crop = Box.Full)
        val want = if (frameW >= frameH) ratio else 1 / ratio
        val have = frameW / frameH
        val cw = if (have > want) want / have else 1f
        val ch = if (have > want) 1f else have / want
        return copy(crop = Box((1 - cw) / 2, (1 - ch) / 2, (1 + cw) / 2, (1 + ch) / 2))
    }
}

/** Which part of the crop is held: -1 the left/top side, 1 the right/bottom side, 0 neither; both 0 moves it. */
data class Grip(val x: Int, val y: Int)

/** The crop after dragging [grip] by ([dx], [dy]) of the frame. [ratio] (width to height, in frame parts) is kept when given. */
fun dragCrop(c: Box, grip: Grip, dx: Float, dy: Float, ratio: Float?): Box {
    val least = 0.08f
    if (grip.x == 0 && grip.y == 0) {
        val x = dx.coerceIn(-c.l, 1 - c.r)
        val y = dy.coerceIn(-c.t, 1 - c.b)
        return Box(c.l + x, c.t + y, c.r + x, c.b + y)
    }
    var l = c.l; var t = c.t; var r = c.r; var b = c.b
    if (grip.x < 0) l = (l + dx).coerceIn(0f, r - least)
    if (grip.x > 0) r = (r + dx).coerceIn(l + least, 1f)
    if (grip.y < 0) t = (t + dy).coerceIn(0f, b - least)
    if (grip.y > 0) b = (b + dy).coerceIn(t + least, 1f)
    if (ratio == null) return Box(l, t, r, b)
    // The side that was dragged leads; the other follows, as far as the frame goes.
    var w = if (grip.x != 0) r - l else (b - t) * ratio
    val roomW = if (grip.x < 0) c.r else if (grip.x > 0) 1 - c.l else 2 * min((c.l + c.r) / 2, 1 - (c.l + c.r) / 2)
    val roomH = if (grip.y < 0) c.b else if (grip.y > 0) 1 - c.t else 2 * min((c.t + c.b) / 2, 1 - (c.t + c.b) / 2)
    w = min(w, min(roomW, roomH * ratio))
    val h = w / ratio
    if (grip.x < 0) l = c.r - w else if (grip.x > 0) { l = c.l } else l = (c.l + c.r) / 2 - w / 2
    if (grip.y < 0) t = c.b - h else if (grip.y > 0) { t = c.t } else t = (c.t + c.b) / 2 - h / 2
    return Box(l, t, l + w, t + h)
}

/** An arrow from [from] to its point at [to], with a head that suits its thickness. */
fun arrow(from: Pt, to: Pt, width: Float): List<List<Pt>> {
    val dir = atan2(to.y - from.y, to.x - from.x)
    val head = max(width * 3.6f, 0.02f).coerceAtMost(max(hypot(to.x - from.x, to.y - from.y) * 0.6f, width))
    fun barb(turn: Float) = Pt(to.x - head * cos(dir + turn), to.y - head * sin(dir + turn))
    return listOf(listOf(from, to), listOf(barb(0.6f), to, barb(-0.6f)))
}

/** The four corners of the box between two opposite ones. */
fun corners(a: Pt, b: Pt) = listOf(Pt(a.x, a.y), Pt(b.x, a.y), Pt(b.x, b.y), Pt(a.x, b.y))

fun ring(a: Pt, b: Pt): List<Pt> = (0 until 64).map {
    val r = it * 2 * PI.toFloat() / 64
    Pt((a.x + b.x) / 2 + (b.x - a.x) / 2 * cos(r), (a.y + b.y) / 2 + (b.y - a.y) / 2 * sin(r))
}

/** Steps back and forward through a photo's edits. */
class EditHistory(start: PhotoEdit) {
    private var states = listOf(start)
    private var at = 0
    val now get() = states[at]
    val canUndo get() = at > 0
    val canRedo get() = at < states.lastIndex
    fun push(e: PhotoEdit) { if (e != now) { states = states.take(at + 1) + e; at++ } }
    fun undo() { if (canUndo) at-- }
    fun redo() { if (canRedo) at++ }
    fun copy() = EditHistory(now).also { it.states = states; it.at = at }
}

/** How many cells the longer side of a picture has under Pixels and Blur: coarse enough that letters and faces cannot be made out. */
const val HideCells = 48

/** The colours to draw with, the same on every client. */
val InkColours = listOf(0xFFFFFFFF, 0xFF1B1F23, 0xFFE5383B, 0xFFFF9F1C, 0xFFFFD60A, 0xFF2E9E4A, 0xFF2F93C4, 0xFF8A5CC2).map { it.toInt() }
/** Slider places (0 to 100) to sizes in the picture's space, before a crop makes them smaller. */
fun inkWidth(place: Int) = 0.003f + 0.022f * place / 100
fun wordSize(place: Int) = 0.025f + 0.125f * place / 100
fun wordPlace(size: Float) = Math.round((size - 0.025f) / 0.125f * 100).coerceIn(0, 100)
