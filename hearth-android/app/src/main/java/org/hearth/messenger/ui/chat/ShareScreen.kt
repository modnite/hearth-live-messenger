package org.hearth.messenger.ui.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.navigationBars
import org.hearth.messenger.ui.back
import org.hearth.messenger.ui.hearth.hearthClick
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthLook
import org.hearth.messenger.ui.hearth.SearchPill
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.hearth.pictureOf

import org.hearth.messenger.ui.back
import androidx.compose.foundation.layout.imePadding
import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.components.RoomAvatar

/** What another app handed to Hearth Live Messenger to send: some words or a link, and/or files. */
data class SharePayload(val text: String?, val uris: List<Uri>)

/** "Send to…": pick the chat for what was shared from another app, send it there, and open that chat. */
@Composable
fun ShareScreen(nav: NavHostController) {
    val app = LocalContext.current.hearth
    val payload by app.share.collectAsState()
    val rooms by app.repo.rooms.collectAsState()
    val me by app.repo.me.collectAsState()
    val meId = me?.id ?: ""
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var failure by remember { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<org.hearth.messenger.data.Room?>(null) }
    val shown = remember(rooms, query) { rooms.filter { query.isBlank() || it.title(meId).contains(query, true) } }

    fun close() { app.share.value = null; nav.back() }

    Column(Modifier.fillMaxSize().background(H.Surface)) {
        TitleBar("Send to", onBack = { close() })
        val p = payload
        if (p != null) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
                if (!p.text.isNullOrBlank()) Text(p.text, style = H.body, maxLines = 3, overflow = TextOverflow.Ellipsis)
                if (p.uris.isNotEmpty()) Text(if (p.uris.size == 1) "1 file" else "${p.uris.size} files", style = H.small)
            }
        }
        SearchPill(query, { query = it }, "Search chats", Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
        failure?.let { Text(it, style = H.body.copy(color = H.Danger), modifier = Modifier.padding(horizontal = 16.dp)) }
        LazyColumn(Modifier.fillMaxSize().imePadding(), contentPadding = WindowInsets.navigationBars.asPaddingValues()) {
            items(shown, key = { it.id }) { room ->
                Row(Modifier.fillMaxWidth().hearthClick({ if (payload != null) asking = room }).padding(horizontal = 16.dp, vertical = if (HearthLook.compact) 4.dp else 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    FramedTile(if (HearthLook.compact) 36.dp else 44.dp, online = false) { PictureFill(pictureOf(room, meId, app.store.server)) }
                    Spacer(Modifier.width(12.dp))
                    Text(room.title(meId), style = H.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
    // A wrong tap must not send: one question first.
    asking?.let { room ->
        HearthDialog(title = "Send to ${room.title(meId)}?", confirm = "Send", onDismiss = { asking = null }, onConfirm = {
                    val share = payload ?: return@HearthDialog
                    scope.launch {
                        runCatching {
                            if (!share.text.isNullOrBlank()) app.repo.send(room.id, share.text)
                            for (uri in share.uris) app.repo.sendUri(room.id, uri, quality = if (app.prefs.sendHd.value) org.hearth.messenger.data.Quality.HD else org.hearth.messenger.data.Quality.Standard)
                        }.onSuccess {
                            app.share.value = null
                            nav.popBackStack("home", false)
                            nav.navigate("chat/${room.id}") { launchSingleTop = true }
                        }.onFailure { failure = it.message ?: "Could not send." }
                    }
        })
    }
}
