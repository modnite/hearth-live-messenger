package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.*
import org.hearth.messenger.ui.hearth.home.Picture
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class ChatSheetsShotTest {
    private val mira = Picture(fallback = Color(0xFF6C8EBF))
    private val jonas = Picture(fallback = Color(0xFFD98CB3))
    private val me = Picture(fallback = Color(0xFFFFA94D))

    @Composable
    private fun Behind(lines: List<Line>, title: String) = Column(Modifier.fillMaxSize()) {
        TitleBar(title, {}) {}
        Transcript(lines, null, modifier = Modifier.weight(1f))
    }

    @Test fun attach() = shot("a4-attach", 390, 844) {
        HearthTheme {
            AttachSheet(SendPreview(true, ""), {}, {}, {}, {}) {
                Behind(listOf(Line.Msg("1", false, "mira says:", "Send me a photo?", "9:39")), "mira")
            }
        }
    }

    @Test fun actions() = shot("a5-actions", 390, 844) {
        HearthTheme {
            MessageActionsView(
                1, listOf("👍", "❤️", "😄", "😮", "😢"),
                listOf("Reply", "Forward", "Pin to chat", "Edit (your messages)", "Copy text", "Read aloud", "Info · read by mira").map { MessageAction(it) } + MessageAction("Delete for everyone", true),
                {}, {}, {}, {}, {},
            ) {
                Column(Modifier.fillMaxSize().padding(horizontal = 12.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("mira says:", style = H.tiny, modifier = Modifier.padding(start = 4.dp, top = 4.dp))
                    Bubble(Line.Msg("1", false, null, "Which trail are we doing?", "9:39"), {}, {}, {})
                    Text("You say:", style = H.tiny, modifier = Modifier.fillMaxWidth().padding(end = 4.dp, top = 4.dp), textAlign = TextAlign.End)
                    Bubble(Line.Msg("2", true, null, "Ridge loop, I think.", "9:40", selected = true), {}, {}, {})
                }
            }
        }
    }

    @Test fun group() = shot("a6-group", 390, 1240) {
        HearthTheme {
            GroupDetailsView(
                GroupInfo(
                    "Weekend plans", "Trail and food", Picture(fallback = Color(0xFFE0A96D)),
                    listOf(
                        GroupMember("1", "mira", "Available", mira, true),
                        GroupMember("2", "jonas", "Available", jonas, true, maker = true, canMakeMaker = true, canRemove = true),
                        GroupMember("3", "You", "Available", me, true),
                        GroupMember("4", "sam", "Busy", mira, true, rank = 1),
                        GroupMember("5", "ola", "Appear offline", jonas, false),
                        GroupMember("6", "bryn", "Appear offline", me, false),
                    ),
                    "24 items", "Off · 1 hour · 8 hours · a week · until I turn it off", "All · only when someone names me · nothing", true,
                ),
                {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {},
            )
        }
    }

    @Test fun newChat() = shot("a7-newchat", 390, 844) {
        HearthTheme {
            NewChatView(
                listOf(
                    PickContact("1", "mira", "Available", mira, true, true), PickContact("2", "jonas", "Available", jonas, true, true),
                    PickContact("3", "priya", "Busy", Picture(fallback = Color(0xFF9BC79A)), false, false),
                ),
                "", NewGroupDraft("", "", true), {}, {}, {}, {}, {}, {}, {},
            )
        }
    }

    @Test fun search() = shot("a8-search", 390, 844) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color.White)) {
                SearchResultsView(
                    "ridge", {}, listOf(ChatHit("1", "Weekend plans", "3 messages", Picture(fallback = Color(0xFFE0A96D)), true)),
                    listOf(MessageHit("1", "Weekend plans · jonas", "I vote the ridge loop", "Sat"), MessageHit("2", "mira", "Ridge loop, I think.", "Sat")),
                    {}, {}, {}, Modifier.weight(1f),
                )
                EmojiPanel(
                    listOf("Emoji", "Stickers", "GIFs"), 0, {}, "", {},
                    listOf("😀", "😂", "😍", "😉", "😎", "🥳", "😴", "🤔", "👍", "🙏", "🔥", "🎉", "❤️", "😢", "😮", "🙌"), {},
                    Modifier.height(270.dp),
                )
            }
        }
    }
}
