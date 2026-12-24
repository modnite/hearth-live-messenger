package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.chat.Line
import org.hearth.messenger.ui.hearth.chat.Transcript
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Sticker-only messages sit on the wall with no bubble; a sticker with words keeps its bubble. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h640dp-xhdpi", application = android.app.Application::class)
class StickerShotTest {
    @Test fun stickers() = shot("s1-stickers", 390, 640) {
        HearthTheme {
            val lines = listOf(
                Line.Msg("a", false, "mira says:", "", "9:38", bare = true),
                Line.Msg("b", false, null, "That one's for you", "9:38"),
                Line.Msg("c", true, "You say:", "", "9:40", ticks = "✓✓", bare = true),
                Line.Msg("d", true, null, "", "9:41", ticks = "✓", bare = true, selected = true),
            )
            val sticker = mapOf("a" to "🐱", "c" to "🎉", "d" to "👍")
            Transcript(lines, null, modifier = Modifier.fillMaxSize(), attachmentFor = { m ->
                sticker[m.key]?.let { e -> { Box(Modifier.size(140.dp), contentAlignment = Alignment.Center) { Text(e, fontSize = 96.sp) } } }
            })
        }
    }
}
