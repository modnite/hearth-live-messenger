package org.hearth.messenger.ui.hearth.chat

import android.content.Context
import android.net.Uri
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.webkit.MimeTypeMap
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.ClipboardManager
import androidx.compose.ui.platform.InterceptPlatformTextInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.PlatformTextInputInterceptor
import androidx.compose.ui.platform.PlatformTextInputMethodRequest
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.core.view.inputmethod.EditorInfoCompat
import androidx.core.view.inputmethod.InputConnectionCompat
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.Formatting
import org.hearth.messenger.ui.hearth.H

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

/**
 * The clipboard for the message box: text copied from a page or a document keeps its bullets, bold and links when pasted, and a copied
 * picture goes to [onPicture]. Pages often put both there; then it is the text that is meant.
 */
class FormattedClipboard(private val real: ClipboardManager, private val onPicture: (Uri) -> Unit) : ClipboardManager by real {
    private fun first() = runCatching { real.getClip()?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0) }.getOrNull()
    private fun words(): AnnotatedString? = first()?.htmlText?.let { runCatching { Formatting.fromHtml(it) }.getOrNull() }?.let(::AnnotatedString) ?: real.getText()
    private fun picture(): Uri? = first()?.uri?.takeIf { runCatching { real.getClip()?.clipData?.description?.hasMimeType("image/*") }.getOrNull() == true }

    // An item that is only a picture still reads as text to Android (its address), so the picture is asked about first.
    private fun onlyPicture() = picture()?.takeIf { first()?.let { it.text.isNullOrBlank() && it.htmlText.isNullOrBlank() } == true }

    override fun hasText(): Boolean = onlyPicture() != null || real.hasText()
    override fun getText(): AnnotatedString? {
        onlyPicture()?.let { onPicture(it); return null }
        return words()
    }
}

/** Lets the keyboard put pictures in (a screenshot or a copied photo from its clipboard, a GIF): they go to [onPicture] instead of the text. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TakesPictures(onPicture: (Uri) -> Unit, field: @Composable () -> Unit) {
    val latest by rememberUpdatedState(onPicture)
    val view = LocalView.current
    val interceptor = remember(view) {
        PlatformTextInputInterceptor { request, next ->
            next.startInputMethod(object : PlatformTextInputMethodRequest {
                override fun createInputConnection(outAttributes: EditorInfo): InputConnection {
                    val connection = request.createInputConnection(outAttributes)
                    EditorInfoCompat.setContentMimeTypes(outAttributes, arrayOf("image/*"))
                    return InputConnectionCompat.createWrapper(connection, outAttributes) { content, flags, _ ->
                        val asked = flags and InputConnectionCompat.INPUT_CONTENT_GRANT_READ_URI_PERMISSION != 0
                        if (asked && runCatching { content.requestPermission() }.isFailure) return@createWrapper false
                        latest(content.contentUri)
                        true
                    }
                }
            })
        }
    }
    InterceptPlatformTextInput(interceptor, field)
}

/** A pasted picture as a file of our own: the clipboard's or the keyboard's may be gone by the time it is sent. Null when it is no picture. */
suspend fun keepPasted(context: Context, uri: Uri): Uri? = withContext(Dispatchers.IO) {
    runCatching {
        val mime = context.contentResolver.getType(uri)?.takeIf { it.startsWith("image/") } ?: return@runCatching null
        val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime) ?: "png"
        val dir = File(context.cacheDir, "shared").also { it.mkdirs() }
        val file = File(dir, "pasted-${System.currentTimeMillis()}.$ext")
        context.contentResolver.openInputStream(uri)!!.use { from -> file.outputStream().use { from.copyTo(it) } }
        FileProvider.getUriForFile(context, context.packageName + ".files", file)
    }.getOrNull()
}
