package org.hearth.messenger.shots

import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.*
import androidx.test.core.app.ApplicationProvider
import com.github.takahirom.roborazzi.captureRoboImage
import org.hearth.messenger.HearthApp
import org.hearth.messenger.SendQualityTest
import org.hearth.messenger.ui.chat.LocalOverlayHost
import org.hearth.messenger.ui.chat.OverlayHost
import org.hearth.messenger.ui.chat.OverlayLayers
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.send.Outgoing
import org.hearth.messenger.ui.send.SendScreen
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** The send screen and its editor, worked with fingers. HEARTH_TEST_PHOTO=<jpg> uses a real photo. → app/build/shots/send-*.png */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = TestHearthApp::class)
class SendScreenShotTest {
    private val app get() = ApplicationProvider.getApplicationContext<HearthApp>()
    private val uris = (0..2).map { Uri.parse("content://test/$it.jpg") }
    private var sent: List<Outgoing>? = null

    @Before fun files() {
        // SITE_PICS: the website's sample photo (tools/site-shots)
        val bytes = System.getenv("SITE_PICS")?.let { java.io.File(it, "canoe.jpg").readBytes() } ?: SendQualityTest.photo(1600, 1200)
        org.robolectric.Robolectric.setupContentProvider(SendQualityTest.Provider::class.java, "test")
        for (u in uris) Shadows.shadowOf(app.contentResolver).registerInputStreamSupplier(u) { bytes.inputStream() }
    }

    @Composable private fun Screen(uris: List<Uri> = this.uris) {
        val host = remember { OverlayHost() }
        HearthTheme { CompositionLocalProvider(LocalOverlayHost provides host) { SendScreen(uris, "The usual place, 7 ok?", true, { l, _, _ -> sent = l }) {}; OverlayLayers(host) } }
    }

    private fun ComposeUiTest.capture(name: String) {
        val out = File("build/shots/$name.png").also { it.parentFile?.mkdirs() }.path
        repeat(2) { onRoot().captureRoboImage(out); settle(150) }
    }
    private fun ComposeUiTest.settle(ms: Long = 500) {
        val until = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < until) { mainClock.advanceTimeBy(50); org.robolectric.shadows.ShadowLooper.idleMainLooper(); Thread.sleep(20) }
    }
    private fun ComposeUiTest.photo(x: Float, y: Float) = onNodeWithContentDescription("Photo").let { n -> val s = n.fetchSemanticsNode().size; Offset(s.width * x, s.height * y) }
    private fun ComposeUiTest.drag(x0: Float, y0: Float, x1: Float, y1: Float) {
        val a = photo(x0, y0); val b = photo(x1, y1)
        onNodeWithContentDescription("Photo").performTouchInput { swipe(a, b, 300) }
        settle(100)
    }

    private fun run(low: Boolean, name: String) = runComposeUiTest {
        mainClock.autoAdvance = false
        setContent { Screen() }
        settle(2500)
        capture("$name-first")
        onNodeWithContentDescription("Crop").performClick(); settle(100)
        onNodeWithText("4:3").performClick(); settle(100)
        onNodeWithContentDescription("Straighten").performTouchInput { swipe(center, center + Offset(-60f, 0f), 200) }; settle(100)
        capture("$name-crop")
        onNodeWithContentDescription("Turn left").performClick(); onNodeWithContentDescription("Undo").performClick()
        onNodeWithContentDescription("Done").performClick(); settle(100)
        onNodeWithContentDescription("Draw").performClick(); settle(100)
        onNodeWithContentDescription("Arrow").performClick(); settle(50); drag(0.3f, 0.7f, 0.55f, 0.55f)
        onNodeWithContentDescription("Circle").performClick(); settle(50); drag(0.55f, 0.4f, 0.8f, 0.55f)
        onNodeWithContentDescription("Yellow").performClick(); onNodeWithContentDescription("Highlighter").performClick(); settle(50); drag(0.1f, 0.6f, 0.4f, 0.61f)
        capture("$name-draw")
        onNodeWithContentDescription("Done").performClick(); settle(100)
        onNodeWithContentDescription("Text").performClick(); settle(200)
        onNodeWithContentDescription("Words").performTextInput("Here at 7 😄"); settle(100)
        capture("$name-typing")
        onNodeWithText("Boxed").performClick(); onNodeWithContentDescription("Blue").performClick(); settle(50)
        onNodeWithContentDescription("Photo").performTouchInput { click(Offset(20f, 20f)) }; settle(100)
        drag(0.5f, 0.5f, 0.35f, 0.75f.coerceAtMost(if (low) 0.6f else 0.6f))
        capture("$name-text")
        onNodeWithContentDescription("Done").performClick(); settle(100)
        onNodeWithContentDescription("Hide").performClick(); settle(100)
        drag(0.8f, 0.64f, 0.96f, 0.69f)
        capture("$name-hide")
        onNodeWithContentDescription("Done").performClick(); settle(300)
        capture("$name-done")
        assertEquals(6, onNodeWithContentDescription("Send").let { it.performClick(); sent!![0].live!!.marks.size + 1 })
        assertTrue(sent!![0].edited && !sent!![1].edited)
    }

    @Test fun phone() = run(false, "send")

    @Test @Config(qualifiers = "w844dp-h390dp-land-xhdpi") fun onItsSide() = run(true, "send-land")

    /** A video: its film strip, an end pulled in, the sound off. (Its own picture isn't drawn here: there is no video decoder.) */
    @Test fun video() = runComposeUiTest {
        mainClock.autoAdvance = false
        val clip = Uri.parse("content://test/v.mp4")
        val from = org.robolectric.shadows.util.DataSource.toDataSource(app, clip)
        val photo = SendQualityTest.photo(640, 480).let { android.graphics.BitmapFactory.decodeByteArray(it, 0, it.size) }
        org.robolectric.shadows.ShadowMediaMetadataRetriever.addMetadata(from, android.media.MediaMetadataRetriever.METADATA_KEY_DURATION, "21000")
        for (i in 0 until 10) org.robolectric.shadows.ShadowMediaMetadataRetriever.addFrame(from, 1_050_000L + i * 2_100_000L, photo)
        org.robolectric.shadows.ShadowMediaMetadataRetriever.addFrame(from, 500_000L, photo)
        setContent { Screen(listOf(clip) + uris) }
        settle(2000)
        capture("send-video-first")
        onNodeWithContentDescription("Trim").performTouchInput { swipe(Offset(8f, centerY), Offset(width * 0.3f, centerY), 300) }; settle(100)
        onNodeWithContentDescription("Trim").performTouchInput { swipe(Offset(width - 8f, centerY), Offset(width * 0.7f, centerY), 300) }; settle(100)
        onNodeWithContentDescription("Sound is on").performClick(); settle(200)
        capture("send-video")
        onNodeWithContentDescription("Send").performClick()
        val cut = sent!![0].cut!!
        assertTrue("$cut", cut.mute && cut.from in 4000..8000 && cut.to in 13000..17000)
    }
}
