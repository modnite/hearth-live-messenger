package org.hearth.messenger.ui.send

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.media.ExifInterface
import android.net.Uri
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import java.io.ByteArrayOutputStream
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.MediaPlan
import org.hearth.messenger.data.Quality

/** A photo the right way up, no longer than [edge] pixels (or a little more, never less when it has them). */
suspend fun loadUpright(context: Context, uri: Uri, edge: Int): Bitmap? = withContext(Dispatchers.IO) {
    runCatching {
        val resolver = context.contentResolver
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0) return@runCatching null
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= edge) sample *= 2
        val read = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample }) } ?: return@runCatching null
        val m = Matrix()
        when (resolver.openInputStream(uri)?.use { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) }) {
            ExifInterface.ORIENTATION_ROTATE_90 -> m.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> m.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> m.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> m.postScale(-1f, 1f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> m.postScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> { m.postRotate(90f); m.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_TRANSVERSE -> { m.postRotate(270f); m.postScale(-1f, 1f) }
        }
        val (w, h) = MediaPlan.fit(read.width, read.height, edge)
        m.preScale(w / read.width.toFloat(), h / read.height.toFloat())
        if (m.isIdentity) read else Bitmap.createBitmap(read, 0, 0, read.width, read.height, m, true)
    }.getOrNull()
}

/** A picture with what covers its hidden parts: real averages of what is under them, so nothing can be read back out of them. */
class Picture(val bitmap: Bitmap) {
    val long = max(bitmap.width, bitmap.height)
    val w = bitmap.width.toFloat() / long
    val h = bitmap.height.toFloat() / long
    val pixels: Bitmap by lazy { cells() }
    val blur: Bitmap by lazy { soft(pixels) }

    private fun cells(): Bitmap {
        val cw = max(1, (HideCells * w).roundToInt())
        val ch = max(1, (HideCells * h).roundToInt())
        val out = IntArray(cw * ch)
        val row = IntArray(bitmap.width)
        val sums = LongArray(cw * 4)
        var from = 0
        for (cy in 0 until ch) {
            val to = max(from + 1, (cy + 1) * bitmap.height / ch).coerceAtMost(bitmap.height)
            sums.fill(0)
            for (y in min(from, bitmap.height - 1) until to) {
                bitmap.getPixels(row, 0, bitmap.width, 0, y, bitmap.width, 1)
                for (x in row.indices) {
                    val i = (x.toLong() * cw / bitmap.width).toInt() * 4
                    val p = row[x]
                    sums[i] += (p shr 16 and 255).toLong(); sums[i + 1] += (p shr 8 and 255).toLong(); sums[i + 2] += (p and 255).toLong(); sums[i + 3]++
                }
            }
            for (cx in 0 until cw) {
                val n = max(1, sums[cx * 4 + 3])
                out[cy * cw + cx] = Color.rgb((sums[cx * 4] / n).toInt(), (sums[cx * 4 + 1] / n).toInt(), (sums[cx * 4 + 2] / n).toInt())
            }
            from = to
        }
        return Bitmap.createBitmap(out, cw, ch, Bitmap.Config.ARGB_8888)
    }

    /** The cells grown four times and smoothed twice, so no squares are left. */
    private fun soft(cells: Bitmap): Bitmap {
        val w = cells.width * 4
        val h = cells.height * 4
        var a = IntArray(w * h)
        Bitmap.createScaledBitmap(cells, w, h, true).getPixels(a, 0, w, 0, 0, w, h)
        fun pass(dx: Int, dy: Int) {
            val o = IntArray(a.size)
            for (y in 0 until h) for (x in 0 until w) {
                var r = 0; var g = 0; var b = 0
                for (k in -3..3) {
                    val p = a[(y + k * dy).coerceIn(0, h - 1) * w + (x + k * dx).coerceIn(0, w - 1)]
                    r += p shr 16 and 255; g += p shr 8 and 255; b += p and 255
                }
                o[y * w + x] = Color.rgb(r / 7, g / 7, b / 7)
            }
            a = o
        }
        repeat(2) { pass(1, 0); pass(0, 1) }
        return Bitmap.createBitmap(a, w, h, Bitmap.Config.ARGB_8888)
    }
}

private fun Affine.matrix() = Matrix().also { it.setValues(floatArrayOf(a, c, e, b, d, f, 0f, 0f, 1f)) }

private fun path(lines: List<List<Pt>>, closed: Boolean, to: Affine): Path = Path().apply {
    for (l in lines) {
        val p = l.map(to::map)
        if (p.isEmpty()) continue
        moveTo(p[0].x, p[0].y)
        if (p.size == 1) lineTo(p[0].x + 0.01f, p[0].y)
        // A hand-drawn line runs through the middles of its points, which takes the corners off.
        if (p.size > 3 && !closed) {
            for (i in 1 until p.lastIndex) quadTo(p[i].x, p[i].y, (p[i].x + p[i + 1].x) / 2, (p[i].y + p[i + 1].y) / 2)
            lineTo(p.last().x, p.last().y)
        } else for (i in 1..p.lastIndex) lineTo(p[i].x, p[i].y)
        if (closed) close()
    }
}

/** Black or white, whichever reads on [color]. */
fun wordsOn(color: Int): Int = if (Color.red(color) * 0.3 + Color.green(color) * 0.59 + Color.blue(color) * 0.11 > 160) 0xFF1B1F23.toInt() else Color.WHITE

