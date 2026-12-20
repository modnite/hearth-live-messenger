package org.hearth.ember.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.ember.ui.hearth.H
import org.hearth.ember.ui.hearth.HeaderTabs
import org.hearth.ember.ui.hearth.HearthLook
import org.hearth.ember.ui.hearth.HearthTheme
import org.hearth.ember.ui.hearth.Presence
import org.hearth.ember.ui.hearth.chat.ChatHead
import org.hearth.ember.ui.hearth.chat.Composer
import org.hearth.ember.ui.hearth.chat.ConversationHeader
import org.hearth.ember.ui.hearth.chat.GroupDetailsView
import org.hearth.ember.ui.hearth.chat.GroupInfo
import org.hearth.ember.ui.hearth.chat.Transcript
import org.hearth.ember.ui.hearth.home.ChatsList
import org.hearth.ember.ui.hearth.home.MeHeader
import org.hearth.ember.ui.hearth.home.Picture
import org.hearth.ember.ui.hearth.home.SkyHeader
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Mockup for che: Android in Samsung DeX / desktop windows (header tabs, hover, right-click menus, desktop density). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1440dp-h900dp-mdpi", application = android.app.Application::class)
class DexMockShotTest {
    private val me = MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D)))
    private val mira = Picture(fallback = Color(0xFF6C8EBF))

    @After fun reset() = Snapshot.withMutableSnapshot { HearthLook.compact = false }

    @Composable
    private fun Menu(items: List<String>, hover: Int, modifier: Modifier) {
        val shape = RoundedCornerShape(12.dp)
        Column(modifier.width(196.dp).shadow(10.dp, shape).clip(shape).background(H.Surface).border(1.dp, H.InputLine, shape).padding(vertical = 5.dp)) {
            items.forEachIndexed { i, t ->
                Text(t, style = H.body.copy(fontSize = 13.5.sp, color = if (t.startsWith("Delete")) H.Danger else H.Text),
                    modifier = Modifier.fillMaxWidth().background(if (i == hover) H.Accent.copy(alpha = 0.10f) else Color.Transparent).padding(horizontal = 14.dp, vertical = 7.dp))
            }
        }
    }

    @Composable
    private fun Wash(x: Int, y: Int, w: Int, h: Int) =
        Box(Modifier.offset(x.dp, y.dp).size(w.dp, h.dp).background(H.Accent.copy(alpha = 0.07f)))

    @Composable
    private fun Cursor(x: Int, y: Int) = androidx.compose.foundation.Canvas(Modifier.offset(x.dp, y.dp).size(14.dp, 20.dp)) {
        val u = size.width / 14f
        val p = androidx.compose.ui.graphics.Path().apply { moveTo(0f, 0f); lineTo(0f, 16 * u); lineTo(4 * u, 12.5f * u); lineTo(7 * u, 19 * u); lineTo(9.5f * u, 18 * u); lineTo(6.5f * u, 11.5f * u); lineTo(12 * u, 11.5f * u); close() }
        drawPath(p, Color.Black); drawPath(p, Color.White, style = androidx.compose.ui.graphics.drawscope.Stroke(1.2f * u))
    }

    @Composable
    private fun App(listWidth: Int, details: Boolean) {
        Row(Modifier.fillMaxSize().background(H.Surface)) {
            Column(Modifier.width(listWidth.dp).fillMaxHeight()) {
                SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {}, tabs = { HeaderTabs(listOf("Chats", "Contacts", "Settings"), 0, {}) })
                ChatsList(SampleChats, 2, {}, {}, {}, {}, Modifier.weight(1f), selected = "2")
            }
            Box(Modifier.width(1.dp).fillMaxHeight().background(H.Line))
            Column(Modifier.weight(1f).fillMaxHeight()) {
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
                    null, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, Modifier.width(320.dp), onBlock = {}, showInvite = false,
                )
            }
        }
    }

    @Test fun dexFull() {
        Snapshot.withMutableSnapshot { HearthLook.compact = true }
        shot("x1-dex-three-pane", 1440, 900) {
            HearthTheme {
                Box(Modifier.fillMaxSize()) {
                    App(340, true)
                    Wash(0, ROW0 + ROWH * 5, 340, ROWH)
                    Menu(listOf("Open in new window", "Pin to top", "Mute", "Mark as unread", "Archive", "Delete chat"), 2, Modifier.offset(196.dp, (ROW0 + ROWH * 5 + 30).dp))
                    Cursor(190, ROW0 + ROWH * 5 + 24)
                }
            }
        }
    }

    @Test fun dexWindow() {
        Snapshot.withMutableSnapshot { HearthLook.compact = true }
        shot("x2-dex-window", 1440, 900) {
            HearthTheme {
                Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(Color(0xFF3B5568), Color(0xFF7A97AB))))) {
                    Column(Modifier.offset(150.dp, 70.dp).size(1000.dp, 680.dp).shadow(18.dp, RoundedCornerShape(10.dp)).clip(RoundedCornerShape(10.dp))) {
                        Row(Modifier.fillMaxWidth().height(30.dp).background(Color(0xFF2B2F33)).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text("Hearth Live Messenger", style = H.body.copy(fontSize = 12.sp, color = Color(0xFFDDE3E8)), modifier = Modifier.weight(1f))
                            Text("—    ▢    ✕", style = H.body.copy(fontSize = 13.sp, color = Color(0xFFDDE3E8)))
                        }
                        Box(Modifier.weight(1f)) {
                            App(320, false)
                            Menu(listOf("Reply", "React", "Copy text", "Forward", "Pin", "Message info", "Delete"), 0, Modifier.offset(MSGX.dp, MSGY.dp))
                            Cursor(MSGX - 4, MSGY - 6)
                        }
                    }
                }
            }
        }
    }


    @Composable
    private fun Win(title: String, x: Int, y: Int, w: Int, h: Int, content: @Composable () -> Unit) {
        Column(Modifier.offset(x.dp, y.dp).size(w.dp, h.dp).shadow(18.dp, RoundedCornerShape(10.dp)).clip(RoundedCornerShape(10.dp)).background(H.Surface)) {
            Row(Modifier.fillMaxWidth().height(30.dp).background(Color(0xFF2B2F33)).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(title, style = H.body.copy(fontSize = 12.sp, color = Color(0xFFDDE3E8)), modifier = Modifier.weight(1f))
                Text("—    ▢    ✕", style = H.body.copy(fontSize = 13.sp, color = Color(0xFFDDE3E8)))
            }
            Box(Modifier.weight(1f)) { content() }
        }
    }

    @Composable
    private fun ChatWin(name: String, pic: Picture, lines: Boolean) = Column(Modifier.fillMaxSize()) {
        ConversationHeader(ChatHead(name, "Available", true, pic, true, null, true, true), null, {}, {}, {}, {})
        Transcript(if (lines) SampleLines else SampleLines.take(2), if (lines) "$name is writing a message…" else null, modifier = Modifier.weight(1f), attachmentFor = { m ->
            if (m.key == "m4") ({ Box(Modifier.width(240.dp).height(120.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(Color(0xFFBFE0C8), Color(0xFF8FB89E))))) }) else null
        })
        Composer("", {}, {}, {}, {}, {}, {}, bottomInset = false)
    }

    @Test fun dexWindows() {
        Snapshot.withMutableSnapshot { HearthLook.compact = true }
        shot("x3-dex-windows", 1440, 900) {
            HearthTheme {
                Box(Modifier.fillMaxSize().background(Brush.linearGradient(listOf(Color(0xFF3B5568), Color(0xFF7A97AB))))) {
                    Win("Hearth Live Messenger", 40, 40, 340, 780) {
                        Column(Modifier.fillMaxSize()) {
                            SkyHeader(me, "", {}, "Search chats and messages", {}, {}, {}, tabs = { HeaderTabs(listOf("Chats", "Contacts", "Settings"), 0, {}) })
                            ChatsList(SampleChats, 2, {}, {}, {}, {}, Modifier.weight(1f))
                        }
                        Wash(0, ROW0 + ROWH * 3, 340, ROWH)
                        Menu(listOf("Pin to top", "Mute", "Mark as unread", "Archive", "Delete chat"), 1, Modifier.offset(128.dp, (ROW0 + ROWH * 3 + 30).dp))
                        Cursor(122, ROW0 + ROWH * 3 + 24)
                    }
                    Win("mira", 430, 60, 640, 560) { ChatWin("mira", mira, true) }
                    Win("Weekend plans", 760, 300, 600, 520) { ChatWin("Weekend plans", Picture(fallback = Color(0xFFE0A86E)), false) }
                }
            }
        }
    }

    companion object { const val ROW0 = 131; const val ROWH = 50; const val MSGX = 600; const val MSGY = 282 }
}
