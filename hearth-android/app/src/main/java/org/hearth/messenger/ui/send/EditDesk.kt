package org.hearth.messenger.ui.send

import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.roundToInt
import org.hearth.messenger.ui.hearth.H

private val Accent = Color(0xFF2F93C4)

/** What a tool holds while it is open: its colour and size, and which words or cover are picked. The edits themselves are the photo's. */
class EditDesk(private val item: Outgoing, val tool: EditTool) {
    val edit get() = item.live!!
    var color by mutableIntStateOf(if (tool == EditTool.Text) InkColours[0] else InkColours[2])
    var pen by mutableStateOf(Pen.Pen)
    var inkPlace by mutableIntStateOf(25)
    var wordsPlace by mutableIntStateOf(30)
    var boxed by mutableStateOf(false)
    var hide by mutableStateOf(HideKind.Pixels)
    var ratio by mutableIntStateOf(0)
    /** The place in the photo's marks of the picked words or cover. */
    var picked by mutableIntStateOf(-1)
    var typing by mutableStateOf(false)
    var zoom by mutableStateOf(Affine.move(0f, 0f))

    private fun set(e: PhotoEdit) { item.live = e }
    fun finish() = item.commit()
    fun undo() { endTyping(); picked = -1; item.undo() }
    fun redo() { endTyping(); picked = -1; item.redo() }

    /** Two fingers came down halfway: what the first had begun never was. */
    fun restore(e: PhotoEdit, pick: Int) { set(e); picked = pick }

    // Crop
    fun angle(a: Float) = set(edit.copy(angle = a))
    fun turnLeft() { set(edit.turnLeft()); if (ratio > 0) set(edit.cropTo(Ratios[ratio].second)); finish() }
    fun flip() { set(edit.flipped()); finish() }
    fun pickRatio(i: Int) { ratio = i; if (i > 0) set(edit.cropTo(Ratios[i].second)); finish() }
    fun crop(to: Box) = set(edit.copy(crop = to))
    /** Width to height of the crop in frame parts, when a shape is picked. */
    val locked: Float? get() = Ratios[ratio].second?.let { r -> (if (edit.frameW >= edit.frameH) r else 1 / r) * edit.frameH / edit.frameW }

    // Marks
    private fun swap(i: Int, m: Mark) = set(edit.copy(marks = edit.marks.toMutableList().also { it[i] = m }))
    val words get() = edit.marks.getOrNull(picked) as? Words
    val cover get() = edit.marks.getOrNull(picked) as? Hide
    fun put(m: Mark) { set(edit.copy(marks = edit.marks + m)); picked = edit.marks.lastIndex }
    fun change(m: Mark) { if (picked in edit.marks.indices) swap(picked, m) }
    /** The stroke in hand, drawn anew as the finger moves. */
    fun stroke(m: Mark, first: Boolean) { if (first) put(m) else change(m) }
    fun drop() { if (picked in edit.marks.indices) set(edit.copy(marks = edit.marks.filterIndexed { i, _ -> i != picked })); picked = -1 }

    fun pickColor(c: Int) { color = c; words?.let { change(it.copy(color = c)); if (!typing) finish() } }
    fun pickBoxed(b: Boolean) { boxed = b; words?.let { change(it.copy(boxed = b)); if (!typing) finish() } }
    fun pickWordSize(p: Int) { wordsPlace = p; words?.let { change(it.copy(size = wordSize(p) * reach)) } }
    fun pickHide(k: HideKind) { hide = k; cover?.let { change(it.copy(kind = k)); finish() } }

    /** A cropped photo is looked at from closer by, so what is put on it is smaller to match. */
    val reach get() = max(edit.frameW * edit.crop.w, edit.frameH * edit.crop.h)
    fun ink(points: List<Pt>, from: Pt, to: Pt): Ink {
        val w = inkWidth(inkPlace) * reach
        return when (pen) {
            Pen.Pen -> Ink(listOf(points), false, w, color)
            Pen.Marker -> Ink(listOf(points), false, w, color, marker = true)
            Pen.Arrow -> Ink(arrow(from, to, w), false, w, color)
            Pen.Box, Pen.Ring -> Ink(emptyList(), true, w, color)
        }
    }

