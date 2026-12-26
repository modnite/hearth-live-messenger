package org.hearth.messenger.call

import org.hearth.messenger.call.PictureSizes.Size
import org.junit.Assert.assertEquals
import org.junit.Test

class PictureSizesTest {
    private val s = PictureSizes()

    @Test fun moreAtOnceLessAfterAWhile() {
        s.shown("a", "mira", 1080)
        assertEquals(Size.Full, s.look("mira", true, 0))
        s.shown("a", "mira", 300)
        assertEquals(Size.Full, s.look("mira", true, 1_000))
        assertEquals(Size.Full, s.look("mira", true, 5_900))
        assertEquals(Size.Middle, s.look("mira", true, 6_000))
        s.shown("a", "mira", 700)
        assertEquals(Size.Full, s.look("mira", true, 6_001))
    }

    @Test fun aShortChangeCountsForNothing() {
        s.shown("a", "mira", 1080)
        s.look("mira", true, 0)
        s.gone("a")
        assertEquals(Size.Full, s.look("mira", true, 1_000))
        s.shown("b", "mira", 1080)
        assertEquals(Size.Full, s.look("mira", true, 4_000))
        s.gone("b")
        assertEquals(Size.Full, s.look("mira", true, 8_000)) // the five seconds start anew
        assertEquals(Size.Small, s.look("mira", true, 13_000))
    }

    @Test fun theLargestTileCountsAndNoneWhileTheAppIsAway() {
        s.shown("a", "mira", 150)
        s.shown("b", "mira", 900)
        s.shown("c", "jonas", 150)
        assertEquals(Size.Full, s.look("mira", true, 0))
        assertEquals(Size.Small, s.look("jonas", true, 0))
        s.look("mira", false, 1_000)
        assertEquals(Size.Small, s.look("mira", false, 6_000))
        assertEquals(Size.Full, s.look("mira", true, 6_100))
    }

    @Test fun linesOfThePictureNotOfTheTile() {
        assertEquals(607, PictureSizes.lines(1080, 1080, 16f / 9f, fill = false))
        assertEquals(1080, PictureSizes.lines(1080, 1080, 16f / 9f, fill = true))
        assertEquals(500, PictureSizes.lines(500, 700, 0f, fill = true))
        assertEquals(0, PictureSizes.lines(0, 0, 1f, fill = true))
    }

    @Test fun vp8OnlyWhereTheChipMakesIt() {
        assertEquals("vp8", CallCodec.pick(listOf("VP8", "H264")))
        assertEquals("h264", CallCodec.pick(listOf("H264", "H265")))
        assertEquals("vp8", CallCodec.pick(emptyList()))
    }
}
