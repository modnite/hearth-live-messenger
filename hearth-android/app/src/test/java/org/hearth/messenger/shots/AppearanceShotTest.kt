package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthLook
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.Palette
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.Composer
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.chat.Line
import org.hearth.messenger.ui.hearth.chat.Transcript
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.ContactsList
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.SkyHeader
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The Appearance settings on the Hearth screens: each theme and accent on a chat and the chat list, and the three look switches.
 * Run: ./gradlew :app:testDebugUnitTest --tests '*AppearanceShotTest*'  →  app/build/shots/p-*.png
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class AppearanceShotTest {
    private val me = MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D)))

    @After fun reset() = Snapshot.withMutableSnapshot { HearthLook.palette = Palette.Light; HearthLook.dark = false; HearthLook.says = true; HearthLook.tiles = true; HearthLook.compact = false }

    // Written in a snapshot that is applied at once, as Compose expects of state changed outside composition.
    private fun look(dark: Boolean, black: Boolean = false, accent: Int? = null) = Snapshot.withMutableSnapshot {
        HearthLook.dark = dark
        HearthLook.palette = HearthLook.paletteFor(dark, black, accent)
    }

    private fun chat(name: String) = shot(name, 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(H.Surface)) {
                ConversationHeader(ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true), {}, {}, {}, {})
                Transcript(SampleLines, "mira is writing a message…", modifier = Modifier.weight(1f), attachmentFor = { m ->
                    if (m.key == "m4") ({ Box(Modifier.width(190.dp).height(90.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
                })
                Composer("", {}, {}, {}, {}, {}, {})
            }
        }
    }

    private fun list(name: String) = shot(name, 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(H.Surface)) {
                SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {})
                ChatsList(SampleChats, archived = 2, onOpen = {}, onMenu = {}, onArchived = {}, onNewChat = {}, modifier = Modifier.weight(1f))
                PillTabs(listOf("Chats", "Contacts", "Settings"), 0, {})
            }
        }
    }

    @Test fun light() { look(false); chat("p1-light-chat"); list("p1-light-list") }
    @Test fun dark() { look(true); chat("p2-dark-chat"); list("p2-dark-list") }
    @Test fun black() { look(true, black = true); chat("p3-black-chat"); list("p3-black-list") }
    @Test fun red() { look(false, accent = 0xFFD93025.toInt()); chat("p4-red-chat"); list("p4-red-list") }
    @Test fun purpleDark() { look(true, accent = 0xFF7048E8.toInt()); chat("p5-purple-dark-chat"); list("p5-purple-dark-list") }
    @Test fun graphite() { look(false, accent = 0xFF607D8B.toInt()); chat("p6-graphite-chat"); list("p6-graphite-list") }
    @Test fun green() { look(false, accent = 0xFF2E9E4F.toInt()); chat("p7-green-chat"); list("p7-green-list") }

    @Test fun compactOnly() {
        Snapshot.withMutableSnapshot { HearthLook.compact = true }
        chat("p9-compact-chat"); list("p9-compact-list")
    }

    @Test fun switchesOff() {
        Snapshot.withMutableSnapshot { HearthLook.tiles = false; HearthLook.compact = true; HearthLook.says = false }
        list("p8-plain-compact-list")
        shot("p8-plain-compact-contacts", 390, 844) {
            HearthTheme {
                Column(Modifier.fillMaxSize().background(H.Surface)) {
                    SkyHeader(me, "", {}, "Search contacts", {}, {}, {})
                    ContactsList(SampleBuddies, SampleRequests, "K7Q-4MX", "mira", {}, {}, {}, {}, {}, {}, {}, Modifier.weight(1f))
                }
            }
        }
    }

    @Test fun hearthBlueAccentIsTheLightPalette() {
        assertEquals(Palette.Light, HearthLook.paletteFor(false, false, null))
        assertEquals(Palette.Light, HearthLook.paletteFor(false, false, 0xFF2F93C4.toInt()))
        assertNotEquals(Palette.Light.BarBottom, HearthLook.paletteFor(false, false, 0xFFD93025.toInt()).BarBottom)
        // Presence keeps its meaning whatever the accent.
        assertEquals(Palette.Light.Online, HearthLook.paletteFor(false, false, 0xFFD93025.toInt()).Online)
    }
}
