package org.hearth.messenger

import java.io.File
import org.hearth.messenger.media.toWav
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class SoundFileTest {
    /** With the library built for this computer (HEARTH_MEDIA) and a folder of sound files of 3 seconds each (HEARTH_SOUNDS). */
    @Test fun everyKindBecomesWav() {
        val files = System.getenv("HEARTH_SOUNDS")?.let { File(it).listFiles() }.orEmpty()
        assumeTrue(System.getenv("HEARTH_MEDIA") != null && files.isNotEmpty())
        for (f in files) {
            val to = File.createTempFile("sound", ".wav")
            assertTrue(f.name, toWav(f, to))
            assertEquals(f.name, 3.0, (to.length() - 44) / 192_000.0, 0.2)
            to.delete()
        }
    }
}
