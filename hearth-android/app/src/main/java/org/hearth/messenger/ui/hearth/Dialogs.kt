package org.hearth.messenger.ui.hearth

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog

/*
 * Hearth's dialogs and menus. Every one closes on a tap outside or Back, as che asked of every popup.
 * Menus are small cards of plain rows, the same on a phone and in DeX, where they also open from a right-click.
 */

@Immutable
data class MenuItem(val label: String, val danger: Boolean = false, val checked: Boolean = false, val onClick: () -> Unit)

private val CardShape = RoundedCornerShape(14.dp)

@Composable
private fun DialogCard(content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    Column(
        Modifier.widthIn(min = 260.dp, max = 400.dp).shadow(12.dp, CardShape).clip(CardShape)
            .background(H.Surface).border(1.dp, H.CardLine, CardShape),
    ) { content() }
}

/** A list of choices, such as a chat's long-press menu or the status menu. */
@Composable
fun HearthMenu(title: String?, items: List<MenuItem>, onDismiss: () -> Unit) {
    // Opened by a right-click: a small menu at the pointer, as on the desktop app.
    val at = androidx.compose.runtime.remember { MenuAnchor.take() }
    if (at != null) { PointerMenu(at, items, onDismiss); return }
    Dialog(onDismissRequest = onDismiss) {
        DialogCard {
            if (title != null) Text(title, style = H.bold.copy(color = H.Section), modifier = Modifier.padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 6.dp))
            Column(Modifier.weight(1f, fill = false).verticalScroll(androidx.compose.foundation.rememberScrollState())) { items.forEach { item ->
                Row(
                    Modifier.fillMaxWidth().clickable { onDismiss(); item.onClick() }.padding(horizontal = 18.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(item.label, style = H.body.copy(color = if (item.danger) H.Danger else H.Text), modifier = Modifier.weight(1f))
                    if (item.checked) Text("✓", style = H.bold.copy(color = H.Accent))
                }
            } }
            Spacer(Modifier.height(6.dp))
        }
    }
}

/** A question with a confirm button; [body] can hold a text field. */
@Composable
fun HearthDialog(
    title: String,
    /** Null for a dialog whose body holds the choices; then only Cancel shows. */
    confirm: String?,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    text: String? = null,
    danger: Boolean = false,
    confirmEnabled: Boolean = true,
    showCancel: Boolean = true,
    /** False only where closing by accident loses something for good, such as freshly made recovery codes. */
    dismissOutside: Boolean = true,
    cancel: String = "Cancel",
    /** While true, nothing closes the dialog and both buttons rest (a download in progress). */
    busy: Boolean = false,
    /** False when the confirm starts work that closes the dialog itself once done. */
    closeOnConfirm: Boolean = true,
    body: (@Composable () -> Unit)? = null,
) {
    Dialog(onDismissRequest = { if (!busy) onDismiss() }, properties = androidx.compose.ui.window.DialogProperties(dismissOnBackPress = dismissOutside, dismissOnClickOutside = dismissOutside)) {
        HearthDialogCard(title, confirm, onConfirm, onDismiss, text, danger, confirmEnabled, showCancel, cancel, busy, closeOnConfirm, body)
    }
}

/** The card of a [HearthDialog] without its window, so renders and tests can draw it in place. */
@Composable
internal fun HearthDialogCard(
    title: String, confirm: String?, onConfirm: () -> Unit, onDismiss: () -> Unit, text: String? = null, danger: Boolean = false,
    confirmEnabled: Boolean = true, showCancel: Boolean = true, cancel: String = "Cancel", busy: Boolean = false, closeOnConfirm: Boolean = true,
    body: (@Composable () -> Unit)? = null,
) {
        DialogCard {
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(title, style = H.section)
                if (text != null) Text(text, style = H.body)
                body?.invoke()
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End)) {
                    if (showCancel) PillButton(cancel, ButtonKind.Plain, enabled = !busy, onClick = onDismiss)
                    if (confirm != null) PillButton(confirm, if (danger) ButtonKind.Danger else ButtonKind.Primary, enabled = confirmEnabled && !busy, onClick = { onConfirm(); if (closeOnConfirm) onDismiss() })
                }
            }
        }
}

@Composable
private fun PointerMenu(at: androidx.compose.ui.geometry.Offset, items: List<MenuItem>, onDismiss: () -> Unit) {
    val place = androidx.compose.runtime.remember(at) {
        object : androidx.compose.ui.window.PopupPositionProvider {
            override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
                layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
                // Below and right of the pointer; flipped to stay inside the window.
                var x = at.x.toInt() + 4
                var y = at.y.toInt() + 4
                if (x + popupContentSize.width > windowSize.width) x = (at.x.toInt() - popupContentSize.width).coerceAtLeast(0)
                if (y + popupContentSize.height > windowSize.height) y = (at.y.toInt() - popupContentSize.height).coerceAtLeast(0)
                return androidx.compose.ui.unit.IntOffset(x, y)
            }
        }
    }
    androidx.compose.ui.window.Popup(popupPositionProvider = place, onDismissRequest = onDismiss, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
        val shape = RoundedCornerShape(12.dp)
        Column(Modifier.widthIn(min = 180.dp, max = 260.dp).shadow(10.dp, shape).clip(shape).background(H.Surface).border(1.dp, H.InputLine, shape).padding(vertical = 5.dp)) {
            items.forEach { item ->
                Row(Modifier.fillMaxWidth().clickable { onDismiss(); item.onClick() }.padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(item.label, style = H.body.copy(fontSize = 13.5.sp, color = if (item.danger) H.Danger else H.Text), modifier = Modifier.weight(1f, fill = false))
                    if (item.checked) Text("  ✓", style = H.bold.copy(fontSize = 13.5.sp, color = H.Accent))
                }
            }
        }
    }
}
