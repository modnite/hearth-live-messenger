package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.LocalSafeEdges
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.ShortChatHeader
import org.hearth.messenger.ui.hearth.ShortComposer
import org.hearth.messenger.ui.hearth.ShortHomeHeader
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.Transcript
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.ContactsList
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Galaxy S23 on its side (780 x 360 dp), camera punch-hole on the left, as the phone draws it. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w780dp-h360dp-xhdpi", application = android.app.Application::class)
class LandscapeShotTest {
    private val me = MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D)))

    /** The S23's punch-hole sits about 26 dp in from the long edge; Android reports a cutout inset of ~30 dp on that side. */
    @Composable
    private fun S23(right: Boolean = false, content: @Composable () -> Unit) {
        CompositionLocalProvider(LocalSafeEdges provides if (right) PaddingValues(end = 30.dp) else PaddingValues(start = 30.dp)) {
            HearthTheme {
                Box(Modifier.fillMaxSize()) {
                    content()
                    // The camera hole, with a red ring so it is easy to spot in the render.
                    Box(Modifier.align(if (right) androidx.compose.ui.Alignment.TopEnd else androidx.compose.ui.Alignment.TopStart)
                        .offset(x = if (right) (-5).dp else 5.dp, y = 164.dp).size(20.dp).clip(CircleShape)
                        .border(2.dp, Color(0xFFE53935), CircleShape).padding(4.dp).clip(CircleShape).background(Color.Black))
                }
            }
        }
    }

    @Test fun chatsLandscape() = shot("l1-chats", 780, 360) {
        S23 {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortHomeHeader(me, "", {}, "Search chats and messages", listOf("Chats", "Contacts", "Settings"), 0, {}, {}, {}, onNewChat = {})
                ChatsList(SampleChats, 2, {}, {}, {}, {}, Modifier.weight(1f), showNewChat = false)
            }
        }
    }

    @Test fun contactsLandscape() = shot("l3-contacts", 780, 360) {
        S23 {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortHomeHeader(me, "", {}, "Search contacts", listOf("Chats", "Contacts", "Settings"), 1, {}, {}, {}, onNewChat = {})
                val (e0, e1) = org.hearth.messenger.ui.hearth.sideEdges()
                androidx.compose.foundation.layout.Box(Modifier.weight(1f).padding(start = e0, end = e1)) {
                    ContactsList(SampleBuddies, SampleRequests, "K7Q-4MX", null, {}, {}, {}, {}, {}, {}, {})
                }
            }
        }
    }

    @Test fun settingsLandscape() = shot("l4-settings", 780, 360) {
        S23 {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortHomeHeader(me, "", {}, "", listOf("Chats", "Contacts", "Settings"), 2, {}, {}, {}, onEditProfile = {})
                val (e0, e1) = org.hearth.messenger.ui.hearth.sideEdges()
                androidx.compose.foundation.layout.Box(Modifier.weight(1f).padding(start = e0, end = e1)) {
                    org.hearth.messenger.ui.hearth.settings.SettingsHomeView(
                        org.hearth.messenger.ui.hearth.settings.SettingsProfile("b", "@b", "Available", true, Picture(fallback = Color(0xFFFFA94D))),
                        true, "1.19.1", {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, compact = true,
                    )
                }
            }
        }
    }

    @Test fun chatLandscape() = shot("l2-chat", 780, 360) {
        S23 {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortChatHeader(ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true), {}, {}, {}, {})
                Transcript(SampleLines, "mira is writing a message…", modifier = Modifier.weight(1f), attachmentFor = { m ->
                    if (m.key == "m4") ({ Box(Modifier.width(190.dp).height(90.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
                })
                ShortComposer("", {}, {}, {}, {}, {}, {})
            }
        }
    }

    @Test fun chatsLandscapeRight() = shot("l1r-chats", 780, 360) {
        S23(right = true) {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortHomeHeader(me, "", {}, "Search chats and messages", listOf("Chats", "Contacts", "Settings"), 0, {}, {}, {}, onNewChat = {})
                ChatsList(SampleChats, 2, {}, {}, {}, {}, Modifier.weight(1f), showNewChat = false)
            }
        }
    }

    @Test fun chatLandscapeRight() = shot("l2r-chat", 780, 360) {
        S23(right = true) {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                ShortChatHeader(ChatHead("mira", "Available", true, Picture(fallback = Color(0xFF6C8EBF)), true, null, true, true), {}, {}, {}, {})
                Transcript(SampleLines, "mira is writing a message…", modifier = Modifier.weight(1f), attachmentFor = { m ->
                    if (m.key == "m4") ({ Box(Modifier.width(190.dp).height(90.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
                })
                ShortComposer("", {}, {}, {}, {}, {}, {})
            }
        }
    }

    @Test fun signInLandscape() = shot("l5-signin", 780, 360) {
        S23 {
            org.hearth.messenger.ui.hearth.entry.SignInView(
                org.hearth.messenger.ui.hearth.entry.SignInState(server = "call.cdsrv.com", serverInfo = "Hearth 1.2.4 · calls, backups, two-step on"),
                {}, {}, {}, {}, {}, {}, {}, {},
            )
        }
    }

    @Test fun preCallLandscape() = shot("l6-precall", 780, 360) {
        S23 {
            org.hearth.messenger.ui.hearth.call.PreCallView(
                org.hearth.messenger.ui.hearth.call.PreCallState("mira", listOf(org.hearth.messenger.ui.hearth.call.CameraLens("front", "Front", true), org.hearth.messenger.ui.hearth.call.CameraLens("main", "Main")), "front", 0.55f),
                {}, {}, {}, {}, {}, onMic = {}, onCamera = {},
            )
        }
    }

    @Test fun menuLandscape() = shot("l7-menu", 780, 360) {
        S23 {
            org.hearth.messenger.ui.hearth.chat.MessageActionsView(
                1, listOf("👍", "❤️", "😄", "😮", "😢", "🙏"),
                listOf("Reply", "Forward", "Copy", "Edit", "Pin", "Info").map { org.hearth.messenger.ui.hearth.chat.MessageAction(it) } + org.hearth.messenger.ui.hearth.chat.MessageAction("Delete", true),
                {}, {}, {}, {}, {}, anchor = org.hearth.messenger.ui.hearth.chat.BubbleAnchor(150.dp, 196.dp, true),
            ) {
                Transcript(SampleLines, null, modifier = Modifier.fillMaxSize())
            }
        }
    }
}
