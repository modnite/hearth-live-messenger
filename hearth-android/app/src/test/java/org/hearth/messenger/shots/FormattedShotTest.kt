package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.chat.Bubble
import org.hearth.messenger.ui.hearth.chat.Line
import org.hearth.messenger.ui.hearth.chat.MessageBar
import org.hearth.messenger.ui.hearth.chat.ScrollingField
import org.hearth.messenger.ui.hearth.chat.richBody
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Formatted messages and a long text in the message box. Run: --tests '*FormattedShotTest*' → app/build/shots/formatted-chat.png */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h980dp-xhdpi", application = android.app.Application::class)
class FormattedShotTest {
    private val pasted = "Here's the refreshed list.\n\n**Merged**\n- Android and DeX: custom accent colour picker ([PR 54](https://github.com/modnite/hearth-live-messenger/pull/54)).\n- Windows and Linux: Show friend code displays just the code.\n\n**Just started**\n- Windows and Linux: \"Set up\" starts a **real** setup."
    private val mixed = "~friday~ *saturday* then? run `hearth --version` after, half**word**bold *(ok)* 😀 *😀* _sure_\n1. one\n2. two\n  - deep https://hearth.example/a_b\n> a quote\n```\nlet a = 1;\n  indented 😀\n```\n---\n# Big\n## Middle"

    @Test fun chat() = shot("formatted-chat", 390, 980) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(Color(0xFFF4FAFD)).padding(10.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                fun line(t: String, mine: Boolean) = Line.Msg(key = t, mine = mine, who = null, text = t, time = "21:41", ticks = if (mine) "✓✓" else "", rich = richBody(t, emptyList(), "me", mine))
                for ((t, mine) in listOf("what's in the next one?" to false, pasted to true, mixed to false, "yes, _finally_" to true)) Bubble(line(t, mine), {}, {}, {})
                Spacer(Modifier.weight(1f))
                val long = (1..20).joinToString("\n") { "Pasted line $it" }
                MessageBar(long, {}, {}, {}, {}, {}, field = { m -> ScrollingField(6) { BasicTextField(long, {}, textStyle = H.body, modifier = m.padding(horizontal = 4.dp, vertical = 10.dp)) } })
            }
        }
    }
}
