package org.hearth.messenger.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ShareFitTest {
    private fun ShareFit.run(n: Int, captured: Double, sent: Double) = (1..n).map { step(captured, sent) }
    private val twoThirds = 2.0 / 3

    @Test fun aGoodLineIsLeftAlone() = assertTrue(ShareFit().run(60, 30.0, 29.0).all { it == 1.0 })

    @Test fun choppyPicturesGetSmallerAndLargerAgain() {
        val f = ShareFit()
        assertEquals(listOf(1.0, 1.0, twoThirds), f.run(3, 30.0, 5.0))
        assertEquals(listOf(twoThirds, 0.5), f.run(2, 30.0, 12.0))
        assertEquals(List(3) { 0.5 } + twoThirds, f.run(4, 30.0, 29.0))
        // It doesn't fit: back, and longer until the next try, then twice as long.
        assertEquals(listOf(twoThirds, 0.5), f.run(2, 30.0, 12.0))
        assertEquals(List(14) { 0.5 } + twoThirds, f.run(15, 30.0, 29.0))
        assertEquals(listOf(twoThirds, 0.5), f.run(2, 30.0, 12.0))
        assertEquals(List(29) { 0.5 } + twoThirds, f.run(30, 30.0, 29.0))
    }

    @Test fun nothingIsKnownWhileOnlyTheSmallSizeGoesOutOrTheLineIsStillMeasured() {
        val f = ShareFit()
        assertTrue(f.unknown(30.0, 0.0, 1.0))
        assertTrue(f.unknown(30.0, 5.0, 1.5))
        assertTrue(f.unknown(30.0, 15.0, 1.07))
        assertFalse(f.unknown(30.0, 5.0, 1.07))
        assertFalse(f.unknown(30.0, 15.0, 1.02))
        assertFalse(f.unknown(30.0, 29.0, 1.5))
        assertFalse("a still page", f.unknown(0.0, 0.0, 1.0))
    }

    /** A screen that draws 60 pictures a second in a share of 30 isn't a slow line. */
    @Test fun moreCapturedThanSentAtMostIsFine() =
        assertTrue(ShareFit().apply { fps = 30 }.run(60, 60.0, 29.0).all { it == 1.0 })

    @Test fun aPageThatStandsStillGoesOutWhole() {
        val f = ShareFit()
        f.run(5, 30.0, 5.0)
        assertEquals(1.0, f.step(1.0, 1.0), 0.0)
        assertTrue(ShareFit().run(20, 3.0, 0.0).all { it == 1.0 })
    }
}