    fun type(at: Pt) { put(Words(at, "", wordSize(wordsPlace) * reach, color, boxed)); typing = true }
    fun pickWords(i: Int) { picked = i; words?.let { color = it.color; boxed = it.boxed; wordsPlace = wordPlace(it.size / reach) } }
    /** Words left empty are taken off again. */
    fun endTyping() {
        if (!typing) return
        typing = false
        if (words?.text.isNullOrBlank()) drop()
        finish()
    }

    companion object { val Ratios = listOf("Free" to null, "Square" to 1f, "4:3" to 4f / 3, "16:9" to 16f / 9) }
}

/** The photo under a tool, and everything a finger, pen or mouse does to it. Two fingers (or the wheel) zoom in for the small things. */
@Composable
internal fun EditSurface(desk: EditDesk, picture: Picture, focus: FocusRequester, modifier: Modifier) {
    val font = wordsFont()
    BoxWithConstraints(modifier.clipToBounds()) {
        val density = LocalDensity.current
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        val grab = with(density) { 28.dp.toPx() }
        val inset = if (desk.tool == EditTool.Crop) with(density) { 14.dp.toPx() } else 0f
        fun whole(e: PhotoEdit) = if (desk.tool == EditTool.Crop) {
            Affine.move(inset, inset) * fitCrop(e.copy(crop = Box.Full), w - 2 * inset, h - 2 * inset)
        } else desk.zoom * fitCrop(e, w, h)
        val view = whole(desk.edit)
        val latest by rememberUpdatedState(view)

        LaunchedEffect(desk) { if (desk.tool == EditTool.Text && desk.edit.marks.none { it is Words }) desk.type(middle(desk.edit)) }

        Canvas(Modifier.fillMaxSize().semantics { contentDescription = "Photo" }.gestures(desk, font, { latest }, w, h, grab)) {
            val e = desk.edit
            if (desk.tool == EditTool.Crop) {
                drawIntoCanvas { drawCropped(it.nativeCanvas, picture, e.copy(crop = Box.Full), view, font) }
                drawCropFrame(cropRect(e, view))
            } else {
                drawIntoCanvas { drawCropped(it.nativeCanvas, picture, e, view, font, skip = if (desk.typing) desk.words else null) }
                handles(desk, view, w, font)?.let { (box, knob) -> drawPick(box, knob) }
            }
        }
        val words = desk.words
        if (desk.typing && words != null) TypedWords(desk, words, view, focus, with(density) { (desk.edit.frameW * desk.edit.crop.w * view.scale * WordsWidth).toDp() })
    }
}

private fun middle(e: PhotoEdit) = e.toFrame().inverse().map(Pt((e.crop.l + e.crop.r) / 2 * e.frameW, (e.crop.t + e.crop.b) / 2 * e.frameH))

private fun cropRect(e: PhotoEdit, view: Affine): Rect {
    val a = view.map(Pt(e.crop.l * e.frameW, e.crop.t * e.frameH))
    val b = view.map(Pt(e.crop.r * e.frameW, e.crop.b * e.frameH))
    return Rect(a.x, a.y, b.x, b.y)
}

private fun wordsRect(e: PhotoEdit, m: Words, view: Affine, font: Typeface): Rect {
    val s = wordsSpace(m, view.scale, e.frameW * e.crop.w * view.scale, font)
    val c = (view * e.toFrame()).map(m.at)
    return Rect(c.x - s.x / 2, c.y - s.y / 2, c.x + s.x / 2, c.y + s.y / 2)
}

