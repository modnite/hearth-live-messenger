package org.hearth.messenger

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.hearth.messenger.data.Quality
import org.hearth.messenger.shots.TestHearthApp
import org.hearth.messenger.ui.send.Outgoing
import org.hearth.messenger.ui.send.sendOutgoing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.ByteArrayOutputStream

/** What a photo is when it reaches the server, HD and standard: the bytes of the upload itself, not what the button says. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = TestHearthApp::class)
class SendQualityTest {
    private val app get() = ApplicationProvider.getApplicationContext<HearthApp>()

    @Test fun uploadsWhatTheQualitySays() {
        val got = java.util.concurrent.LinkedBlockingQueue<ByteArray>()
        val server = MockWebServer()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                fun json(s: String) = MockResponse().setHeader("Content-Type", "application/json").setBody(s)
                val path = request.requestUrl!!.encodedPath
                return when {
                    path == "/api/auth/login" || path == "/api/auth/me" -> json("""{"user":{"id":"me","username":"bee","displayName":"Bee"}}""")
                    path == "/api/rooms" -> json("""{"rooms":[{"id":"r1","kind":"dm","members":[{"id":"me","displayName":"Bee"},{"id":"ada","displayName":"Ada"}]}]}""")
                    request.method == "POST" && request.bodySize > 10_000 -> {
                        val all = request.body.readByteArray()
                        val from = (0 until all.size - 2).first { all[it] == 0xFF.toByte() && all[it + 1] == 0xD8.toByte() && all[it + 2] == 0xFF.toByte() }
                        got.add(all.copyOfRange(from, all.size))
                        json("""{"message":{"id":"m${got.size}","roomId":"r1","userId":"me","body":"","createdAt":1}}""")
                    }
                    else -> MockResponse().setResponseCode(404).setBody("{}")
                }
            }
        }
        server.start()
        val original = photo(4000, 3000)
        val uri = Uri.parse("content://test/photo.jpg")
        val resolver = Shadows.shadowOf(app.contentResolver)
        resolver.registerInputStreamSupplier(uri) { original.inputStream() }
        org.robolectric.Robolectric.setupContentProvider(Provider::class.java, "test")
        runBlocking {
            app.repo.signIn(server.url("/").toString(), "bee", "test"); app.repo.refreshAll()
            fun size(b: ByteArray) = BitmapFactory.Options().apply { inJustDecodeBounds = true }.also { BitmapFactory.decodeByteArray(b, 0, b.size, it) }.let { it.outWidth to it.outHeight }
            for (q in listOf(null, Quality.HD, Quality.Standard)) {
                app.repo.sendUri("r1", uri, "", q)
                val b = got.poll(5, java.util.concurrent.TimeUnit.SECONDS)!!
                println("SENT $q: ${b.size / 1024} KB ${size(b)} (original ${original.size / 1024} KB ${size(original)})")
                if (q == Quality.Standard) { assertEquals(2048, size(b).first); assertTrue(b.size < original.size / 2) }
                if (q == Quality.HD) assertTrue(size(b).first > 2048)
            }
            // An edited photo goes as edited, at the size its quality says.
            val item = Outgoing.of(app, uri)
            item.ready(1f, 0.75f)
            item.live = item.live!!.cropTo(1f)
            app.repo.sendOutgoing(app, "r1", item, "", Quality.Standard, android.graphics.Typeface.DEFAULT, {}) { _, _ -> }
            assertEquals(2048 to 2048, size(got.poll(5, java.util.concurrent.TimeUnit.SECONDS)!!))
        }
        server.shutdown()
    }

    companion object {
        /** Fine detail all over; HEARTH_TEST_PHOTO=<jpg> takes a real one instead. */
        fun photo(w: Int, h: Int): ByteArray {
            System.getenv("HEARTH_TEST_PHOTO")?.let { return java.io.File(it).readBytes() }
            val r = java.util.Random(4)
            val px = IntArray(w * h) { val v = 90 + r.nextInt(60) + (it % w) * 66 / w; android.graphics.Color.rgb(v, v * 3 / 4, 200 - v / 2) }
            val b = android.graphics.Bitmap.createBitmap(px, w, h, android.graphics.Bitmap.Config.ARGB_8888)
            return ByteArrayOutputStream().also { b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 97, it) }.toByteArray()
        }
    }

    class Provider : android.content.ContentProvider() {
        override fun onCreate() = true
        override fun query(u: Uri, p: Array<String>?, s: String?, a: Array<String>?, o: String?): android.database.Cursor? = null
        override fun getType(uri: Uri) = if (uri.path!!.endsWith(".mp4")) "video/mp4" else "image/jpeg"
        override fun insert(uri: Uri, v: android.content.ContentValues?): Uri? = null
        override fun delete(uri: Uri, s: String?, a: Array<String>?) = 0
        override fun update(uri: Uri, v: android.content.ContentValues?, s: String?, a: Array<String>?) = 0
    }
}
