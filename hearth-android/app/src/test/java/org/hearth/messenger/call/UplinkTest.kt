package org.hearth.messenger.call

import org.hearth.messenger.call.Uplink.Sending
import org.junit.Assert.assertEquals
import org.junit.Test

class UplinkTest {
    private fun Uplink.run(from: Long, to: Long, kbps: Long, heldBack: Boolean, two: Boolean = true): List<Pair<Long, Sending>> =
        (from until to step 2).mapNotNull { at -> val before = sending; look(at, kbps * 1000, heldBack, two).takeIf { it != before }?.let { at to it } }

    @Test fun aGoodLineIsLeftAlone() = assertEquals(emptyList<Any>(), Uplink(NEED).run(0, 120, 4000, false))
    @Test fun oneOnASlowLine() = assertEquals(listOf(16L to Sending.One), Uplink(NEED).run(0, 60, 900, true))
    @Test fun aPictureThatNeedsLittle() = assertEquals(emptyList<Any>(), Uplink(NEED).run(0, 120, 900, false))

    @Test fun everySizeInAGroup() {
        val u = Uplink(NEED)
        assertEquals(emptyList<Any>(), u.run(0, 60, 900, true, two = false))
        assertEquals(listOf(66L to Sending.One), u.run(60, 80, 900, true))
        assertEquals(listOf(80L to Sending.All), u.run(80, 90, 900, true, two = false))
    }

    @Test fun waitsLongerAfterEachFailure() {
        val u = Uplink(NEED)
        u.run(0, 20, 900, true)
        assertEquals(listOf(36L to Sending.All), u.run(20, 60, 3000, false))
        assertEquals(listOf(66L to Sending.One), u.run(60, 80, 900, true))
        assertEquals(listOf(100L to Sending.All), u.run(80, 140, 3000, false))
    }

    @Test fun forgetsTheOldLine() {
        val u = Uplink(NEED)
        u.run(0, 20, 900, true)
        u.newLine(20)
        assertEquals(listOf(40L to Sending.All), u.run(20, 60, 3000, false))
    }

    @Test fun aStarvedBigPictureIsHeldBack() {
        fun held(rate: Double, reason: String?) = Uplink.heldBack(listOf(Uplink.Size(false, 30.0, "none"), Uplink.Size(true, rate, reason)))
        assertEquals(listOf(true, true, false, false), listOf(held(11.0, "none"), held(30.0, "bandwidth"), held(29.0, null), held(5.0, "cpu")))
    }

    private companion object { const val NEED = 2_300_000L }
}
