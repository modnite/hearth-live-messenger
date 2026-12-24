package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ExitToApp
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill

@Immutable
data class GroupMember(
    val id: String, val name: String, val status: String, val picture: Picture, val online: Boolean,
    val maker: Boolean = false, val canMakeMaker: Boolean = false, val canRemove: Boolean = false,
    /** Where an online member sits: Available, then Busy, then Away. */
    val rank: Int = 0,
)

@Immutable
data class GroupInfo(
    val name: String, val topic: String?, val picture: Picture, val members: List<GroupMember>,
    val mediaCount: String, val muteValue: String, val notifyValue: String, val encrypted: Boolean,
    /** A direct chat: just the other person, no members, no editing. */
    val dm: Boolean = false, val archived: Boolean = false, val blocked: Boolean = false,
)

@Composable
fun GroupDetailsView(
    g: GroupInfo, onBack: (() -> Unit)?, onEdit: () -> Unit, onChangePicture: () -> Unit, onMakeMaker: (GroupMember) -> Unit,
    onRemove: (GroupMember) -> Unit, onAddPeople: () -> Unit, onMedia: () -> Unit, onMute: () -> Unit, onNotify: () -> Unit,
    onInvite: () -> Unit, onEncryption: () -> Unit, onArchive: () -> Unit, onLeave: () -> Unit, modifier: Modifier = Modifier,
    onBlock: (() -> Unit)? = null, showInvite: Boolean = true, error: String? = null,
) {
    Column(modifier.fillMaxSize().background(H.Surface)) {
        // As a side pane (desktop / DeX) the chat header beside it already names the chat, so no title bar:
        // the picture band takes the sky look and the header's height instead.
        val pane = onBack == null
        if (!pane) TitleBar(g.name, onBack) { if (!g.dm) BarWord("Edit", onEdit) }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            Row(
                Modifier.fillMaxWidth().then(if (pane) Modifier.sky().heightIn(min = 117.dp) else Modifier.background(H.TagServer)).padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                FramedTile(72.dp, true) { PictureFill(g.picture) }
                Column {
                    Text(g.name, style = H.bold.copy(fontSize = 17.sp, lineHeight = 22.sp))
                    if (!g.topic.isNullOrBlank()) Text(if (g.dm) g.topic else "Topic: ${g.topic}", style = H.small.copy(color = H.ReplyText))
                    if (!g.dm) Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        SmallPill("Change picture", onChangePicture)
                        if (pane) SmallPill("Edit", onEdit)
                    }
                }
            }
            if (!g.dm) {
            CapsTitle("${g.members.size} members", Modifier.padding(top = 0.dp))
            @Composable
            fun member(m: GroupMember) {
                PersonRow(if (m.maker) "${m.name} · maker" else m.name, m.status, m.picture, m.online) {
                    if (m.canMakeMaker) Text("Make maker", style = H.body.copy(fontSize = 12.sp, color = H.Typing), modifier = Modifier.clickable { onMakeMaker(m) })
                    if (m.canRemove) Text("Remove", style = H.body.copy(fontSize = 12.sp, color = H.Danger), modifier = Modifier.padding(start = 0.dp).clickable { onRemove(m) })
                }
            }
            // Online people first (Available, Busy, Away), with no heading; offline people under a foldable Offline line, like the contact list.
            // The fold is one choice for every group.
            val online = g.members.filter { it.online }.sortedBy { it.rank }
            val offline = g.members.filter { !it.online }
            online.forEach { member(it) }
            if (offline.isNotEmpty()) {
                var folded by rememberOfflineFold()
                SectionTitle("Offline", "(${offline.size})", folded = folded, onToggle = { folded = !folded })
                if (!folded) offline.forEach { member(it) }
            }
            Text(
                "＋ Add people (your contacts)", style = H.bold.copy(color = H.Accent),
                modifier = Modifier.fillMaxWidth().clickable(onClick = onAddPeople).padding(horizontal = 16.dp, vertical = 8.dp),
            )
            }
            SettingRow("Shared media, files, voice", g.mediaCount.ifEmpty { null }, onClick = onMedia)
            SettingRow("Mute this chat", g.muteValue, onClick = onMute)
            SettingRow("Notify me", g.notifyValue, onClick = onNotify)
            if (showInvite && !g.dm) SettingRow("Invite someone by link", onClick = onInvite)
            if (g.encrypted) SettingRow("End-to-end encrypted", onClick = onEncryption)
            SettingRow(if (g.archived) "Move out of the archive" else "Archive this chat", onClick = onArchive)
            if (g.dm) { if (onBlock != null) SettingRow(if (g.blocked) "Unblock" else "Block", danger = !g.blocked, onClick = onBlock) }
            else SettingRow("Leave group", danger = true, onClick = onLeave)
            if (error != null) Text(error, style = H.small.copy(color = H.Danger), modifier = Modifier.padding(16.dp))
        }
    }
}

/** Whether group member lists keep their Offline section folded; remembered on this device for all groups. */
@Composable
private fun rememberOfflineFold(): androidx.compose.runtime.MutableState<Boolean> {
    val ctx = androidx.compose.ui.platform.LocalContext.current
    val prefs = androidx.compose.runtime.remember(ctx) { runCatching { ctx.getSharedPreferences("hearth_ui", android.content.Context.MODE_PRIVATE) }.getOrNull() }
    val state = androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(prefs?.getBoolean("group_offline_folded", false) ?: false) }
    return object : androidx.compose.runtime.MutableState<Boolean> by state {
        override var value: Boolean
            get() = state.value
            set(v) { state.value = v; prefs?.edit()?.putBoolean("group_offline_folded", v)?.apply() }
    }
}
