package org.hearth.messenger.shots

import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.GroupAdd
import androidx.compose.material.icons.filled.Menu
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.home.ChatItem
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PreviewKind
import org.hearth.messenger.ui.hearth.home.SkyHeader
import org.hearth.messenger.ui.hearth.home.Buddy
import org.hearth.messenger.ui.hearth.home.ContactsList
import org.hearth.messenger.ui.hearth.home.Request
import org.hearth.messenger.ui.hearth.NoticeStrip
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.Chip
import org.hearth.messenger.ui.hearth.chat.Composer
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.chat.Line
import org.hearth.messenger.ui.hearth.chat.Transcript
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Text
import org.hearth.messenger.ui.hearth.H
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every Hearth screen with sample data, at the board's phone size (390 x 844 dp) and 2x, so each
 * render can be laid next to the same panel of the v2 boards. Also the evidence set for Design Hill Climb.
 * Run: ./gradlew :app:testDebugUnitTest --tests '*HearthScreensShotTest*'  →  app/build/shots/
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class HearthScreensShotTest {
    private val me = MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D)))

    @Test fun chatsTab() = shot("a1-chats", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {})
                ChatsList(SampleChats, archived = 2, onOpen = {}, onMenu = {}, onArchived = {}, onNewChat = {}, modifier = Modifier.weight(1f))
                PillTabs(listOf("Chats", "Contacts", "Settings"), 0, {})
            }
        }
    }

    @Test fun contactsTab() = shot("a2-contacts", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                SkyHeader(me, "", {}, "Search contacts", {}, {}, {}, corner = { Text("Add ＋", style = H.body.copy(fontSize = androidx.compose.ui.unit.TextUnit(12f, androidx.compose.ui.unit.TextUnitType.Sp), color = H.Section)) })
                NoticeStrip("2 contact requests are waiting.", "Review", onClose = {})
                ContactsList(SampleBuddies, SampleRequests, "K7Q-4MX", "mira", {}, {}, {}, {}, {}, {}, {}, Modifier.weight(1f))
                PillTabs(listOf("Chats", "Contacts", "Settings"), 1, {})
            }
        }
    }

    @Test fun contactsFolded() {
        androidx.test.core.app.ApplicationProvider.getApplicationContext<android.content.Context>()
            .getSharedPreferences("hearth_ui", android.content.Context.MODE_PRIVATE).edit().putStringSet("folded_contact_sections", setOf("Offline")).commit()
        shot("h3-contacts-folded", 390, 844) {
            HearthTheme {
                Column(Modifier.fillMaxSize().background(Color.White)) {
                    SkyHeader(me, "", {}, "Search contacts", {}, {}, {}, tabs = { org.hearth.messenger.ui.hearth.HeaderTabs(listOf("Chats", "Contacts", "Settings"), 1, {}) })
                    ContactsList(SampleBuddies, SampleRequests, "K7Q-4MX", "mira", {}, {}, {}, {}, {}, {}, {}, Modifier.weight(1f))
                }
            }
        }
    }

    @Test fun chatsTabsOnTop() = shot("h1-chats-tabs-top", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {}, tabs = { org.hearth.messenger.ui.hearth.HeaderTabs(listOf("Chats", "Contacts", "Settings"), 0, {}) }, actions = {
                    org.hearth.messenger.ui.hearth.HearthIconButton({}) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.PersonAdd, null, tint = H.Section, modifier = Modifier.size(22.dp)) }
                    org.hearth.messenger.ui.hearth.HearthIconButton({}) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.GroupAdd, null, tint = H.Section, modifier = Modifier.size(22.dp)) }
                    org.hearth.messenger.ui.hearth.HearthIconButton({}) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.Menu, null, tint = H.Section, modifier = Modifier.size(20.dp)) }
                })
                ChatsList(SampleChats, archived = 2, onOpen = {}, onMenu = {}, onArchived = {}, onNewChat = {}, modifier = Modifier.weight(1f))
            }
        }
    }

    @Test fun contactsTabsOnTop() = shot("h2-contacts-tabs-top", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                SkyHeader(me, "", {}, "Search contacts", {}, {}, {}, corner = { Text("Add ＋", style = H.body.copy(fontSize = androidx.compose.ui.unit.TextUnit(12f, androidx.compose.ui.unit.TextUnitType.Sp), color = H.Section)) },
                    tabs = { org.hearth.messenger.ui.hearth.HeaderTabs(listOf("Chats", "Contacts", "Settings"), 1, {}) })
                NoticeStrip("2 contact requests are waiting.", "Review", onClose = {})
                ContactsList(SampleBuddies, SampleRequests, "K7Q-4MX", "mira", {}, {}, {}, {}, {}, {}, {}, Modifier.weight(1f))
            }
        }
    }

    @Test fun directChat() = shot("a3-chat", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ConversationHeader(ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true), {}, {}, {}, {})
                Transcript(SampleLines, "mira is writing a message…", modifier = Modifier.weight(1f), attachmentFor = { m ->
                    if (m.key == "m4") ({ Box(Modifier.width(190.dp).height(90.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
                })
                Composer("", {}, {}, {}, {}, {}, {})
            }
        }
    }
}

val SampleBuddies = listOf(
    Buddy("mira", "mira", Presence.Online), Buddy("jonas", "jonas", Presence.Online, typing = true),
    Buddy("priya", "priya", Presence.Busy, "in a call"), Buddy("sam", "sam", Presence.Away),
    Buddy("lee", "lee", Presence.Offline), Buddy("noor", "noor", Presence.Offline),
)
val SampleRequests = listOf(Request("kai", "kai", true))
val SampleLines = listOf(
    Line.Msg("m1", false, "mira says:", "Which trail are we doing?", "9:39", chips = listOf(Chip("👍", 1, false))),
    Line.Msg("m2", true, "You say:", "Ridge loop, I think.", "9:40", ticks = "✓✓"),
    Line.System("s1", "mira just sent you a nudge."),
    Line.Msg("m4", false, "mira says:", "Perfect. Map attached.", "9:43", quote = "You: Ridge loop, I think."),
    Line.Note("n1", "Last message received at 9:43 AM"),
)

val SampleChats = listOf(
    ChatItem("1", "Weekend plans", "jonas: Ridge. Photo attached.", PreviewKind.Text, "9:43", 3, true, false, Picture(fallback = Color(0xFFE0A96D))),
    ChatItem("2", "mira", "is writing a message…", PreviewKind.Typing, "9:41", 2, true, false, Picture(fallback = Color(0xFF6C8EBF))),
    ChatItem("3", "Ops room", "Encrypted message", PreviewKind.Locked, "Mon", 0, false, false, Picture(fallback = Color(0xFF7D8FA3))),
    ChatItem("4", "priya", "In a call · tap to join", PreviewKind.InCall, "Sun", 0, true, false, Picture(fallback = Color(0xFF9BC79A))),
    ChatItem("5", "sam", "You: Thanks!", PreviewKind.Text, "Sat", 0, false, true, Picture(fallback = Color(0xFFD98CB3))),
    ChatItem("6", "Book club", "noor: See you Thursday", PreviewKind.Text, "Fri", 0, true, false, Picture(fallback = Color(0xFFB9A5D6))),
)
