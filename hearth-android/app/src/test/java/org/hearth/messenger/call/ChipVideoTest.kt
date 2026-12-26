package org.hearth.messenger.call

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ChipVideoTest {
    private fun bytes(vararg v: Int) = ByteArray(v.size) { v[it].toByte() }

    /** The same case as in the desktop app's h264.rs. */
    @Test fun onlyThePictureIsLeftBehindLongStartCodes() {
        val data = bytes(0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 5, 0, 0, 1, 0x68, 6, 0, 0, 1, 6, 7, 7, 0, 0, 1, 0x65, 0, 0, 3, 1, 8, 0)
        assertArrayEquals(bytes(0, 0, 0, 1, 0x67, 5, 0, 0, 0, 1, 0x68, 6, 0, 0, 0, 1, 0x65, 0, 0, 3, 1, 8), H264.tidy(data))
    }

    @Test fun aTidyPictureStaysAsItIs() {
        val noise = java.util.Random(7)
        val body = ByteArray(5_000) { (noise.nextInt(254) + 2).toByte() }
        val data = bytes(0, 0, 0, 1, 0x41) + body
        assertArrayEquals(data, H264.tidy(data))
    }

    @Test fun highBytesAreNotTakenForAStart() =
        assertArrayEquals(bytes(0, 0, 0, 1, 0x65, 0x80, 0xFF, 0x90), H264.tidy(bytes(0, 0, 1, 0x65, 0x80, 0xFF, 0x90)))

    @Test fun askingAllTheTimeIsUnreadable() {
        val u = Unreadable()
        assertEquals(8L, (0L..30L).first { u.look(it, it) })
    }

    @Test fun askingNowAndThenIsNot() {
        val u = Unreadable()
        for (t in 0L..300L) assertFalse(u.look(t, t / 4))
        val burst = Unreadable()
        burst.look(0, 0)
        assertFalse(burst.look(1, 40)) // a newcomer in a crowd
        assertFalse((2L..60L).any { burst.look(it, 40) })
        assertTrue((61L..75L).any { burst.look(it, it) })
    }
}
