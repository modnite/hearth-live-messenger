package org.hearth.messenger.ui.hearth

import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.outlined.SentimentSatisfied
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.chat.ChatHead
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.PictureFill

/*
 * A phone on its side: one screen at a time, as in WhatsApp and Signal, with headers cut to one row
 * so the short window goes to the list or the messages. The sky and bars run under the camera
 * cutout and the side bars; only the contents step aside by [safeEdges].
 */

/** The short sky: the same blues as the tall one, pressed into one row. */
fun Modifier.skyShort(): Modifier = sky()

/** Home on its side: my tile, name and status, the search pill, and the three tabs, all on one row. */
@Composable
fun ShortHomeHeader(
    me: MeHeader, search: String, onSearch: (String) -> Unit, hint: String,
    tabs: List<String>, tab: Int, onTab: (Int) -> Unit, onStatus: () -> Unit, onPicture: () -> Unit,
    onNewChat: (() -> Unit)? = null, onEditProfile: (() -> Unit)? = null,
) {
    val (s0, s1) = sideEdges()
    Row(
        Modifier.fillMaxWidth().skyShort().statusBarsPadding().padding(start = 12.dp + s0, end = 12.dp + s1, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        FramedTile(30.dp, me.presence != Presence.Offline, Modifier.clickable(onClick = onPicture)) { PictureFill(me.picture) }
        Column(Modifier.width(150.dp).clickable(onClick = onStatus)) {
            Row(verticalAlignment = Alignment.Bottom) {
                Text(me.name, style = H.body.copy(fontSize = 16.sp, lineHeight = 20.sp), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Text(" (${me.statusWord}) ▾", style = H.body.copy(fontSize = 11.sp, lineHeight = 18.sp), maxLines = 1)
            }
            if (me.personalMessage.isNotEmpty()) Text(me.personalMessage, style = H.body.copy(fontSize = 11.5.sp, lineHeight = 14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        // Settings has nothing to search; its corner holds Edit profile instead.
        if (onEditProfile == null) SearchPill(search, onSearch, hint, Modifier.weight(1f))
        else Box(Modifier.weight(1f)) {
            Text(
                "Edit profile", style = H.body.copy(fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = H.Section),
                modifier = Modifier.clip(RoundedCornerShape(12.dp)).background(H.Surface.copy(alpha = 0.6f)).clickable(onClick = onEditProfile).padding(horizontal = 12.dp, vertical = 3.dp),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            tabs.forEachIndexed { i, t ->
                val on = i == tab
                Text(
                    t, style = H.body.copy(fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = if (on) Color.White else H.Section),
                    // The open tab is the solid blue of the bars, so it reads at a glance on the light sky band.
                    modifier = Modifier.clip(RoundedCornerShape(12.dp)).then(if (on) Modifier.background(H.bar) else Modifier.background(H.Surface.copy(alpha = 0.6f)))
                        .clickable { onTab(i) }.padding(horizontal = 12.dp, vertical = 3.dp),
                )
            }
        }
        if (onNewChat != null) Box(
            Modifier.size(30.dp).clip(RoundedCornerShape(10.dp)).background(H.bar).clickable(onClick = onNewChat),
            contentAlignment = Alignment.Center,
        ) { Text("+", style = H.body.copy(fontSize = 20.sp, lineHeight = 22.sp, color = Color.White)) }
    }
}

/** A chat on its side: back, small tile, name and status, the lock, and Nudge · Call, in one blue row. */
@Composable
fun ShortChatHeader(head: ChatHead, onBack: (() -> Unit)?, onDetails: () -> Unit, onNudge: () -> Unit, onCall: () -> Unit, onMore: (() -> Unit)? = null) {
    val (s0, s1) = sideEdges()
    Row(
        Modifier.fillMaxWidth().skyShort().statusBarsPadding().padding(start = 8.dp + s0, end = 6.dp + s1, top = 0.dp, bottom = 0.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (onBack != null) Box(Modifier.size(width = 32.dp, height = 44.dp).clickable(onClick = onBack), contentAlignment = Alignment.Center) {
            Text("‹", style = H.body.copy(fontSize = 26.sp, lineHeight = 26.sp, color = H.Section))
        }
        Row(Modifier.weight(1f).clickable(onClick = onDetails), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            FramedTile(30.dp, head.online) { PictureFill(head.picture) }
            Text(head.title, style = H.body.copy(fontSize = 16.sp, color = H.Caption), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            if (head.statusWord != null) Text("(${head.statusWord})", style = H.body.copy(fontSize = 12.sp, color = H.Caption))
            if (head.encrypted) Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Lock, null, tint = H.Section, modifier = Modifier.size(12.dp))
                Text(" End-to-end encrypted", style = H.body.copy(fontSize = 12.sp, color = H.Section), maxLines = 1)
            } else if (head.line != null) Text(head.line, style = H.body.copy(fontSize = 12.sp, color = H.Section), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        }
        val words = buildList {
            if (head.showNudge) add("Nudge" to onNudge)
            if (head.canCall) add("Call" to onCall)
            if (onMore != null) add("More" to onMore)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            words.forEachIndexed { i, (w, act) ->
                if (i > 0) Text("·", style = H.body.copy(fontSize = 13.sp, color = H.Section))
                org.hearth.messenger.ui.hearth.chat.HeaderWord(w, 13.sp, act)
            }
        }
    }
}

/** The message box on its side: the same message bar as upright, a little shorter. */
@Composable
fun ShortComposer(
    text: String, onText: (String) -> Unit, onSend: () -> Unit, onEmoji: () -> Unit, onSticker: () -> Unit, onAttach: () -> Unit, onMic: () -> Unit,
    hint: String = "Message", field: (@Composable (Modifier) -> Unit)? = null, drawerOpen: Boolean = false, onNudge: (() -> Unit)? = null,
    voiceNotes: Boolean = true,
) {
    val (s0, s1) = sideEdges()
    org.hearth.messenger.ui.hearth.chat.MessageBar(
        text, onText, onSend, onEmoji, onAttach, onMic, hint, field, drawerOpen = drawerOpen, short = true, onNudge = onNudge, voiceNotes = voiceNotes,
        modifier = Modifier.background(H.composer).drawBehind { drawLine(H.Line, Offset(0f, 0f), Offset(size.width, 0f), 1.dp.toPx()) }
            .padding(start = 10.dp + s0, end = 10.dp + s1, top = 6.dp, bottom = 6.dp),
    )
}
