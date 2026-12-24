package org.hearth.messenger

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.hearth.messenger.media.ChannelIo
import org.hearth.messenger.media.SoftPlayer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Plays /data/local/tmp/soft.wmv (4 seconds with sound) in the app's own player: to a place, paused, and on to its end. */
@RunWith(AndroidJUnit4::class)
class SoftPlayerTest {
    private fun until(what: String, seconds: Int = 40, done: () -> Boolean) {
        repeat(seconds * 20) { if (done()) return; Thread.sleep(50) }
        throw AssertionError("not in time: $what")
    }

    @Test fun plays() {
        val p = SoftPlayer(InstrumentationRegistry.getInstrumentation().targetContext, 640) { ChannelIo.of(File("/data/local/tmp/soft.wmv")) }
        until("first picture") { p.picture != null }
        assertEquals(4000.0, p.length.toDouble(), 200.0)
        until("moving on") { p.position > 500 }
        p.toggle()
        until("paused") { !p.playing }
        val at = p.position
        Thread.sleep(500)
        assertEquals(at.toDouble(), p.position.toDouble(), 60.0)
        val before = p.picture
        p.seek(2500)
        until("picture of the new place") { p.position == 2500L && p.picture !== before }
        assertFalse(p.playing)
        p.toggle()
        until("the end") { p.position >= p.length }
        until("stopped") { !p.playing }
        p.toggle()
        until("again from the start") { p.playing && p.position in 1..2000 }
        assertFalse(p.failed)
        p.release()
        assertTrue(p.picture != null)
    }
}
