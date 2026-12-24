package org.hearth.messenger.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BackgroundFilterTest {
    /** Knows where the person is: the lower half of the upright picture. */
    private class Below : PersonFinder {
        var seen = FloatArray(0)
        override fun find(rgb: FloatArray, mask: FloatArray) {
            seen = rgb.copyOf()
            for (i in mask.indices) mask[i] = if (i / PersonFinder.SIZE >= PersonFinder.SIZE / 2) 1f else 0f
        }
        override fun close() {}
    }

    private fun stripes(w: Int, h: Int) = ByteArray(w * h) { i -> (if (i % w / 20 % 2 == 0) 40 else 200).toByte() }
    private fun ByteArray.at(w: Int, x: Int, y: Int) = this[y * w + x].toInt() and 255

    @Test fun removesTheRoomHoweverThePhoneIsHeld() {
        val w = 1280
        val h = 720
        // where the top and the bottom of the upright picture lie in the camera's own picture
        val places = mapOf(0 to Pair(640 to 20, 640 to 700), 90 to Pair(20 to 360, 1260 to 360), 180 to Pair(640 to 700, 640 to 20), 270 to Pair(1260 to 360, 20 to 360))
        for ((rotation, place) in places) {
            val y = stripes(w, h)
            val u = ByteArray(w * h / 4) { 90 }
            val v = ByteArray(w * h / 4) { 170.toByte() }
            val before = y.copyOf()
            BackgroundFilter(Below()).apply(y, u, v, w, h, rotation, CallBackground.Remove, 0xFFFFFFFF.toInt())
            val (top, bottom) = place
            assertEquals("room at $rotation", 235, y.at(w, top.first, top.second))
            assertEquals(128, u.at(w / 2, top.first / 2, top.second / 2))
            assertEquals(128, v.at(w / 2, top.first / 2, top.second / 2))
            assertEquals("person at $rotation", before.at(w, bottom.first, bottom.second), y.at(w, bottom.first, bottom.second))
            assertEquals(90, u.at(w / 2, bottom.first / 2, bottom.second / 2))
        }
    }

    /** Such a picture still shows the room, so the call has to be told. */
    @Test fun saysSoWhenItCannotHideTheRoom() {
        val lost = object : PersonFinder {
            override fun find(rgb: FloatArray, mask: FloatArray) = mask.fill(Float.NaN)
            override fun close() {}
        }
        fun works(finder: PersonFinder, size: Int, what: CallBackground = CallBackground.Blur) =
            BackgroundFilter(finder).apply(ByteArray(size * size), ByteArray(size * size / 4), ByteArray(size * size / 4), size, size, 0, what, 0)
        assertTrue(works(Below(), 320))
        assertFalse(works(lost, 320))
        assertFalse(works(Below(), 16))
        assertTrue(works(lost, 16, CallBackground.Off))
    }

    @Test fun showsTheFinderAnUprightPicture() {
        // white along the camera picture's left edge: the top of the picture when it is turned by 90
        val w = 640
        val h = 480
        val y = ByteArray(w * h) { i -> (if (i % w < 100) 235 else 16).toByte() }
        val grey = ByteArray(w * h / 4) { 128.toByte() }
        val finder = Below()
        BackgroundFilter(finder).apply(y, grey.copyOf(), grey.copyOf(), w, h, 90, CallBackground.Blur, 0)
        val n = PersonFinder.SIZE
        assertTrue(finder.seen[(5 * n + n / 2) * 3] > 0.95f)
        assertTrue(finder.seen[((n - 5) * n + n / 2) * 3] < 0.05f)
    }

    @Test fun blurEvensOutTheStripesAndKeepsThePerson() {
        val w = 1280
        val h = 720
        val y = stripes(w, h)
        val before = y.copyOf()
        val grey = ByteArray(w * h / 4) { 128.toByte() }
        BackgroundFilter(Below()).apply(y, grey.copyOf(), grey.copyOf(), w, h, 0, CallBackground.Blur, 0)
        val line = (200..600).map { y.at(w, it, 100) }
        assertTrue("stripes still ${line.min()}..${line.max()}", line.max() - line.min() < 60)
        assertEquals(before.at(w, 300, 650), y.at(w, 300, 650))
    }
}