/** The outline and the resize knob of what is picked. */
private fun handles(desk: EditDesk, view: Affine, w: Float, font: Typeface): Pair<Rect, Offset>? {
    val e = desk.edit
    val r = when (desk.tool) {
        EditTool.Text -> desk.words?.takeIf { !desk.typing && it.text.isNotBlank() }?.let { wordsRect(e, it, view, font).inflate(6f) }
        EditTool.Hide -> desk.cover?.let { m ->
            val p = m.corners.map((view * e.toFrame())::map)
            Rect(p.minOf { it.x }, p.minOf { it.y }, p.maxOf { it.x }, p.maxOf { it.y })
        }
        else -> null
    } ?: return null
    return r to r.bottomRight
}

private fun DrawScope.drawPick(box: Rect, knob: Offset) {
    drawRoundRect(Color.White, box.topLeft, box.size, CornerRadius(4.dp.toPx()), Stroke(1.5.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx()))))
    drawCircle(Color.White, 9.dp.toPx(), knob)
    drawCircle(Accent, 7.dp.toPx(), knob)
}

private fun DrawScope.drawCropFrame(r: Rect) {
    val dim = Path().apply { fillType = PathFillType.EvenOdd; addRect(Rect(Offset.Zero, size)); addRect(r) }
    drawPath(dim, Color.Black.copy(alpha = 0.6f))
    for (i in 1..2) {
        val x = r.left + r.width * i / 3
        val y = r.top + r.height * i / 3
        drawLine(Color.White.copy(alpha = 0.45f), Offset(x, r.top), Offset(x, r.bottom), 1.dp.toPx())
        drawLine(Color.White.copy(alpha = 0.45f), Offset(r.left, y), Offset(r.right, y), 1.dp.toPx())
    }
    drawRect(Color.White, r.topLeft, r.size, style = Stroke(1.5.dp.toPx()))
    val long = 22.dp.toPx().coerceAtMost(minOf(r.width, r.height) / 2)
    val t = 4.dp.toPx()
    for ((x, sx) in listOf(r.left to 1f, r.right to -1f)) for ((y, sy) in listOf(r.top to 1f, r.bottom to -1f)) {
        drawLine(Color.White, Offset(x, y), Offset(x + sx * long, y), t, StrokeCap.Square)
        drawLine(Color.White, Offset(x, y), Offset(x, y + sy * long), t, StrokeCap.Square)
    }
}

private fun Modifier.gestures(desk: EditDesk, font: Typeface, view: () -> Affine, w: Float, h: Float, grab: Float) = this
    .pointerInput(desk, w, h) {
        awaitPointerEventScope {
            while (true) {
                val e = awaitPointerEvent(PointerEventPass.Main)
                if (e.type != PointerEventType.Scroll || desk.tool == EditTool.Crop) continue
                val c = e.changes.first()
                zoomBy(desk, if (c.scrollDelta.y < 0) 1.2f else 1 / 1.2f, c.position, Offset.Zero, w, h)
                c.consume()
            }
        }
    }
    .pointerInput(desk, w, h) {
        awaitEachGesture {
            val down = awaitFirstDown()
            down.consume()
            val start = down.position
            val before = desk.edit
            val pickedBefore = desk.picked
            val v = view()
            // While words are typed, a tap beside them only ends the typing.
            if (desk.typing) {
                desk.endTyping()
                do { val e = awaitPointerEvent(); e.changes.forEach { it.consume() } } while (e.changes.any { it.pressed })
                return@awaitEachGesture
            }
            val act = begin(desk, font, v, w, start, grab)
            var moved = false
            var pinched = false
            var last = start
            while (true) {
                val e = awaitPointerEvent()
                val held = e.changes.filter { it.pressed }
                if (held.size > 1 && desk.tool != EditTool.Crop) {
                    if (!pinched) { pinched = true; act.cancel(before, pickedBefore) }
                    zoomBy(desk, e.calculateZoom(), e.calculateCentroid(), e.calculatePan(), w, h)
                    e.changes.forEach { it.consume() }
                } else if (!pinched) {
                    val c = e.changes.firstOrNull { it.id == down.id } ?: break
                    if (c.pressed && c.positionChange() != Offset.Zero) {
                        if (!moved && (c.position - start).getDistance() > viewConfiguration.touchSlop * 0.6f) moved = true
                        if (moved) { act.move(c.position, c.position - last); last = c.position }
                        c.consume()
                    }
                }
                if (held.isEmpty()) break
            }
            if (!pinched) act.end(moved)
        }
    }

