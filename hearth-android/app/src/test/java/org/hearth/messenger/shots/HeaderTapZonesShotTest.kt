package org.hearth.messenger.shots

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.runComposeUiTest
import com.github.takahirom.roborazzi.captureRoboImage
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** The chat header and where each tap goes (bounds written next to the picture, for the annotated render). */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class HeaderTapZonesShotTest {
    @Test fun zones() = runComposeUiTest {
        setContent { HearthTheme { ConversationHeader(ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true), {}, {}, {}, {}, {}) } }
        onRoot().captureRoboImage("build/shots/h1-header.png")
        val out = StringBuilder()
        for (w in listOf("mira", "Nudge", "Call", "More", "‹")) {
            val b = onNodeWithText(w, substring = true).fetchSemanticsNode().boundsInRoot
            out.append("$w ${b.left} ${b.top} ${b.right} ${b.bottom}\n")
        }
        File("build/shots/h1-header.txt").writeText(out.toString())
    }
}
