package org.hearth.messenger.shots

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.chat.EmojiPanel
import org.hearth.messenger.ui.hearth.chat.EmojiSection
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** The expanded emoji picker with the Unicode groups from res/raw/emoji_groups.txt. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1000dp-h900dp-xhdpi", application = android.app.Application::class)
class EmojiPickerShotTest {
    private val groups: List<Pair<String, List<String>>> by lazy {
        val out = ArrayList<Pair<String, MutableList<String>>>()
        File("src/main/res/raw/emoji_groups.txt").readLines().forEach { l ->
            when {
                l.startsWith("#") || l.isBlank() -> {}
                l.startsWith("@") -> out.add(l.substring(1) to ArrayList())
                else -> out.last().second.add(l.substringBefore('\t'))
            }
        }
        out
    }
    private val icons = mapOf(
        "Smileys & Emotion" to "😀", "People & Body" to "👋", "Animals & Nature" to "🐻", "Food & Drink" to "🍔",
        "Travel & Places" to "🚗", "Activities" to "⚽", "Objects" to "💡", "Symbols" to "🔣", "Flags" to "🏁",
    )
    // As in the app, emoji the font cannot draw are left out (this test font is older than a current phone's).
    private fun sections(): List<EmojiSection> {
        val paint = android.graphics.Paint()
        return listOf(EmojiSection("Recently used", "🕘", listOf("👍", "😂", "❤️", "🙏", "🔥", "😮"))) +
            groups.map { (g, l) -> EmojiSection(g, icons[g] ?: l.first(), l.filter { paint.hasGlyph(it) }) }
    }

    @Test fun groupsMatchUnicode() {
        assertEquals(
            listOf("Smileys & Emotion", "People & Body", "Animals & Nature", "Food & Drink", "Travel & Places", "Activities", "Objects", "Symbols", "Flags"),
            groups.map { it.first },
        )
        fun groupOf(e: String) = groups.first { e in it.second }.first
        assertEquals("Smileys & Emotion", groupOf("😀"))
        assertEquals("Smileys & Emotion", groupOf("❤️"))
        assertEquals("People & Body", groupOf("👋"))
        assertEquals("Animals & Nature", groupOf("🌹"))
        assertEquals("Food & Drink", groupOf("🍔"))
        assertEquals("Travel & Places", groupOf("🌙"))
        assertEquals("Activities", groupOf("🎮"))
        assertEquals("Objects", groupOf("💡"))
        assertEquals("Symbols", groupOf("✅"))
        assertEquals("Flags", groupOf("🏁"))
    }

    @Test fun phone() = shot("e1-emoji-picker", 390, 560) {
        HearthTheme { EmojiPanel(listOf("Emoji", "GIFs", "Stickers"), 0, {}, "", {}, emptyList(), {}, Modifier.fillMaxSize(), sections = sections()) }
    }

    @Test fun opened() {
        listOf(2 to "people", 3 to "animals", 4 to "food", 5 to "travel", 6 to "activities", 7 to "objects", 8 to "symbols", 9 to "flags").forEach { (i, n) ->
            shot("e3-emoji-$n", 390, 560) {
                HearthTheme { EmojiPanel(listOf("Emoji", "GIFs", "Stickers"), 0, {}, "", {}, emptyList(), {}, Modifier.fillMaxSize(), sections = sections(), startSection = i) }
            }
        }
    }
}
