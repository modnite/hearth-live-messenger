package org.hearth.messenger

import java.io.File
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okio.Buffer
import org.hearth.messenger.data.realType
import org.hearth.messenger.media.ChannelIo
import org.hearth.messenger.media.Track
import org.hearth.messenger.media.WebFile
import org.hearth.messenger.media.softStill
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SoftVideoTest {
    private fun video(name: String, mime: String) = realType(name, mime, 5_000_000).startsWith("video/")

    @Test fun namesDecideWhenTheTypeDoesNot() {
        assertTrue(video("IMG_0012.MOV", "video/quicktime"))
        assertTrue(video("IMG_0012.MOV", "application/octet-stream"))
        assertTrue(video("film.mkv", ""))
        assertFalse(video("notes.txt", ""))
        assertFalse(video("clip.mp4.zip", "application/zip"))
    }

    /** With the library built for this computer (HEARTH_MEDIA=<folder with libhearthmedia.so>) and a folder of videos (HEARTH_VIDEOS). */
    @Test fun everyKind() {
        val lib = System.getenv("HEARTH_MEDIA")
        val dir = System.getenv("HEARTH_VIDEOS")
        assumeTrue(lib != null && dir != null)
        assertTrue(org.hearth.messenger.media.Native.ready)
        val files = File(dir!!).listFiles()!!.filter { it.isFile && it.extension != "png" }.sorted()
        val server = MockWebServer()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val b = File(dir, request.path!!.trimStart('/')).readBytes()
                val (from, to) = request.getHeader("Range")!!.removePrefix("bytes=").split('-').map { it.toInt() }
                return MockResponse().setResponseCode(206).setBody(Buffer().write(b, from, to + 1 - from))
            }
        }
        server.start()
        for (f in files) {
            val near = softStill(ChannelIo.of(f), 640)
            val web = WebFile(OkHttpClient(), server.url("/" + f.name).toString(), f.length())
            val far = softStill(web.open(), 640)
            assertNotNull(f.name, near)
            assertNotNull(f.name, far)
            assertTrue(f.name + near!!.second, near.second in 3500..4500)
            assertTrue(near.first.sameAs(far!!.first))
            val sound = Track.open(web.open(), sound = true)
            sound?.use { t ->
                assertTrue(t.seek(2.0))
                val b = ShortArray(2048)
                var n = 0
                while (true) { val k = t.sound(b); if (k == 0) break; n += k }
                assertEquals(f.name, 2.0, n / 48000.0, 0.15)
            }
            println("ok ${f.name} ${near.first.width}x${near.first.height} ${near.second} ms, sound ${sound != null}")
        }
        server.shutdown()
    }
}
