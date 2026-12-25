package org.hearth.messenger.shots

import androidx.compose.foundation.layout.*
import androidx.compose.ui.Modifier
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Voice notes turned off: the lines in the chat, the round button as Send, and the attach drawer without Voice note. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h640dp-xxhdpi", application = android.app.Application::class)
class VoiceNotesOffShotTest {
    private fun chat(name: String, off: Boolean, drawer: Boolean, last: String) = shot(name, 360, 640) {
        HearthTheme {
            Column(Modifier.fillMaxSize()) {
                TitleBar("mira", {}) {}
                Box(Modifier.weight(1f)) {
                    Transcript(
                        listOf(Line.Msg("1", false, "mira says:", "beach on Saturday?", "9:30"), Line.Msg("2", true, "You say:", "yes! 10:30 at the station", "9:31"), Line.System("3", last)),
                        null, modifier = Modifier.fillMaxSize(),
                    )
                    if (drawer) DrawerPlace(1, {}) { _, _ -> AttachDrawer(SendPreview(true, ""), {}, {}, {}, {}, maxHeight = AttachDrawerHeight, voiceNotes = !off) }
                }
                Composer("", {}, {}, {}, {}, {}, {}, onNudge = {}, voiceNotes = !off)
            }
        }
    }

    @Test fun theirs() = chat("vn1-theirs-off", off = false, drawer = false, last = "Mira has voice notes turned off.")
    @Test fun mine() = chat("vn2-mine-off", off = true, drawer = false, last = "Sam sent a voice note. You have voice notes turned off.")
    @Test fun attach() = chat("vn3-attach-off", off = true, drawer = true, last = "")
}
