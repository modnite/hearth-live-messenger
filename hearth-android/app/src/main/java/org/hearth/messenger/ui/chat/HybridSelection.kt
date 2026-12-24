package org.hearth.messenger.ui.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import org.hearth.messenger.data.Message

/** The bar while messages are picked, as drawn: a cross, how many are selected, and the main actions written out. */
@Composable
internal fun HybridSelectionBar(
    messages: List<Message>, meId: String, onClose: () -> Unit, onReply: () -> Unit, onForward: () -> Unit, onDelete: () -> Unit,
) {
    val single = messages.singleOrNull()
    val live = messages.all { it.deletedAt == null }
    val anyMine = messages.any { it.userId == meId }
    val link = Color(0xFF355A88)
    Row(
        Modifier.fillMaxWidth().background(Color(0xFFDCEDF7)).statusBarsPadding().padding(horizontal = 14.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text("✕", color = link, fontSize = 18.sp, modifier = Modifier.clickable(onClick = onClose))
        Text("${messages.size} selected", color = Color(0xFF1B3C5A), fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        if (single != null && live) Text("Reply", color = link, fontSize = 13.sp, modifier = Modifier.clickable(onClick = onReply))
        if (live) Text("Forward", color = link, fontSize = 13.sp, modifier = Modifier.clickable(onClick = onForward))
        if (live && anyMine) Text("Delete", color = Color(0xFFC0392B), fontSize = 13.sp, modifier = Modifier.clickable(onClick = onDelete))
    }
}

/** The list of everything that can be done with the one picked message, as drawn under the reaction bar. */
@Composable
internal fun HybridActionMenu(
    message: Message, mine: Boolean, readBy: String, onReply: () -> Unit, onForward: () -> Unit, onPin: () -> Unit, onEdit: () -> Unit,
    onCopy: () -> Unit, onReadAloud: () -> Unit, onInfo: () -> Unit, onDelete: () -> Unit,
) {
    Popup(alignment = Alignment.TopCenter, offset = androidx.compose.ui.unit.IntOffset(0, 300), properties = PopupProperties(focusable = false)) {
        Column(Modifier.padding(horizontal = 28.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(MaterialTheme.colorScheme.surface).border(1.dp, Color(0xFFCFE3EF), RoundedCornerShape(8.dp))) {
                val items = buildList<Triple<String, Boolean, () -> Unit>> {
                    add(Triple("Reply", false, onReply)); add(Triple("Forward", false, onForward)); add(Triple("Pin to chat", false, onPin))
                    if (mine && message.body.isNotBlank()) add(Triple("Edit (your messages)", false, onEdit))
                    if (message.body.isNotBlank()) { add(Triple("Copy text", false, onCopy)); add(Triple("Read aloud", false, onReadAloud)) }
                    add(Triple(if (readBy.isNotBlank()) "Info · read by $readBy" else "Info · not read yet", false, onInfo))
                    if (mine) add(Triple("Delete for everyone", true, onDelete))
                }
                items.forEachIndexed { i, (label, danger, action) ->
                    Text(label, fontSize = 15.sp, lineHeight = 20.sp, color = if (danger) Color(0xFFC0392B) else MaterialTheme.colorScheme.onSurface, modifier = Modifier.fillMaxWidth().clickable(onClick = action).padding(horizontal = 16.dp, vertical = 9.dp))
                    if (i < items.lastIndex) HorizontalDivider(color = Color(0xFFE3EEF4))
                }
            }
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(Color(0xFFFFFBE6)).border(1.dp, Color(0xFFE8D88A), RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 7.dp)) {
                Text("Reactions: your six most used emoji. Swipe a message right to reply. Delete is permanent.", fontSize = 12.sp, lineHeight = 16.sp, color = Color(0xFF52687A))
            }
        }
    }
}
