package org.hearth.messenger.ui.hearth.home

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.BuddyRow
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.PresenceSquare
import org.hearth.messenger.ui.hearth.SectionTitle

@Immutable
data class Buddy(val id: String, val name: String, val presence: Presence, val note: String = "", val typing: Boolean = false, val sending: String? = null)

@Immutable
data class Request(val id: String, val name: String, val incoming: Boolean)

/** The Contacts tab: people grouped by how they are now, then requests with Accept and Ignore, then my friend code. */
@Composable
fun ContactsList(
    buddies: List<Buddy>, requests: List<Request>, friendCode: String?, selected: String?,
    onOpen: (Buddy) -> Unit, onMenu: (Buddy) -> Unit, onAccept: (Request) -> Unit, onIgnore: (Request) -> Unit, onCancel: (Request) -> Unit,
    onCopyCode: () -> Unit, onNewCode: () -> Unit, modifier: Modifier = Modifier,
    blocked: List<Buddy> = emptyList(), onUnblock: (Buddy) -> Unit = {},
) {
    val groups = listOf(
        "Available" to Presence.Online, "Busy" to Presence.Busy, "Away" to Presence.Away, "Offline" to Presence.Offline,
    )
    val folds = rememberFolds()
    LazyColumn(modifier.fillMaxSize().background(H.Surface), contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 12.dp)) {
        for ((title, p) in groups) {
            val people = buddies.filter { it.presence == p }
            val folded = title in folds.value
            item(key = "sec-$title") { SectionTitle(title, "(${people.size})", folded = folded, onToggle = { folds.toggle(title) }) }
            if (!folded) items(people, key = { "b-" + it.id }) { b ->
                BuddyRow(selected = b.id == selected, onClick = { onOpen(b) }, onLongClick = { onMenu(b) }) {
                    PresenceSquare(b.presence)
                    Text(b.name, style = H.body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = if (b.typing || b.sending != null) Modifier.weight(1f) else Modifier.weight(1f, fill = false))
                    if (b.typing || b.sending != null) {
                        Text(b.sending?.let { org.hearth.messenger.data.doing(it) + "…" } ?: "writing…", maxLines = 1, style = H.body.copy(fontSize = 12.sp, color = H.Typing))
                    } else if (b.note.isNotEmpty()) {
                        Text(b.note, style = H.body.copy(fontSize = 12.sp, color = H.TextFaint), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    }
                }
            }
        }
        if (requests.isNotEmpty()) {
            val inn = requests.count { it.incoming }; val out = requests.size - inn
            val count = listOfNotNull(if (inn > 0) "$inn in" else null, if (out > 0) "$out sent" else null).joinToString(" · ")
            val folded = "Requests" in folds.value
            item(key = "sec-req") { SectionTitle("Requests", "($count)", folded = folded, onToggle = { folds.toggle("Requests") }) }
            if (!folded) items(requests, key = { "r-" + it.id }) { r ->
                Row(
                    Modifier.fillMaxWidth().height(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 34.dp else 44.dp).padding(start = 26.dp, end = 16.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(Modifier.width(10.dp).height(10.dp).background(H.SqOnline, androidx.compose.foundation.shape.RoundedCornerShape(2.dp)))
                    Text(r.name, style = H.body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    if (r.incoming) {
                        PillButton("Accept", ButtonKind.Primary) { onAccept(r) }
                        PillButton("Ignore") { onIgnore(r) }
                    } else {
                        Text("Sent", style = H.body.copy(fontSize = 12.sp, color = H.TextFaint))
                        PillButton("Cancel") { onCancel(r) }
                    }
                }
            }
        }
        if (blocked.isNotEmpty()) {
            item(key = "sec-blocked") { SectionTitle("Blocked", "(${blocked.size})") }
            items(blocked, key = { "x-" + it.id }) { b ->
                Row(
                    Modifier.fillMaxWidth().height(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 34.dp else 44.dp).padding(start = 26.dp, end = 16.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(Modifier.width(10.dp).height(10.dp).background(H.SqOffline, androidx.compose.foundation.shape.RoundedCornerShape(2.dp)))
                    Text(b.name, style = H.body, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    Text("Unblock", style = H.body.copy(fontSize = 12.sp, color = H.Typing), modifier = Modifier.clickable { onUnblock(b) })
                }
            }
        }
        if (friendCode != null) item(key = "code") {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 3.dp), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("My friend code", style = H.section.copy(fontSize = 14.sp))
                Text(friendCode, style = H.body.copy(fontSize = 12.sp, color = H.TextFaint))
                Text("· Copy", style = H.body.copy(fontSize = 12.sp, color = H.TextFaint), modifier = Modifier.clickable(onClick = onCopyCode))
                Text("· New code", style = H.body.copy(fontSize = 12.sp, color = H.TextFaint), modifier = Modifier.clickable(onClick = onNewCode))
            }
        }
    }
}

/** Which contact sections are folded, kept between launches by section name (Available, Busy, Away, Offline, Requests). */
private class Folds(private val prefs: android.content.SharedPreferences?, val value: Set<String>, private val set: (Set<String>) -> Unit) {
    fun toggle(name: String) {
        val next = if (name in value) value - name else value + name
        set(next)
        prefs?.edit()?.putStringSet("folded_contact_sections", next)?.apply()
    }
}

@Composable
private fun rememberFolds(): Folds {
    val context = androidx.compose.ui.platform.LocalContext.current
    val prefs = androidx.compose.runtime.remember { runCatching { context.getSharedPreferences("hearth_ui", android.content.Context.MODE_PRIVATE) }.getOrNull() }
    var value by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(prefs?.getStringSet("folded_contact_sections", emptySet())?.toSet() ?: emptySet()) }
    return Folds(prefs, value) { value = it }
}
