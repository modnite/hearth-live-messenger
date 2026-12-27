package org.hearth.messenger.shots

import android.content.Context
import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.GroupAdd
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import coil.Coil
import coil.ImageLoader
import kotlinx.coroutines.Dispatchers
import org.hearth.messenger.ui.chat.Wallpapers
import org.hearth.messenger.ui.chat.paintWallpaper
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HeaderTabs
import org.hearth.messenger.ui.hearth.HearthIconButton
import org.hearth.messenger.ui.hearth.HearthLook
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.Palette
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.call.CallParticipant
import org.hearth.messenger.ui.hearth.call.InCallState
import org.hearth.messenger.ui.hearth.call.IncomingCallState
import org.hearth.messenger.ui.hearth.call.IncomingCallView
import org.hearth.messenger.ui.hearth.call.InCallView
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.chat.Chip
import org.hearth.messenger.ui.hearth.chat.Composer
import org.hearth.messenger.ui.hearth.chat.ConversationHeader
import org.hearth.messenger.ui.hearth.chat.Line
import org.hearth.messenger.ui.hearth.chat.Transcript
import org.hearth.messenger.ui.hearth.home.Buddy
import org.hearth.messenger.ui.hearth.home.ChatItem
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.ContactsList
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PreviewKind
import org.hearth.messenger.ui.hearth.home.Request
import org.hearth.messenger.ui.hearth.home.SkyHeader
import androidx.compose.runtime.CompositionLocalProvider
import org.hearth.messenger.ui.chat.LocalStickerPicture
import org.hearth.messenger.ui.chat.Shelf
import org.hearth.messenger.ui.hearth.chat.DrawerPlace
import org.hearth.messenger.ui.hearth.chat.EmojiPanel
import org.junit.After
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/**
 * The phone screenshots on the website, with made-up people. Needs the pictures from tools/site-shots:
 * SITE_PICS=<folder> ./gradlew :app:testDebugUnitTest --tests '*SiteShotTest*'  →  app/build/shots/site-*.png
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi", application = android.app.Application::class)
class SiteShotTest {
    private val pics = System.getenv("SITE_PICS").orEmpty()
    private val accents = linkedMapOf(
        "blue" to null, "royal" to 0x2F66E8, "teal" to 0x0FA08F, "green" to 0x22B03C, "amber" to 0xFFBE00,
        "orange" to 0xF4600C, "red" to 0xE0352F, "pink" to 0xE0407F, "violet" to 0x7A35E8, "graphite" to 0x566B7E,
    )

    @Before fun pictures() {
        assumeTrue(pics.isNotEmpty())
        val app = ApplicationProvider.getApplicationContext<Context>()
        Coil.setImageLoader(ImageLoader.Builder(app).dispatcher(Dispatchers.Unconfined).allowHardware(false).crossfade(false).build())
    }

    @After fun reset() = Snapshot.withMutableSnapshot { HearthLook.palette = Palette.Light; HearthLook.dark = false }

    private fun pic(name: String) = Picture(url = "file://$pics/$name.png")
    private fun bitmap(name: String) = BitmapFactory.decodeFile(File(pics, "$name.png").path).asImageBitmap()

    private val me get() = MeHeader("robin", Presence.Online, "Available", "Kettle's on", pic("me"))

    private val chats get() = listOf(
        ChatItem("1", "Weekend plans", "Priya: I'll bring the stove", PreviewKind.Text, "14:02", 3, true, false, pic("weekend")),
        ChatItem("2", "Mira", "is writing a message…", PreviewKind.Typing, "13:58", 0, true, false, pic("mira")),
        ChatItem("3", "Priya", "In a call · tap to join", PreviewKind.InCall, "13:40", 0, true, false, pic("priya")),
        ChatItem("4", "Jonas", "You: See you at the station", PreviewKind.Text, "Sun", 0, true, false, pic("jonas")),
        ChatItem("5", "Sam", "Photo", PreviewKind.Text, "Sat", 1, false, false, pic("sam")),
        ChatItem("6", "Book club", "Noor: Chapter nine by Thursday", PreviewKind.Text, "Fri", 0, true, false, pic("bookclub")),
        ChatItem("7", "Lee", "Voice message", PreviewKind.Text, "12 Dec", 0, false, true, pic("lee")),
    )

    private val direct = listOf(
        Line.Msg("p", false, "Mira says:", "", "13:50"),
        Line.Msg("a", true, "You say:", "Same spot on Friday?", "13:51", ticks = "✓✓"),
        Line.Msg("b", false, "Mira says:", "Yes! Bring the red canoe 🙂", "13:55", quote = "You: Same spot on Friday?"),
        Line.Msg("c", true, "You say:", "Booked it for two days", "13:57", ticks = "✓✓", chips = listOf(Chip("❤️", 1, false))),
    )

    private val group = listOf(
        Line.Msg("a", false, "Mira says:", "Forecast says dry until Sunday night", "13:49"),
        Line.Msg("b", false, "Jonas says:", "I've got the big tent, fits four", "13:52", chips = listOf(Chip("🏕️", 3, false))),
        Line.Msg("c", true, "You say:", "Who has cooking stuff?", "13:55", ticks = "✓✓"),
        Line.Msg("d", false, "Priya says:", "I'll bring the stove", "13:58", quote = "You: Who has cooking stuff?"),
        Line.System("e", "Mira sent a nudge."),
        Line.Msg("f", false, "Sam says:", "Train at 8:10, platform 4", "14:02"),
    )

    private fun phone(name: String, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) = shot("site-$name", 360, 780) {
        HearthTheme { Column(Modifier.fillMaxSize().background(H.Surface)) { content() } }
    }

    private fun chat(name: String) = phone(name) {
        ConversationHeader(ChatHead("Mira", "Available", true, pic("mira"), true, null, true, true), {}, {}, {}, {})
        Lines(direct, "Mira is writing a message…", Modifier.weight(1f))
        Composer("", {}, {}, {}, {}, {}, {}, onNudge = {})
    }

    private fun list(name: String) = phone(name) {
        Head("Search chats and messages", 0)
        ChatsList(chats, archived = 2, onOpen = {}, onMenu = {}, onArchived = {}, onNewChat = {}, modifier = Modifier.weight(1f))
    }

    @Composable private fun Head(hint: String, tab: Int) = SkyHeader(
        me, "", {}, hint, {}, {}, {}, tabs = { HeaderTabs(listOf("Chats", "Contacts", "Settings"), tab, {}) },
        actions = {
            HearthIconButton({}) { Icon(Icons.Filled.PersonAdd, null, tint = H.Section, modifier = Modifier.size(22.dp)) }
            HearthIconButton({}) { Icon(Icons.Filled.GroupAdd, null, tint = H.Section, modifier = Modifier.size(22.dp)) }
            HearthIconButton({}) { Icon(Icons.Filled.Menu, null, tint = H.Section, modifier = Modifier.size(20.dp)) }
        },
    )

    /** The transcript over the wallpaper a fresh install has: the sky wash with doodles. */
    @Composable private fun Lines(lines: List<Line>, typing: String?, modifier: Modifier) {
        val (top, bottom, ink) = Triple(H.Wall, H.Surface, H.Accent)
        Transcript(lines, typing, modifier = modifier, attachmentFor = { m ->
            if (m.key == "p") ({ Image(bitmap("lake"), null, Modifier.width(250.dp).height(166.dp).clip(RoundedCornerShape(10.dp)), contentScale = ContentScale.Crop) }) else null
        }, wall = Modifier.drawBehind {
            drawRect(Brush.verticalGradient(0f to top, 0.4f to bottom))
            paintWallpaper(Wallpapers.DEFAULT, true, null, 0, ink, Color.White.copy(alpha = 0f))
        })
    }

    @Test fun looks() {
        for (mode in listOf("light", "dark", "black")) for ((accent, rgb) in accents) {
            Snapshot.withMutableSnapshot {
                HearthLook.dark = mode != "light"
                HearthLook.palette = HearthLook.paletteFor(mode != "light", mode == "black", rgb?.let { it or (0xFF shl 24) })
            }
            chat("chat-$mode-$accent")
        }
    }

    @Test fun chats() = list("list")

    @Test fun group() = phone("group") {
        ConversationHeader(ChatHead("Weekend plans", "5 members", true, pic("weekend"), true, null, true, true), {}, {}, {}, {})
        Lines(group, "Jonas is writing a message…", Modifier.weight(1f))
        Composer("", {}, {}, {}, {}, {}, {}, onNudge = {})
    }

    @Test fun stickers() = StickerPickerShotTest().let { s ->
        phone("stickers") {
            CompositionLocalProvider(LocalStickerPicture provides s.picture) {
                ConversationHeader(ChatHead("Mira", "Available", true, pic("mira"), true, null, true, true), {}, {}, {}, {})
                Box(Modifier.weight(1f)) {
                    Lines(direct.drop(1), null, Modifier.fillMaxSize())
                    DrawerPlace(1, {}) { _, _ ->
                        EmojiPanel(listOf("Emoji", "GIFs", "Stickers"), 2, {}, "", {}, emptyList(), {}, Modifier.height(390.dp), body = s.shelves(Shelf.Pack("noto-faces")))
                    }
                }
                Composer("", {}, {}, {}, {}, {}, {}, onNudge = {})
            }
        }
    }

    @Test fun contacts() = phone("contacts") {
        Head("Search contacts", 1)
        ContactsList(
            listOf(
                Buddy("mira", "Mira", Presence.Online), Buddy("jonas", "Jonas", Presence.Online, typing = true),
                Buddy("priya", "Priya", Presence.Busy, "in a call"), Buddy("sam", "Sam", Presence.Away),
                Buddy("lee", "Lee", Presence.Offline), Buddy("noor", "Noor", Presence.Offline),
            ),
            listOf(Request("kai", "Kai", true)), "K7Q-4MX", "robin", {}, {}, {}, {}, {}, {}, {}, Modifier.weight(1f),
        )
    }

    @Test fun ring() = shot("site-ring", 360, 780) {
        HearthTheme { IncomingCallView(IncomingCallState("Mira", "Mira", emptyList(), picture = pic("mira")), {}, {}) }
    }

    @Test fun call() = shot("site-call", 360, 780) {
        HearthTheme {
            InCallView(
                InCallState(
                    "Weekend plans",
                    listOf(
                        CallParticipant("mira", "Mira", speaking = true), CallParticipant("jonas", "Jonas"),
                        CallParticipant("priya", "Priya", muted = true), CallParticipant("me", "You", isLocal = true),
                    ),
                    elapsedSeconds = 760, securityTag = "Encrypted", cameraOn = true,
                ),
                {}, {}, {}, {}, {}, {}, {}, {},
                video = { p -> Box(Modifier.matchParentSize()) { Image(bitmap("cam-${p.id}"), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } },
            )
        }
    }
}
