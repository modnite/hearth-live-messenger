package org.hearth.messenger.ui

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.click
import androidx.compose.ui.test.runComposeUiTest
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.ShortChatHeader
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * che, 1.20.0-beta1 on the S23: "Tapping on call or nudge triggers a tap of the profile pic instead."
 * A finger lands a little off the small words; that tap must still reach Nudge or Call, never the details.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xxhdpi", application = android.app.Application::class)
class ChatHeaderTapTest {
    private val head = ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true)

    private fun check(landscape: Boolean) = runComposeUiTest {
        val taps = mutableListOf<String>()
        setContent {
            HearthTheme {
                if (landscape) ShortChatHeader(head, {}, { taps += "details" }, { taps += "nudge" }, { taps += "call" }, { taps += "more" })
                else ConversationHeader(head, {}, { taps += "details" }, { taps += "nudge" }, { taps += "call" }, { taps += "more" })
            }
        }
        val off = 12f * density.density // 12 dp below the word, where a fingertip often lands
        val got = mutableListOf<String>()
        for (w in listOf("Call", "Nudge")) {
            for ((label, at) in listOf<Pair<String, androidx.compose.ui.test.TouchInjectionScope.() -> Offset>>(
                "below" to { Offset(centerX, bottom + off) }, "centre" to { center },
            )) {
                taps.clear(); waitForIdle()
                onNodeWithText(w, useUnmergedTree = true).performTouchInput { click(at()) }
                waitForIdle()
                got += "$w $label -> ${taps.joinToString()}"
            }
        }
        assertEquals(
            listOf("Call below -> call", "Call centre -> call", "Nudge below -> nudge", "Nudge centre -> nudge"), got,
        )
    }

    @Test fun portraitWordsGetTheirTaps() = check(false)
    @Test fun landscapeWordsGetTheirTaps() = check(true)
}
