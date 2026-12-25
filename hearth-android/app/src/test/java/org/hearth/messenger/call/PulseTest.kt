package org.hearth.messenger.call

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PulseTest {
    @Test fun aQuietCallIsNotLost() {
        val p = Pulse()
        for (at in 0L..60L) assertTrue(p.look(at, Traffic(500, at / 3, 900)) < 4)
    }

    @Test fun nothingAtAllIsLost() {
        val p = Pulse()
        p.look(0, Traffic(500, 4, 900))
        assertEquals(6, p.look(6, Traffic(500, 4, 900)))
    }

    /** Wifi to mobile data: the check-ups are answered, but nothing I send is. */
    @Test fun sendingWithOnlyAnswersIsLost() {
        val p = Pulse()
        var silent = 0L
        for (at in 0L..7L) silent = p.look(at, Traffic(2_955_893, 13 + at, 9_000 * at))
        assertTrue(silent >= 6)
    }

    @Test fun theFirstThingThatArrivesMakesItWell() {
        val p = Pulse()
        p.look(0, Traffic(500, 4, 0))
        p.look(9, Traffic(500, 4, 90_000))
        assertEquals(0, p.look(10, Traffic(620, 4, 99_000)))
    }
}