private fun zoomBy(desk: EditDesk, by: Float, at: Offset, pan: Offset, w: Float, h: Float) {
    val z = desk.zoom
    val s = (z.a * by).coerceIn(1f, 6f)
    val k = s / z.a
    val x = at.x + (z.e - at.x) * k + pan.x
    val y = at.y + (z.f - at.y) * k + pan.y
    desk.zoom = Affine(s, 0f, 0f, s, x.coerceIn(w - w * s, 0f), y.coerceIn(h - h * s, 0f))
}

/** What one finger does from down to up. */
private class Act(val move: (Offset, Offset) -> Unit = { _, _ -> }, val end: (Boolean) -> Unit = {}, val cancel: (PhotoEdit, Int) -> Unit = { _, _ -> })

private fun begin(desk: EditDesk, font: Typeface, view: Affine, w: Float, start: Offset, grab: Float): Act {
    val edit = desk.edit
    val toView = view * edit.toFrame()
    val back = toView.inverse()
    fun source(o: Offset) = back.map(Pt(o.x, o.y))
    val undo: (PhotoEdit, Int) -> Unit = { e, p -> desk.restore(e, p) }
    when (desk.tool) {
        EditTool.Crop -> {
            val r = cropRect(edit, view)
            fun side(v: Float, lo: Float, hi: Float): Int? {
                val nl = abs(v - lo)
                val nh = abs(v - hi)
                return if (minOf(nl, nh) < grab) (if (nl < nh) -1 else 1) else if (v in lo..hi) 0 else null
            }
            val gx = side(start.x, r.left, r.right) ?: return Act()
            val gy = side(start.y, r.top, r.bottom) ?: return Act()
            val from = edit.crop
            val locked = desk.locked
            return Act(
                move = { at, _ ->
                    val d = at - start
                    desk.crop(dragCrop(from, Grip(gx, gy), d.x / (edit.frameW * view.scale), d.y / (edit.frameH * view.scale), locked))
                },
                end = { desk.finish() },
            )
        }
        EditTool.Draw -> {
            val points = arrayListOf(source(start))
            var first = true
            fun shape(to: Offset): Mark {
                val ink = desk.ink(points.toList(), source(start), source(to))
                // Boxes and rings lie straight on the screen, also on a photo that was straightened.
                val lines = when (desk.pen) {
                    Pen.Box -> listOf(corners(Pt(start.x, start.y), Pt(to.x, to.y)).map(back::map))
                    Pen.Ring -> listOf(ring(Pt(start.x, start.y), Pt(to.x, to.y)).map(back::map))
                    else -> ink.lines
                }
                return ink.copy(lines = lines)
            }
            return Act(
                move = { at, _ -> points += source(at); desk.stroke(shape(at), first); first = false },
                end = { moved -> if (!moved && (desk.pen == Pen.Pen || desk.pen == Pen.Marker)) desk.stroke(shape(start), true); desk.picked = -1; desk.finish() },
                cancel = undo,
            )
        }
        EditTool.Hide -> {
            val box = handles(desk, view, w, font)?.first
            val m = desk.cover
            fun cover(a: Offset, b: Offset) = corners(Pt(a.x, a.y), Pt(b.x, b.y)).map(back::map)
            if (box != null && m != null && (start - box.bottomRight).getDistance() < grab) {
                return Act(move = { at, _ -> desk.change(m.copy(corners = cover(box.topLeft, at))) }, end = { desk.finish() }, cancel = undo)
            }
            if (box != null && m != null && box.contains(start)) return Act(
                move = { at, _ -> val d = at - start; desk.change(m.copy(corners = m.corners.map { p -> val q = toView.map(p); back.map(Pt(q.x + d.x, q.y + d.y)) })) },
                end = { desk.finish() }, cancel = undo,
            )
            // Another cover under the finger is picked with a tap; a drag makes a new one.
            val hit = edit.marks.indexOfLast { it is Hide && it.corners.map(toView::map).let { p -> start.x in p.minOf { c -> c.x }..p.maxOf { c -> c.x } && start.y in p.minOf { c -> c.y }..p.maxOf { c -> c.y } } }
            var first = true
            return Act(
                move = { at, _ -> desk.stroke(Hide(cover(start, at), desk.hide), first); first = false },
                end = { moved -> if (!moved) { desk.picked = hit; desk.cover?.let { desk.hide = it.kind } } else desk.finish() },
                cancel = undo,
            )
        }
        EditTool.Text -> {
            val box = handles(desk, view, w, font)?.first
            val m = desk.words
            if (box != null && m != null && (start - box.bottomRight).getDistance() < grab) {
                val was = (box.bottomRight - box.center).getDistance()
                return Act(
                    move = { at, _ ->
                        val size = (m.size * (at - box.center).getDistance() / was).coerceIn(wordSize(0) * desk.reach, wordSize(100) * desk.reach)
                        desk.wordsPlace = wordPlace(size / desk.reach)
                        desk.change(m.copy(size = size))
                    },
                    end = { desk.finish() }, cancel = undo,
                )
            }
            val hit = edit.marks.indexOfLast { it is Words && wordsRect(edit, it, view, font).inflate(grab / 3).contains(start) }
            if (hit < 0) return Act(end = { moved ->
                if (!moved) { if (desk.picked >= 0) desk.picked = -1 else desk.type(source(start)) }
            })
            val again = hit == desk.picked
            desk.pickWords(hit)
            val held = desk.words!!
            val c = toView.map(held.at)
            return Act(
                move = { at, _ -> val d = at - start; desk.change(held.copy(at = back.map(Pt(c.x + d.x, c.y + d.y)))) },
                end = { moved -> if (moved) desk.finish() else if (again) desk.typing = true },
                cancel = undo,
            )
        }
    }
}

