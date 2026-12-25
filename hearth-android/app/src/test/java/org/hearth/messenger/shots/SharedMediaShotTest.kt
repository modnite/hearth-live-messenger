package org.hearth.messenger.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import androidx.navigation.compose.rememberNavController
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okio.Buffer
import org.hearth.messenger.HearthApp
import org.hearth.messenger.data.RoomMediaItem
import org.hearth.messenger.ui.chat.AudioBubble
import org.hearth.messenger.ui.chat.LocalOverlayHost
import org.hearth.messenger.ui.chat.MediaViewer
import org.hearth.messenger.ui.chat.OverlayHost
import org.hearth.messenger.ui.chat.OverlayLayers
import org.hearth.messenger.ui.chat.SharedMediaScreen
import org.hearth.messenger.ui.chat.VoiceBubble
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthTheme
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.ByteArrayOutputStream
import java.io.File

/** The real app; WorkManager, which Android starts before it on a phone, is started by hand. */
class TestHearthApp : HearthApp() {
    override fun onCreate() {
        if (!androidx.work.WorkManager.isInitialized()) androidx.work.WorkManager.initialize(this, androidx.work.Configuration.Builder().build())
        super.onCreate()
    }
}

/**
 * The shared media browser and its viewer, against a small server in the test. HEARTH_SHOT_PHOTOS=<folder of jpgs> puts real pictures in.
 * Run: ./gradlew :app:testDebugUnitTest --tests '*SharedMediaShotTest*' → app/build/shots/shared-*.png
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = TestHearthApp::class)
class SharedMediaShotTest {
    private val server = MockWebServer()
    private val app get() = ApplicationProvider.getApplicationContext<HearthApp>()
    private val day = 86_400_000L
    private val newest = 1_797_800_000_000L
    private fun at(i: Int) = newest - i * 2 * day

    private fun picture(i: Int): ByteArray {
        System.getenv("HEARTH_SHOT_PHOTOS")?.let { dir -> File(dir).listFiles { f -> f.extension == "jpg" }?.sorted()?.let { return it[i % it.size].readBytes() } }
        val b = Bitmap.createBitmap(400, 300, Bitmap.Config.ARGB_8888)
        Canvas(b).drawColor(Color.HSVToColor(floatArrayOf(i * 37f % 360, 0.5f, 0.8f)))
        return ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    }

    private fun item(id: String, name: String, mime: String, i: Int) =
        """{"id":"$id","filename":"$name","mime":"$mime","size":${84_000 * (i + 1)},"createdAt":${at(i)},"messageId":"m-$id","userId":"${if (i % 3 == 0) "me" else "ada"}"}"""

    @Before fun serve() {
        val media = (0 until 24).map { item("p$it", "IMG_$it.jpg", "image/jpeg", it) } +
            listOf(item("d1", "Menu draft.pdf", "application/pdf", 1), item("d2", "Packing list.txt", "text/plain", 4), item("d3", "Trip photos.zip", "application/zip", 14), item("s1", "Midnight Train (live).flac", "audio/flac", 2)) +
            listOf(item("v1", "voice-1.m4a", "audio/mp4", 2), item("v2", "voice-2.m4a", "audio/mp4", 11))
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.requestUrl!!.encodedPath
                fun json(s: String) = MockResponse().setHeader("Content-Type", "application/json").setBody(s)
                return when {
                    path == "/api/rooms/r1/media" -> json("""{"media":[${if (request.requestUrl!!.queryParameter("before") == null) media.joinToString(",") else ""}]}""")
                    path == "/api/auth/login" || path == "/api/auth/me" -> json("""{"user":{"id":"me","username":"bee","displayName":"Bee"}}""")
                    path == "/api/rooms" -> json("""{"rooms":[{"id":"r1","kind":"dm","members":[{"id":"me","displayName":"Bee"},{"id":"ada","displayName":"Ada"}]}]}""")
                    path == "/api/attachments/d2" -> MockResponse().setHeader("Content-Type", "text/plain").setBody("Tent\nTwo sleeping bags\nTorch and batteries\nMap\n")
                    path.startsWith("/api/attachments/p") -> MockResponse().setHeader("Content-Type", "image/jpeg").setBody(Buffer().write(picture(path.substringAfterLast("/p").toInt())))
                    else -> MockResponse().setResponseCode(404).setBody("{}")
                }
            }
        }
        server.start()
        // Without the app's animated-picture decoder, which the JVM has no Android codec for.
        coil.Coil.setImageLoader(coil.ImageLoader.Builder(app).okHttpClient(app.client).build())
        runBlocking { withTimeout(20_000) { app.repo.signIn(server.url("/").toString(), "bee", "test"); app.repo.refreshAll() } }
    }

    @After fun stop() = server.shutdown()

    private fun ComposeUiTest.capture(name: String) {
        val out = File("build/shots/$name.png").also { it.parentFile?.mkdirs() }.path
        // Nothing is drawn between captures here, and a picture starts fading in when it is first drawn: one to start it, one to keep.
        repeat(2) { onRoot().captureRoboImage(out); settle(300) }
    }

    /** As the activity lays it out: the viewer is a layer over the app. */
    @Composable
    private fun Screen(content: @Composable () -> Unit) {
        val host = remember { OverlayHost() }
        HearthTheme { CompositionLocalProvider(LocalOverlayHost provides host) { content(); OverlayLayers(host) } }
    }

    /** Pictures come over a real connection, which the test's own clock does not wait for. */
    private fun ComposeUiTest.settle(ms: Long = 1500) {
        val until = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < until) { mainClock.advanceTimeBy(100); org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(100)); waitForIdle(); Thread.sleep(50) }
        waitForIdle()
    }

    private fun browse(body: ComposeUiTest.() -> Unit) = runComposeUiTest {
        setContent { Screen { SharedMediaScreen(rememberNavController(), "r1") } }
        waitUntil(timeoutMillis = 10_000) { onAllNodesWithContentDescription("IMG_0.jpg").fetchSemanticsNodes().isNotEmpty() }
        settle()
        body()
    }

    @Test fun browserAndViewer() = browse {
        capture("shared-photos")
        onNodeWithText("Files").performClick()
        settle(300)
        capture("shared-files")
        onNodeWithText("Packing list.txt").performClick()
        settle()
        capture("shared-text")
    }

    /** A sound file is not a voice note: it has its name and Save. */
    @Test fun soundFiles() = runComposeUiTest {
        fun a(name: String, mime: String) = org.hearth.messenger.data.Attachment(name, name, mime, 31_200_000)
        setContent {
            Screen {
                androidx.compose.foundation.layout.Column(androidx.compose.ui.Modifier.background(H.Surface).padding(12.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(10.dp)) {
                    Box(androidx.compose.ui.Modifier.background(H.Sky3).padding(8.dp)) { AudioBubble(a("Midnight Train (live, the long one from the second night).flac", "audio/flac"), "r1", mine = false) }
                    Box(androidx.compose.ui.Modifier.background(H.OutTop).padding(8.dp)) { AudioBubble(a("demo mix 4.wav", "audio/wav"), "r1", mine = true) }
                    Box(androidx.compose.ui.Modifier.background(H.Sky3).padding(8.dp)) { VoiceBubble(org.hearth.messenger.data.Attachment("v", "voice-1734980000123.aac", "audio/aac", 112_000), "r1", mine = false) }
                }
            }
        }
        onNodeWithText("demo mix 4.wav").assertExists()
        capture("sound-files")
    }

    @Test fun voice() = browse {
        onNodeWithText("Voice").performClick()
        settle(300)
        capture("shared-voice")
    }

    @Test fun viewerSwipes() = browse {
        onNodeWithContentDescription("IMG_4.jpg").performClick()
        settle()
        capture("shared-viewer")
        onRoot().performTouchInput { swipeLeft() }
        settle()
        capture("shared-viewer-next")
    }

    @Test
    @Config(qualifiers = "w844dp-h390dp-land-xhdpi")
    fun onItsSide() = browse {
        capture("shared-photos-land")
        onNodeWithContentDescription("IMG_3.jpg").performClick()
        settle()
        capture("shared-viewer-land")
        onRoot().performTouchInput { doubleClick(center) }
        settle(600)
        capture("shared-viewer-zoomed")
    }

    /** With a mouse (DeX), the wheel over the strip goes one on for each notch and stops at the ends; over the picture it still zooms. */
    @Test fun wheelOverTheStrip() = browse {
        onNodeWithContentDescription("IMG_4.jpg").performClick()
        settle()
        fun wheel(notches: Int, up: Boolean, y: (Float) -> Float = { it - 40f }) {
            onRoot().performMouseInput { moveTo(androidx.compose.ui.geometry.Offset(width / 2f, y(height.toFloat()))); repeat(notches) { scroll(if (up) -1f else 1f) } }
            settle()
        }
        fun shown(i: Int) = onNodeWithText(java.text.SimpleDateFormat("d MMMM yyyy", java.util.Locale.getDefault()).format(java.util.Date(at(i))), substring = true).assertExists()
        shown(4)
        wheel(3, up = false)
        shown(7)
        wheel(2, up = true)
        shown(5)
        wheel(9, up = true)
        shown(0)
        wheel(2, up = true) { it / 2 }
        shown(0)
        capture("shared-viewer-wheel-zoom")
    }

    /** Opened from a message, the viewer has one picture until the list is here; it must stay on that one, and say which message it is in. */
    @Test fun openedFromAMessage() = runComposeUiTest {
        var asked = ""
        setContent {
            Screen { MediaViewer("r1", RoomMediaItem("p7", "IMG_7.jpg", "image/jpeg", createdAt = at(7), messageId = "m-p7", userId = "ada"), onShowInChat = { asked = it }) {} }
        }
        waitUntil(timeoutMillis = 10_000) { onAllNodesWithContentDescription("IMG_8.jpg").fetchSemanticsNodes().isNotEmpty() }
        settle()
        capture("shared-from-message")
        onNodeWithContentDescription("Show in chat").performClick()
        assertEquals("m-p7", asked)
    }
}
