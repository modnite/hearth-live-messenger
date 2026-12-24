package org.hearth.messenger.ui.chat

import org.hearth.messenger.ui.back
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.data.Room
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.components.RoomAvatar
import org.hearth.messenger.ui.components.statusLabel

/**
 * The conversation header as drawn in the mockups: the sky, a large framed tile, the name with its status, one line about the chat, and the
 * actions as words. It lives in its own function because ChatScreen is already too large for the bytecode verifier to take more inline.
 */
@Composable
internal fun HybridChatHeader(
    nav: NavHostController, roomId: String, room: Room, meId: String, embedded: Boolean,
    typing: Map<String, Set<String>>, calls: Map<String, *>, sendNudge: () -> Unit,
) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    val nudgeInBar by app.prefs.nudgeButton.collectAsState()
    val other = room.other(meId)
    val typers = typing[roomId].orEmpty().filter { it != meId }
    val live = calls[roomId]
    val darkHead = MaterialTheme.colorScheme.background.luminance() < 0.3f
    val ink = if (darkHead) Color.White else Color(0xFF1B3C5A)
    val link = if (darkHead) Color.White else Color(0xFF355A88)
    var headMenu by remember { mutableStateOf(false) }
    val sky = if (darkHead) listOf(Color(0xFF1B5F80), Color(0xFF14465F)) else listOf(Color(0xFF349CCD), Color(0xFFA0D8F2))
    if (androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 500) {
        // On its side: one slim bar with the name, who is in it and the actions, as drawn for the landscape layouts.
        Box(Modifier.fillMaxWidth().background(Brush.verticalGradient(sky)).statusBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (!embedded) Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Color.White, modifier = Modifier.clickable { nav.back() }.padding(end = 10.dp))
                Row(Modifier.weight(1f).clickable { nav.navigate("room/$roomId") }, verticalAlignment = Alignment.CenterVertically) {
                    Text(room.title(meId), color = Color.White, fontSize = 16.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    Spacer(Modifier.width(10.dp))
                    val sub = when {
                        typers.isNotEmpty() -> "is writing\u2026"
                        room.isDm -> other?.let { statusLabel(it.status) }.orEmpty()
                        else -> room.members.filter { it.id != meId }.joinToString(", ") { it.displayName.ifBlank { it.username } }
                    }
                    Text(sub, color = link, fontSize = 11.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (nudgeInBar) Text("Nudge", color = link, fontSize = 12.sp, modifier = Modifier.clickable(onClick = sendNudge).padding(6.dp))
                Text(if (live != null) "Join" else "Voice", color = link, fontSize = 12.sp, modifier = Modifier.clickable { nav.navigate("call/$roomId?video=false") }.padding(6.dp))
                if (live == null) Text("Video", color = link, fontSize = 12.sp, modifier = Modifier.clickable { nav.navigate("call/$roomId?video=true") }.padding(6.dp))
            }
        }
        return
    }
    Box(Modifier.fillMaxWidth().background(Brush.verticalGradient(sky)).statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 12.dp, top = 6.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!embedded) IconButton(onClick = { nav.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back", tint = Color.White) }
            else Spacer(Modifier.width(12.dp))
            Row(Modifier.weight(1f).clickable { nav.navigate("room/$roomId") }, verticalAlignment = Alignment.CenterVertically) {
                RoomAvatar(room, meId, 76.dp, showStatus = true)
                Spacer(Modifier.width(12.dp))
                Column {
                    Row(verticalAlignment = Alignment.Bottom) {
                        Text(room.title(meId), color = ink, fontSize = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (room.isDm && other != null) {
                            Spacer(Modifier.width(6.dp))
                            Text("(" + statusLabel(other.status) + ")", color = ink, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false).padding(bottom = 1.dp))
                        }
                    }
                    val line = when {
                        typers.isNotEmpty() -> if (room.isDm) "is writing a message\u2026" else app.repo.userName(typers.first()) + " is writing\u2026"
                        room.encrypted -> "[lock] End-to-end encrypted"
                        room.isDm -> other?.statusMessage.orEmpty()
                        else -> "${room.members.size} members"
                    }
                    if (line.isNotEmpty()) Text(line, color = link, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (nudgeInBar) Text("Nudge", color = link, fontSize = 12.sp, modifier = Modifier.clickable(onClick = sendNudge).padding(6.dp))
            Text(if (live != null) "Join" else "Voice", color = link, fontSize = 12.sp, modifier = Modifier.clickable { nav.navigate("call/$roomId?video=false") }.padding(6.dp))
            if (live == null) Text("Video", color = link, fontSize = 12.sp, modifier = Modifier.clickable { nav.navigate("call/$roomId?video=true") }.padding(6.dp))
            Box {
                Icon(Icons.Filled.MoreVert, "More", tint = link, modifier = Modifier.clickable { headMenu = true }.padding(4.dp))
                DropdownMenu(expanded = headMenu, onDismissRequest = { headMenu = false }) {
                    if (!room.isDm) DropdownMenuItem(text = { Text("Leave group") }, onClick = {
                        headMenu = false
                        scope.launch { runCatching { app.api.leaveRoom(roomId) }.onSuccess { if (embedded) app.selectedRoom.value = null else nav.back() } }
                    })
                    DropdownMenuItem(text = { Text("Mark as read") }, onClick = { headMenu = false; app.repo.markReadIfViewing(roomId) })
                }
            }
        }
    }
}
