package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.Composer
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.chat.GroupDetailsView
import org.hearth.messenger.ui.hearth.chat.GroupInfo
import org.hearth.messenger.ui.hearth.chat.Transcript
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.SkyHeader
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Samsung DeX / desktop windows: the same layouts HearthHome picks at 840 dp (two panes) and 1200 dp (three panes). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1440dp-h900dp-mdpi", application = android.app.Application::class)
class DeskShotTest {
    private val me = MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D)))
    private val mira = Picture(fallback = Color(0xFF6C8EBF))

    @Composable
    private fun Desk(listWidth: Int, details: Boolean) {
        HearthTheme {
            Row(Modifier.fillMaxSize()) {
                Column(Modifier.width(listWidth.dp).fillMaxHeight().background(Color.White)) {
                    SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {})
                    ChatsList(SampleChats, 2, {}, {}, {}, {}, Modifier.weight(1f), selected = "2")
                    PillTabs(listOf("Chats", "Contacts", "Settings"), 0, {})
                }
                Box(Modifier.width(1.dp).fillMaxHeight().background(H.Line))
                Column(Modifier.weight(1f).fillMaxHeight().background(Color.White)) {
                    ConversationHeader(ChatHead("mira", "Available", true, mira, true, null, true, true), null, {}, {}, {}, {})
                    Transcript(SampleLines, "mira is writing a message…", modifier = Modifier.weight(1f), attachmentFor = { m ->
                        if (m.key == "m4") ({ Box(Modifier.width(240.dp).height(120.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
                    })
                    Composer("", {}, {}, {}, {}, {}, {}, bottomInset = false)
                }
                if (details) {
                    Box(Modifier.width(1.dp).fillMaxHeight().background(H.Line))
                    GroupDetailsView(
                        GroupInfo("mira", "Writing the new skin spec", mira, emptyList(), "24 items", "Off", "All", true, dm = true),
                        null, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, Modifier.width(340.dp), onBlock = {}, showInvite = false,
                    )
                }
            }
        }
    }

    @Test fun twoPane() = shot("d1-two-pane", 1024, 720) { Desk(330, false) }
    @Test fun threePane() = shot("d2-three-pane", 1440, 900) { Desk(360, true) }
}
