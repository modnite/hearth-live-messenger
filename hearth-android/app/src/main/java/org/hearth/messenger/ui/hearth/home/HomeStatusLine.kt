package org.hearth.messenger.ui.hearth.home

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.hearth.messenger.data.BackupSync
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthProgress
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.PresenceSquare
import org.hearth.messenger.ui.hearth.sideEdges

/** What the line under the list says. Without a [square] it is working, with a sliding bar; [again] offers another go. */
@Immutable
data class HomeLine(val text: String, val square: Presence?, val again: Boolean = false)

/** The same words as the desktop app's line. */
fun homeLine(connected: Boolean, wasConnected: Boolean, sync: BackupSync.Now, server: String): HomeLine = when {
    sync == BackupSync.Now.Restoring -> HomeLine("Restoring your backup", null)
    sync == BackupSync.Now.RestoreFailed -> HomeLine("Couldn't restore your backup", Presence.Busy, again = true)
    connected -> HomeLine("Connected \u00B7 " + server.substringAfter("://").trimEnd('/'), Presence.Online)
    wasConnected -> HomeLine("Reconnecting", Presence.Away)
    else -> HomeLine("Connecting", Presence.Away)
}

/** The line under the chats, contacts and settings: the connection, and a backup being put back after signing in. */
@Composable
fun HomeStatusLine(line: HomeLine, onTap: () -> Unit, onAgain: () -> Unit, modifier: Modifier = Modifier) {
    val (e0, e1) = sideEdges()
    Column(modifier.fillMaxWidth().background(H.nav)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(H.Line))
        Row(
            Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom)).fillMaxWidth().height(36.dp)
                .then(if (line.square != null && !line.again) Modifier.clickable(onClick = onTap) else Modifier)
                .padding(start = 16.dp + e0, end = 16.dp + e1),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            line.square?.let { PresenceSquare(it) }
            Text(
                line.text, style = H.small.copy(color = if (line.again) H.Danger else H.TextSoft), maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = if (line.square == null) Modifier else Modifier.weight(1f),
            )
            if (line.square == null) HearthProgress(null, Modifier.weight(1f))
            if (line.again) Text("Try again", style = H.bold.copy(color = H.Link), modifier = Modifier.clickable(onClick = onAgain).padding(vertical = 6.dp))
        }
    }
}
