package org.hearth.ember.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.*
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import org.hearth.ember.ui.hearth.H
import org.hearth.ember.ui.hearth.HearthTheme
import org.hearth.ember.ui.hearth.chat.FormattedClipboard
import org.hearth.ember.ui.hearth.chat.ScrollingField
import org.hearth.ember.ui.hearth.chat.caretOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class)
class ScrollingFieldTest {
    private val long = (1..40).joinToString("\n") { "line $it" }

    @Test fun pastedTextScrollsToTheCaretAndBack() = runComposeUiTest {
        var tfv by mutableStateOf(TextFieldValue(""))
        var layout by mutableStateOf<androidx.compose.ui.text.TextLayoutResult?>(null)
        setContent { HearthTheme { Box(Modifier.width(200.dp)) { ScrollingField(6, { layout?.caretOf(tfv) }) { BasicTextField(tfv, { tfv = it }, Modifier.testTag("field"), textStyle = H.body, onTextLayout = { layout = it }) } } } }
        fun offset() = onNode(hasScrollAction() and !hasSetTextAction()).fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.VerticalScrollAxisRange].let { it.value() to it.maxValue() }
        onNodeWithTag("field").requestFocus()
        onNodeWithTag("field").performTextInput(long)
        waitForIdle()
        val (at, most) = offset()
        assertTrue("$at of $most", most > 300f && at > most - 30f)
        onNodeWithTag("field").performTouchInput { swipeDown(startY = top + 1f, endY = top + 90f) }
        waitForIdle()
        assertTrue("${offset()}", offset().first < at)
        onNodeWithTag("field").performTextInputSelection(TextRange(0))
        waitForIdle()
        assertTrue("${offset()}", offset().first < 30f)
    }

    @Test fun webTextKeepsItsFormatting() = runComposeUiTest {
        val system = RuntimeEnvironment.getApplication().getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        var text: () -> String? = { null }
        setContent { val c = FormattedClipboard(LocalClipboardManager.current); text = { c.getText()?.text } }
        system.setPrimaryClip(ClipData.newHtmlText("x", "a b", "<p>a</p><ul><li><b>b</b></li></ul>"))
        assertEquals("a\n\n- **b**", text())
        system.setPrimaryClip(ClipData.newPlainText("x", "just text"))
        assertEquals("just text", text())
    }
}
