package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.SentimentSatisfied
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Mockup only (che, Dec 20): emoji and paperclip inside the message box, Send doubles as the voice-note button. Not wired into the app. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class ComposerMockShotTest {
    @Composable
    private fun MockComposer(text: String, drawerOpen: Boolean = false) {
        Row(
            Modifier.fillMaxWidth().background(H.composer).drawBehind { drawLine(H.Line, Offset(0f, 0f), Offset(size.width, 0f), 1.dp.toPx()) }
                .padding(start = 10.dp, end = 10.dp, top = 8.dp, bottom = 10.dp),
            verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val shape = RoundedCornerShape(27.dp, 27.dp, 27.dp, 8.dp)
            Row(
                Modifier.weight(1f).heightIn(min = 54.dp).clip(shape).background(H.InputFill).border(1.dp, H.InputLine, shape).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
                    Icon(if (drawerOpen) Icons.Filled.Keyboard else Icons.Outlined.SentimentSatisfied, null, tint = H.Section, modifier = Modifier.size(22.dp))
                }
                Text(text.ifEmpty { "Message" }, style = H.body.copy(color = if (text.isEmpty()) H.Hint else H.Text), modifier = Modifier.weight(1f).padding(vertical = 11.dp))
                Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
                    Icon(Icons.Filled.AttachFile, null, tint = H.Section, modifier = Modifier.size(22.dp).graphicsLayer { rotationZ = 45f })
                }
                Box(Modifier.padding(start = 2.dp, end = 0.dp).size(46.dp).clip(CircleShape).background(H.glossy).border(1.dp, H.OutLine, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(if (text.isBlank()) Icons.Filled.Mic else Icons.AutoMirrored.Filled.Send, null, tint = H.NavOnText, modifier = Modifier.size(22.dp))
                }
            }

        }
    }

    @Composable
    private fun Screen(text: String, drawerOpen: Boolean = false) = HearthTheme {
        Column(Modifier.fillMaxSize()) {
            TitleBar("mira", {}) {}
            Transcript(listOf(Line.Msg("1", false, "mira says:", "Send me a photo?", "9:39"), Line.Msg("2", true, "You say:", "One sec", "9:40")), null, modifier = Modifier.weight(1f))
            MockComposer(text, drawerOpen)
            if (drawerOpen) Box(Modifier.fillMaxWidth()) {
                EmojiPanel(
                    listOf("Emoji", "GIFs", "Stickers"), 0, {}, "", {}, emptyList(), {}, Modifier.drawerSheet().height(300.dp),
                    sections = listOf(EmojiSection("Smileys & Emotion", "😀", listOf("😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃", "😉", "😊", "😇", "🥰", "😍", "🤩", "😘", "😗", "😚", "😙", "😋", "😛", "😜", "🤪"))),
                )
            }
        }
    }

    @Test fun empty() = shot("m1-composer-empty", 360, 780) { Screen("") }
    @Test fun typing() = shot("m2-composer-typing", 360, 780) { Screen("On my way, see you at 8") }
    @Test fun drawer() = shot("m3-composer-emoji-open", 360, 780) { Screen("", drawerOpen = true) }

    /** Mockup (che, Dec 20): recording a voice note inside the same message box. */
    @Composable
    private fun MockRecording(time: String, levels: List<Float>) {
        Row(
            Modifier.fillMaxWidth().background(H.composer).drawBehind { drawLine(H.Line, Offset(0f, 0f), Offset(size.width, 0f), 1.dp.toPx()) }
                .padding(start = 10.dp, end = 10.dp, top = 8.dp, bottom = 10.dp),
        ) {
            val shape = RoundedCornerShape(27.dp, 27.dp, 27.dp, 8.dp)
            Row(
                Modifier.weight(1f).heightIn(min = 54.dp).clip(shape).background(H.InputFill).border(1.dp, H.InputLine, shape).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
                    Icon(Icons.Outlined.Delete, null, tint = H.Danger, modifier = Modifier.size(22.dp))
                }
                Box(Modifier.padding(start = 4.dp).size(10.dp).clip(CircleShape).background(H.Danger))
                Text(time, style = H.bold, modifier = Modifier.padding(start = 8.dp, end = 10.dp))
                Row(Modifier.weight(1f).height(26.dp), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                    levels.forEach { l -> Box(Modifier.width(3.dp).fillMaxHeight(0.15f + 0.85f * l).clip(RoundedCornerShape(2.dp)).background(H.Accent)) }
                }
                Box(Modifier.padding(start = 8.dp, end = 0.dp).size(46.dp).clip(CircleShape).background(H.glossy).border(1.dp, H.OutLine, CircleShape), contentAlignment = Alignment.Center) {
                    Icon(Icons.AutoMirrored.Filled.Send, null, tint = H.NavOnText, modifier = Modifier.size(22.dp))
                }
            }
        }
    }

    private val wave = listOf(0.1f, 0.3f, 0.6f, 0.4f, 0.8f, 0.5f, 0.9f, 0.7f, 0.3f, 0.5f, 0.2f, 0.6f, 1f, 0.7f, 0.4f, 0.6f, 0.3f, 0.8f, 0.5f, 0.2f, 0.4f, 0.7f, 0.5f, 0.3f, 0.6f, 0.4f, 0.2f, 0.1f, 0.3f, 0.2f)

    @Test fun recording() = shot("m4-composer-recording", 360, 780) {
        HearthTheme {
            Column(Modifier.fillMaxSize()) {
                TitleBar("mira", {}) {}
                Transcript(listOf(Line.Msg("1", false, "mira says:", "Send me a photo?", "9:39"), Line.Msg("2", true, "You say:", "One sec", "9:40")), null, modifier = Modifier.weight(1f))
                Box(Modifier.background(H.composer).padding(start = 10.dp, end = 10.dp, top = 8.dp, bottom = 10.dp)) { RecordingBox("0:07", wave, {}, {}) }
            }
        }
    }
}
