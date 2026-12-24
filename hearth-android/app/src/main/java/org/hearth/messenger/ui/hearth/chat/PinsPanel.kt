package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch
import org.hearth.messenger.data.Message
import org.hearth.messenger.data.PinHistoryItem
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.components.Avatar
import org.hearth.messenger.ui.components.parseColor
import org.hearth.messenger.ui.hearth.*
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

private val shortDay = DateTimeFormatter.ofPattern("MMM d")
private fun day(ms: Long) = shortDay.format(Instant.ofEpochMilli(ms).atZone(ZoneId.systemDefault()))

/**
 * A chat's pins (che, Dec 21): "Pinned now" (the chat's pins, shared with everyone) and "History" (the pins whose banner I closed,
 * kept by the server for my account). Tap a line to show that message; ✕ empties one history entry, Clear all the chat's history.
 * Emptying never brings a closed banner back.
 */
@Composable
fun PinsPanel(roomId: String, onShow: (String) -> Unit, onDismiss: () -> Unit) {
    val app = LocalContext.current.hearth
    val rooms by app.repo.rooms.collectAsState()
    val users by app.repo.users.collectAsState()
    val me by app.repo.me.collectAsState()
    val room = rooms.firstOrNull { it.id == roomId }
    val scope = rememberCoroutineScope()
    var history by remember { mutableStateOf<List<PinHistoryItem>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var clearing by remember { mutableStateOf(false) }

    suspend fun reload() {
        runCatching { app.repo.pinHistory(roomId) }.onSuccess { history = it; error = null }.onFailure { error = it.message ?: "Could not load pinned history." }
    }
    // Closing a banner here or on another device changes the closed set: fetch the list again.
    LaunchedEffect(roomId, room?.pinsClosed) { reload() }

    @Composable
    fun line(m: Message, meta: String, pinned: Boolean, onForget: (() -> Unit)?) {
        val u = users[m.userId]
        val who = if (m.userId == me?.id) "You" else u?.displayName?.ifBlank { u.username } ?: "Someone"
        val text = if (m.body.isBlank()) "Attachment" else app.repo.textOf(roomId, m.body)?.let(org.hearth.messenger.data.Formatting::oneLine) ?: "Encrypted message"
        Row(
            Modifier.fillMaxWidth().clickable { onShow(m.id) }
                .drawBehind { drawLine(H.LineSoft, Offset(0f, size.height - 0.5f), Offset(size.width, size.height - 0.5f), 1.dp.toPx()) }
                .padding(horizontal = 16.dp, vertical = 9.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Avatar(who, u?.avatar, parseColor(u?.avatarColor ?: "#7D8FA3"), 34.dp)
            Column(Modifier.weight(1f)) {
                Text(text, style = H.body, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("$who · $meta", style = H.small.copy(fontSize = 12.sp), maxLines = 1)
            }
            if (pinned) Icon(Icons.Filled.PushPin, "Pinned", tint = H.Accent, modifier = Modifier.padding(4.dp))
            if (onForget != null) Text("✕", style = H.body.copy(color = H.TextSoft), modifier = Modifier.clickable(onClick = onForget).padding(8.dp))
        }
    }

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Column(Modifier.fillMaxSize().background(H.Surface)) {
            TitleBar("Pins", onDismiss)
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).navigationBarsPadding()) {
                val now = room?.pinned.orEmpty()
                if (now.isNotEmpty()) {
                    SectionTitle("Pinned now")
                    for (m in now) line(m, day(m.createdAt), pinned = true, onForget = null)
                }
                val hist = history
                when {
                    hist == null && error == null -> HearthLoading()
                    error != null -> HearthError(error!!, onRetry = { scope.launch { reload() } })
                    hist!!.isNotEmpty() -> {
                        Row(verticalAlignment = Alignment.Bottom) {
                            SectionTitle("History", modifier = Modifier.weight(1f))
                            Text("Clear all", style = H.body.copy(color = H.Link), modifier = Modifier.clickable { clearing = true }.padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 3.dp))
                        }
                        for (h in hist) line(h.message, "closed ${day(h.closedAt)}", pinned = false) {
                            history = hist - h
                            scope.launch { runCatching { app.repo.purgePin(roomId, h.message.id) }; reload() }
                        }
                    }
                }
                if (now.isEmpty() && history?.isEmpty() == true) HearthEmpty("Nothing here yet")
            }
        }
    }

    if (clearing) HearthDialog(
        title = "Clear pinned history in this chat?", confirm = "Clear", danger = true,
        onConfirm = { history = emptyList(); scope.launch { runCatching { app.repo.purgePins(roomId) }; reload() } },
        onDismiss = { clearing = false },
    )
}