/**
 * Draws the photo as edited. [view] goes from the frame's space to the canvas; the caller clips to the crop. The same code draws the screen
 * and the picture that is sent. [skip] leaves out the words being typed, which the text field shows.
 */
fun drawEdited(canvas: Canvas, pic: Picture, edit: PhotoEdit, view: Affine, font: Typeface, skip: Mark? = null) {
    val to = view * edit.toFrame()
    val smooth = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    canvas.drawBitmap(pic.bitmap, (to * Affine.scale(1f / pic.long)).matrix(), smooth)
    for (m in edit.marks) if (m is Hide) {
        val area = path(listOf(m.corners), true, to)
        if (m.kind == HideKind.Black) canvas.drawPath(area, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK })
        else {
            val cover = if (m.kind == HideKind.Pixels) pic.pixels else pic.blur
            canvas.save()
            canvas.clipPath(area)
            canvas.drawBitmap(cover, (to * Affine.scale(pic.w / cover.width, pic.h / cover.height)).matrix(), if (m.kind == HideKind.Pixels) Paint().apply { isFilterBitmap = false } else smooth)
            canvas.restore()
        }
    }
    for (m in edit.marks) when {
        m === skip -> {}
        m is Ink -> canvas.drawPath(path(m.lines, m.closed, to), Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = m.color
            if (m.marker) alpha = 110
            strokeWidth = m.width * to.scale * (if (m.marker) 3f else 1f)
            strokeCap = if (m.marker) Paint.Cap.SQUARE else Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        })
        m is Words -> drawWords(canvas, m, to.map(m.at), view.scale, edit.frameW * edit.crop.w * view.scale, font)
        else -> {}
    }
}

/** The widest a line of words gets, as part of the picture's width. */
const val WordsWidth = 0.92f

/** Near-black letters need a light edge; every other colour a dark one. */
fun wordsEdge(color: Int): Int = if (Color.red(color) + Color.green(color) + Color.blue(color) < 180) 0x99FFFFFF.toInt() else 0x99000000.toInt()

private fun layOut(m: Words, unit: Float, width: Float, font: Typeface): StaticLayout {
    val size = m.size * unit
    val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = font
        textSize = size
        color = if (m.boxed) wordsOn(m.color) else m.color
        if (!m.boxed) setShadowLayer(size * 0.12f, 0f, size * 0.04f, wordsEdge(m.color))
    }
    return StaticLayout.Builder.obtain(m.text, 0, m.text.length, paint, max(1, (width * WordsWidth).toInt()))
        .setAlignment(Layout.Alignment.ALIGN_CENTER).setIncludePad(false).build()
}

/** The space the words take around their middle, with the room of their box. */
private fun around(m: Words, layout: StaticLayout, unit: Float): Pt {
    val wide = (0 until layout.lineCount).maxOf { layout.getLineWidth(it) }
    return Pt(wide + 2 * m.size * unit * 0.4f, layout.height + 2 * m.size * unit * 0.18f)
}

/** How large [m] is drawn, in pixels, at [unit] pixels to the picture's longer side in a picture [width] pixels wide. */
fun wordsSpace(m: Words, unit: Float, width: Float, font: Typeface): Pt = around(m, layOut(m, unit, width, font), unit)

private fun drawWords(canvas: Canvas, m: Words, at: Pt, unit: Float, width: Float, font: Typeface) {
    if (m.text.isBlank()) return
    val layout = layOut(m, unit, width, font)
    if (m.boxed) {
        val s = around(m, layout, unit)
        val round = m.size * unit * 0.3f
        canvas.drawRoundRect(RectF(at.x - s.x / 2, at.y - s.y / 2, at.x + s.x / 2, at.y + s.y / 2), round, round, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = m.color })
    }
    canvas.save()
    canvas.translate(at.x - layout.width / 2f, at.y - layout.height / 2f)
    layout.draw(canvas)
    canvas.restore()
}

/** The edited photo as a JPEG of the chosen quality. Nothing of the original file comes along: not what was cropped or covered, nor where it was taken. */
suspend fun renderEdited(context: Context, uri: Uri, edit: PhotoEdit, quality: Quality, font: Typeface): ByteArray? {
    val edge = MediaPlan.photoEdge(quality)
    val part = max(edit.frameW * edit.crop.w, edit.frameH * edit.crop.h)
    // A small crop is read from more of the original, as far as the phone's memory comfortably goes.
    val source = loadUpright(context, uri, (edge / part).roundToInt().coerceAtMost(4096)) ?: return null
    return withContext(Dispatchers.Default) {
        val scale = min(source.width.coerceAtLeast(source.height).toFloat(), edge / part)
        val w = max(1, (edit.frameW * edit.crop.w * scale).roundToInt())
        val h = max(1, (edit.frameH * edit.crop.h * scale).roundToInt())
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(Color.WHITE)
        drawEdited(canvas, Picture(source), edit, Affine.move(-edit.crop.l * edit.frameW * scale, -edit.crop.t * edit.frameH * scale) * Affine.scale(scale), font)
        ByteArrayOutputStream().also { out.compress(Bitmap.CompressFormat.JPEG, MediaPlan.photoJpeg(quality), it) }.toByteArray().also { out.recycle(); source.recycle() }
    }
}
