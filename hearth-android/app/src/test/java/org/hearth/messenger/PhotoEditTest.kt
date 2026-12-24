package org.hearth.messenger

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Typeface
import org.hearth.messenger.data.Clip
import org.hearth.messenger.ui.send.*
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class)
class PhotoEditTest {
    private fun near(a: Pt, x: Float, y: Float) { assertEquals(x, a.x, 1e-4f); assertEquals(y, a.y, 1e-4f) }
    private val e = PhotoEdit(1f, 0.75f)

    @Test fun turnsAndFlips() {
        near(e.toFrame().map(Pt(0f, 0f)), 0f, 0f)
        // turned left, the top right corner is the top left one
        near(e.turnLeft().toFrame().map(Pt(1f, 0f)), 0f, 0f)
        near(e.flipped().toFrame().map(Pt(1f, 0f)), 0f, 0f)
        // turning what is seen, also in the mirror: the seen top right comes to the top left
        near(e.flipped().turnLeft().toFrame().map(Pt(0f, 0f)), 0f, 0f)
        var four = e.copy(crop = Box(0.1f, 0.2f, 0.5f, 0.9f), angle = 7f, flip = true)
        val was = four
        repeat(4) { four = four.turnLeft() }
        assertEquals(was.quarter, four.quarter)
        assertEquals(was.crop.l, four.crop.l, 1e-5f); assertEquals(was.crop.b, four.crop.b, 1e-5f)
        assertEquals(e.copy(angle = 7f), e.copy(angle = 7f).flipped().flipped())
    }

    /** Straightened as far as it goes, the frame has no empty corner. */
    @Test fun straighteningLeavesNoEmptyCorners() {
        for (a in listOf(-45f, -12f, 3f, 30f, 45f)) for (q in 0..3) {
            val x = e.copy(angle = a, quarter = q)
            val back = x.toFrame().inverse()
            for (c in listOf(Pt(0f, 0f), Pt(x.frameW, 0f), Pt(0f, x.frameH), Pt(x.frameW, x.frameH))) {
                val p = back.map(c)
                assertTrue("$a $q $p", p.x > -1e-4 && p.x < x.w + 1e-4 && p.y > -1e-4 && p.y < x.h + 1e-4)
            }
        }
    }

    @Test fun cropKeepsItsShape() {
        val sq = e.cropTo(1f)
        assertEquals(sq.crop.w * sq.frameW, sq.crop.h * sq.frameH, 1e-5f)
        val r = sq.frameH / sq.frameW
        for (g in listOf(Grip(1, 1), Grip(-1, -1), Grip(1, 0), Grip(0, -1))) for (d in listOf(-0.3f, 0.6f)) {
            val c = dragCrop(sq.crop, g, d, d, r)
            assertEquals(c.w, c.h * r, 1e-4f)
            assertTrue("$g $d $c", c.l > -1e-4 && c.t > -1e-4 && c.r < 1.0001 && c.b < 1.0001)
        }
        assertEquals(Box(0.5f, 0.5f, 1f, 1f), dragCrop(Box(0f, 0f, 0.5f, 0.5f), Grip(0, 0), 9f, 9f, null))
    }

    @Test fun undoAndRedo() {
        val h = EditHistory(e)
        h.push(e.turnLeft()); h.push(e.flipped())
        h.undo(); assertEquals(e.turnLeft(), h.now)
        h.undo(); assertTrue(h.now.untouched && !h.canUndo)
        h.redo(); h.push(e.copy(angle = 3f)); assertTrue(!h.canRedo)
    }

    /** What was covered cannot be made out: a fine pattern becomes one even tone, whichever of the two its cells were. */
    @Test fun hidesForReal() {
        val b = Bitmap.createBitmap(960, 480, Bitmap.Config.ARGB_8888)
        for (y in 0 until 480) for (x in 0 until 960) b.setPixel(x, y, if ((x / 3 + y / 3) % 2 == 0) Color.BLACK else Color.WHITE)
        for (k in HideKind.entries) {
            val out = Bitmap.createBitmap(960, 480, Bitmap.Config.ARGB_8888)
            drawEdited(Canvas(out), Picture(b), PhotoEdit(1f, 0.5f, marks = listOf(Hide(corners(Pt(0.25f, 0.1f), Pt(0.75f, 0.4f)), k))), Affine.scale(960f), Typeface.DEFAULT)
            val seen = (300..640 step 1).map { Color.red(out.getPixel(it, 240)) }
            assertTrue("$k ${seen.min()} ${seen.max()}", seen.max() - seen.min() < 24)
            assertNotEquals(out.getPixel(10, 10), out.getPixel(13, 10))
        }
    }

    @Test fun trims() {
        val c = Clip(0, 10_000, false)
        assertEquals(Clip(9_500, 10_000, false), dragClip(c, true, 99_000, 10_000))
        assertEquals(Clip(0, 500, false), dragClip(c, false, -5, 10_000))
        assertEquals("0:10", clipTime(10_000)); assertEquals("0:04.5", clipTime(4_500)); assertEquals("1:05", clipTime(65_020))
    }
}
