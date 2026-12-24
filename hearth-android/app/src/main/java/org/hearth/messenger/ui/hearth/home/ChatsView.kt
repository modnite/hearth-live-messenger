package org.hearth.messenger.ui.hearth.home

import androidx.compose.foundation.background
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.clickable
import androidx.compose.material.icons.filled.NotificationsOff
import androidx.compose.material.icons.filled.Lock
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.CountBadge
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.SearchPill
import org.hearth.messenger.ui.hearth.hearthClick
import org.hearth.messenger.ui.hearth.sky

/** Who I am, as the sky header shows it. */
@Immutable
data class MeHeader(val name: String, val presence: Presence, val statusWord: String, val personalMessage: String, val picture: Picture)

/** A picture: a real image, or until it loads (and in samples) a colour with the first letter. */
@Immutable
data class Picture(val url: String? = null, val fallback: Color = Color(0xFF7D8FA3), val letter: String = "")

enum class PreviewKind { Text, Typing, InCall, Locked }

@Immutable
data class ChatItem(
    val id: String, val title: String, val preview: String, val kind: PreviewKind, val time: String,
    val unread: Int, val online: Boolean, val muted: Boolean, val picture: Picture,
)

/** The picture inside a framed tile. */
@Composable
fun PictureFill(p: Picture, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxSize().background(p.fallback), contentAlignment = Alignment.Center) {
        if (p.url != null) coil.compose.AsyncImage(p.url, null, contentScale = androidx.compose.ui.layout.ContentScale.Crop, modifier = Modifier.fillMaxSize())
        else if (p.letter.isNotEmpty()) Text(p.letter.take(1).uppercase(), style = H.bold.copy(color = Color.White, fontSize = 18.sp))
    }
}

/** The sky header shared by Chats and Contacts: my tile, name and status, personal message, an optional word at the right, the search pill. */
@Composable
fun SkyHeader(
    me: MeHeader, search: String, onSearch: (String) -> Unit, hint: String,
    onStatus: () -> Unit, onMessage: () -> Unit, onPicture: () -> Unit,
    corner: (@Composable () -> Unit)? = null,
    tabs: (@Composable () -> Unit)? = null,
    /** Buttons right of the search bar (Add a contact, New group, menu), the same as the desktop contact list. */
    actions: (@Composable androidx.compose.foundation.layout.RowScope.() -> Unit)? = null,
) {
    val ink = H.Text
    val soft = H.TextSoft
    Column(Modifier.fillMaxWidth().sky().statusBarsPadding().padding(start = 16.dp, end = 16.dp, top = if (org.hearth.messenger.ui.hearth.HearthLook.compact) 8.dp else 16.dp, bottom = if (org.hearth.messenger.ui.hearth.HearthLook.compact) 8.dp else 12.dp), verticalArrangement = Arrangement.spacedBy(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 6.dp else 10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FramedTile(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 36.dp else 50.dp, me.presence != Presence.Offline, Modifier.clickable(onClick = onPicture)) { PictureFill(me.picture) }
            Column(Modifier.weight(1f)) {
                Row(Modifier.clickable(onClick = onStatus), verticalAlignment = Alignment.Bottom) {
                    Text(me.name, style = H.body.copy(fontSize = 19.sp, lineHeight = 24.sp, color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    Text(" (${me.statusWord}) ▾", style = H.body.copy(fontSize = 12.sp, lineHeight = 22.sp, color = ink), maxLines = 1)
                }
                Text(
                    (me.personalMessage.ifEmpty { "Share a quick message" }) + " ▾",
                    style = H.body.copy(fontSize = 12.5.sp, lineHeight = 17.sp, color = if (me.personalMessage.isEmpty()) soft else ink),
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.clickable(onClick = onMessage),
                )
            }
            corner?.invoke()
        }
        if (actions == null) SearchPill(search, onSearch, hint)
        else Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            SearchPill(search, onSearch, hint, Modifier.weight(1f).padding(end = 4.dp))
            actions()
        }
        tabs?.invoke()
    }
}

/** .chat: one conversation row. */
@Composable
fun ChatRow(item: ChatItem, onClick: () -> Unit, onLongClick: () -> Unit, selected: Boolean = false) {
    val (s0, s1) = org.hearth.messenger.ui.hearth.sideEdges()
    val compact = org.hearth.messenger.ui.hearth.HearthLook.compact
    Row(
        Modifier.fillMaxWidth().then(if (selected) Modifier.background(H.selected) else Modifier).hearthClick(onClick, onLongClick)
            .padding(start = 16.dp + s0, end = 16.dp + s1, top = if (compact) 4.dp else 8.dp, bottom = if (compact) 4.dp else 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        FramedTile(if (compact) 36.dp else 48.dp, item.online) { PictureFill(item.picture) }
        Column(Modifier.weight(1f)) {
            Text(item.title, style = H.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val color = when (item.kind) { PreviewKind.Typing -> H.Typing; PreviewKind.InCall -> if (org.hearth.messenger.ui.hearth.HearthLook.dark) H.SqOnline else Color(0xFF2E9E4F); else -> H.TextSoft }
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (item.kind == PreviewKind.Locked) androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.Lock, null, tint = H.TextSoft, modifier = Modifier.size(12.dp).padding(end = 3.dp))
                Text(item.preview, style = H.small.copy(color = color), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (item.muted) androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Default.NotificationsOff, "Muted", tint = H.TextSoft, modifier = Modifier.size(13.dp).padding(end = 2.dp))
                Text(item.time, style = H.body.copy(fontSize = 11.5.sp, lineHeight = 15.sp, color = H.TextSoft))
            }
            if (item.unread > 0) CountBadge(item.unread)
        }
    }
}

/** The rounded-square New chat button, low on the right. */
@Composable
fun BoxScope.NewChatButton(onClick: () -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Box(
        Modifier.align(Alignment.BottomEnd).padding(end = 18.dp, bottom = 18.dp).size(56.dp).shadow(6.dp, shape).clip(shape)
            .background(H.bar).clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Text("+", style = H.body.copy(fontSize = 28.sp, lineHeight = 30.sp, color = Color.White)) }
}

/** The Chats tab under the header: the list, the Archived link, and the New chat button over it. */
@Composable
fun ChatsList(
    items: List<ChatItem>, archived: Int, onOpen: (ChatItem) -> Unit, onMenu: (ChatItem) -> Unit,
    onArchived: () -> Unit, onNewChat: () -> Unit, modifier: Modifier = Modifier, showNewChat: Boolean = true, selected: String? = null,
) {
    Box(modifier.fillMaxSize().background(H.Surface)) {
        LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 88.dp)) {
            items(items, key = { it.id }) { ChatRow(it, { onOpen(it) }, { onMenu(it) }, selected = it.id == selected) }
            if (archived > 0) item {
                Text(
                    "Archived ($archived) ›", style = H.bold.copy(color = H.Section, fontWeight = FontWeight.SemiBold),
                    modifier = Modifier.fillMaxWidth().clickable(onClick = onArchived).padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
        }
        if (showNewChat) NewChatButton(onNewChat)
    }
}
