package org.hearth.messenger.shots

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.*
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** che (Dec 20): the attach drawer shows everything without scrolling, and the emoji drawer is the same height. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class DrawerHeightShotTest {
    @Composable
    private fun Chat(drawer: @Composable () -> Unit) = Column(Modifier.fillMaxSize()) {
        TitleBar("mira", {}) {}
        Box(Modifier.weight(1f)) {
            Transcript(List(9) { Line.Msg("$it", it % 2 == 1, if (it % 2 == 1) "bee says:" else "mira says:", "Send me a photo? 😀🥰👍", "9:3$it") }, null, modifier = Modifier.fillMaxSize())
            DrawerPlace(1, {}) { _, _ -> drawer() }
        }
        Composer("😀🥰👍", {}, {}, {}, {}, {}, {})
    }

    @Test fun attach() {
        var natural = 0f
        shot("d1-attach-drawer", 360, 780) {
            HearthTheme {
                val d = LocalDensity.current
                Chat { AttachDrawer(SendPreview(true, ""), {}, {}, {}, {}, Modifier.onSizeChanged { natural = with(d) { it.height.toDp().value } }, maxHeight = AttachDrawerHeight) }
            }
        }
        assertTrue("attach drawer needs $natural dp, AttachDrawerHeight is ${AttachDrawerHeight.value}", natural <= AttachDrawerHeight.value + 0.5f)
    }

    @Test fun emoji() = shot("d2-emoji-drawer", 360, 780) {
        HearthTheme {
            val smileys = listOf("😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩", "😘", "😗", "😚", "😙", "😋", "😛", "😜", "🤪", "😝", "🤑", "🤗", "🤭", "🤫", "🤔", "🤐", "🤨", "😐", "😑", "😶", "😏", "😒", "🙄", "😬", "😌", "😔", "😪", "😴", "😷", "🤒", "🤕", "🥳", "😎")
            Chat { Box(Modifier.fillMaxWidth()) {
                EmojiPanel(
                    listOf("Emoji", "GIFs", "Stickers"), 0, {}, "", {}, emptyList(), {}, Modifier.drawerSheet().height(AttachDrawerHeight),
                    sections = listOf(EmojiSection("Smileys & Emotion", "😀", smileys), EmojiSection("People & Body", "👋", listOf("👋", "👍", "🙏"))),
                )
            } }
        }
    }
}
