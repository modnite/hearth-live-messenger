package org.hearth.ember.ui.hearth.chat

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import org.hearth.ember.data.Formatting
import org.hearth.ember.ui.hearth.H

/**
 * A text field that grows to [lines] and then scrolls, with a slim thumb while there is more than fits. [caret] is where the
 * cursor stands in the field's text: when it moves (typing, a paste) it is scrolled into view; scrolling by hand leaves it alone.
 */
@Composable
fun ScrollingField(lines: Int, caret: () -> Rect? = { null }, field: @Composable () -> Unit) {
    val scroll = rememberScrollState()
    val at by rememberUpdatedState(caret)
    val pad = with(LocalDensity.current) { 10.dp.toPx() }
    LaunchedEffect(scroll) {
        snapshotFlow { Triple(at(), scroll.maxValue, scroll.viewportSize) }.collect { (r, most, tall) ->
            if (r == null || tall == 0 || most == Int.MAX_VALUE) return@collect
            if (r.top < scroll.value) scroll.scrollTo(r.top.toInt())
            else if (r.bottom + 2 * pad > scroll.value + tall) scroll.scrollTo((r.bottom + 2 * pad - tall).toInt())
        }
    }
    val most = with(LocalDensity.current) { H.body.lineHeight.toDp() } * lines + 20.dp
    val thumb = H.Hint.copy(alpha = 0.6f)
    Box(
        Modifier.heightIn(max = most).drawWithContent {
            drawContent()
            if (scroll.maxValue > 0 && scroll.maxValue != Int.MAX_VALUE) {
                val room = size.height - 12.dp.toPx()
                val tall = (room * size.height / (size.height + scroll.maxValue)).coerceAtLeast(16.dp.toPx())
                val y = 6.dp.toPx() + (room - tall) * scroll.value / scroll.maxValue
                drawRoundRect(thumb, Offset(size.width - 3.dp.toPx(), y), Size(3.dp.toPx(), tall), CornerRadius(2.dp.toPx()))
            }
        }.verticalScroll(scroll),
    ) { field() }
}

/** Where the cursor of [value] stands, once its text has been laid out. */
fun TextLayoutResult.caretOf(value: TextFieldValue): Rect? = if (layoutInput.text.text == value.text) getCursorRect(value.selection.end) else null

/** The clipboard for the message box: text copied from a page or a document keeps its bullets, bold and links when pasted. */
class FormattedClipboard(private val real: ClipboardManager) : ClipboardManager by real {
    override fun getText(): AnnotatedString? {
        val html = runCatching { real.getClip()?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.htmlText }.getOrNull()
        return html?.let { runCatching { Formatting.fromHtml(it) }.getOrNull() }?.let(::AnnotatedString) ?: real.getText()
    }
}