/** The words being typed, on the photo where they will be. */
@Composable
private fun TypedWords(desk: EditDesk, m: Words, view: Affine, focus: FocusRequester, widest: Dp) {
    val at = (view * desk.edit.toFrame()).map(m.at)
    val px = m.size * view.scale
    val size = with(LocalDensity.current) { px.toSp() }
    var value by remember { mutableStateOf(TextFieldValue(m.text, TextRange(m.text.length))) }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    val ink = Color(if (m.boxed) wordsOn(m.color) else m.color)
    Box(
        Modifier.layout { measurable, constraints ->
            val p = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0))
            // Kept on the screen while it is typed, also when it lies half off the photo.
            layout(constraints.maxWidth, constraints.maxHeight) { p.place((at.x - p.width / 2).roundToInt(), (at.y - p.height / 2).roundToInt().coerceIn(0, max(0, constraints.maxHeight - p.height))) }
        }.then(
            if (m.boxed) Modifier.drawBehind { drawRoundRect(Color(m.color), cornerRadius = CornerRadius(px * 0.3f)) } else Modifier,
        ).padding(with(LocalDensity.current) { (px * 0.4f).toDp() }, with(LocalDensity.current) { (px * 0.18f).toDp() }),
    ) {
        BasicTextField(
            value, { value = it; desk.words?.let { w -> desk.change(w.copy(text = it.text)) } },
            textStyle = H.bold.copy(
                fontSize = size, lineHeight = androidx.compose.ui.unit.TextUnit.Unspecified, color = ink, textAlign = TextAlign.Center,
                shadow = if (m.boxed) null else Shadow(Color(wordsEdge(m.color)), Offset(0f, px * 0.04f), px * 0.12f),
            ),
            cursorBrush = SolidColor(if (m.boxed) ink else Accent),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
            modifier = Modifier.widthIn(min = 4.dp, max = widest).focusRequester(focus).semantics { contentDescription = "Words" },
        )
    }
}
