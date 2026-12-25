package org.hearth.messenger

import android.media.MediaMetadataRetriever
import android.net.Uri
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.hearth.messenger.data.Clip
import org.hearth.messenger.data.MediaCompressor
import org.hearth.messenger.data.Prepared
import org.hearth.messenger.data.Quality
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * What a video is after Standard, HD, a trim and Sound off, with the device's own codecs. Needs a 1080p video with sound of about 3 seconds:
 *   adb push clip.mp4 /data/local/tmp/clip.mp4 && ./gradlew :app:connectedDebugAndroidTest
 */
@RunWith(AndroidJUnit4::class)
class VideoSendTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val pushed = File("/data/local/tmp/clip.mp4")
    // The phone's own media service, which tells a video's size, can only open it from the app's folder.
    private val clip = File(context.cacheDir, "original.mp4")

    private class Seen(val w: Int, val h: Int, val ms: Long, val sound: Boolean, val bytes: Long)

    private fun look(f: File): Seen = MediaMetadataRetriever().run {
        setDataSource(f.path)
        fun int(k: Int) = extractMetadata(k)?.toIntOrNull() ?: 0
        Seen(int(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH), int(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT), int(MediaMetadataRetriever.METADATA_KEY_DURATION).toLong(), extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) == "yes", f.length()).also { release() }
    }

    private fun send(what: String, q: Quality, cut: Clip? = null): Seen {
        val p: Prepared = runBlocking { MediaCompressor(context).prepare(Uri.fromFile(clip), "clip.mp4", "video/mp4", q, cut) }!!
        val f = File(context.cacheDir, "seen.mp4").also { p.file.copyTo(it, overwrite = true); p.file.delete() }
        return look(f).also { Log.i("VideoSendTest", "$what: ${it.bytes / 1024} KB ${it.w}x${it.h} ${it.ms} ms sound=${it.sound}") }
    }

    private fun original(): Seen { assumeTrue(pushed.canRead()); pushed.copyTo(clip, overwrite = true); return look(clip).also { Log.i("VideoSendTest", "original: ${it.bytes / 1024} KB ${it.w}x${it.h} ${it.ms} ms sound=${it.sound}") } }

    @Test fun standard() { val o = original(); val s = send("Standard", Quality.Standard); assertEquals(720, minOf(s.w, s.h)); assertTrue(s.bytes < o.bytes) }
    @Test fun hd() { val o = original(); val s = send("HD", Quality.HD); assertEquals(1080, minOf(s.w, s.h)); assertTrue(s.bytes < o.bytes) }
    @Test fun trimmedAndSilent() { original(); val s = send("Trimmed 0.7-1.9 s, sound off", Quality.Standard, Clip(700, 1900, true)); assertTrue("${s.ms}", s.ms in 1100..1300); assertTrue(!s.sound) }
}
