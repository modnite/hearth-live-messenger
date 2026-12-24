package org.hearth.messenger.shots

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.*
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The nudge icon where it lives: in the message box and in the attach drawer. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h560dp-xxhdpi", application = android.app.Application::class)
class NudgeShotTest {
    private fun chat(name: String, dark: Boolean) = shot(name, 360, 560) {
        Snapshot.withMutableSnapshot { HearthLook.dark = dark; HearthLook.palette = HearthLook.paletteFor(dark, false, null) }
        HearthTheme {
            Column(Modifier.fillMaxSize()) {
                TitleBar("mira", {}) {}
                Box(Modifier.weight(1f)) {
                    Transcript(List(5) { Line.Msg("$it", it % 2 == 1, if (it % 2 == 1) "bee says:" else "mira says:", "Send me a photo?", "9:3$it") }, null, modifier = Modifier.fillMaxSize())
                    DrawerPlace(1, {}) { _, _ -> AttachDrawer(SendPreview(true, ""), {}, {}, {}, {}, maxHeight = AttachDrawerHeight) }
                }
                Composer("", {}, {}, {}, {}, {}, {}, onNudge = {})
            }
        }
    }

    @After fun reset() = Snapshot.withMutableSnapshot { HearthLook.palette = Palette.Light; HearthLook.dark = false }

    @Test fun light() = chat("n1-nudge-light", false)
    @Test fun dark() = chat("n2-nudge-dark", true)
}
