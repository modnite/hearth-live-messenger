package org.hearth.messenger.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Backup
import androidx.compose.material.icons.filled.Restore

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.hearth.messenger.data.BackupActivity
import org.hearth.messenger.data.BackupScheduler
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.hearthClick
import org.hearth.messenger.ui.hearth.sky

/** What is going on, as one thing every screen can show. Null when nothing is. */
@Composable
fun rememberBackupActivity(): State<BackupActivity?> = LocalContext.current.hearth.backup.activity.collectAsState()

/** One line and a bar for whatever backup or restore is going on, to put inside a dialog or a page. Nothing when none is. */
@Composable
fun ActivityLine(modifier: Modifier = Modifier) {
    val a by LocalContext.current.hearth.backup.activity.collectAsState()
    a?.let {
        Column(modifier.fillMaxWidth().padding(top = 8.dp)) {
            Text(it.text, style = H.small)
            BackupProgress(Modifier.fillMaxWidth().padding(top = 6.dp), it.fraction?.let { f -> { f } })
        }
    }
}

/**
 * A strip across the top of every screen while a backup or restore runs, in the sky band like every Hearth header. It says what the step is,
 * opens the backup page when tapped, and, for a backup, has the Cancel word: a backup only ever stops when it is cancelled here, on the backup
 * page or from its notification.
 */
@Composable
fun BackupActivityBar(activity: BackupActivity, padStatusBar: Boolean, onOpen: () -> Unit) {
    val context = LocalContext.current
    Column(Modifier.fillMaxWidth().sky().then(if (padStatusBar) Modifier.statusBarsPadding() else Modifier)) {
        Row(Modifier.fillMaxWidth().hearthClick(onOpen).padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(if (activity.restore) "Restoring" else "Backing up", style = H.bold)
                Text(activity.text, style = H.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (activity.canCancel) PillButton("Cancel") { BackupScheduler.cancel(context) }
        }
        BackupProgress(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(bottom = 8.dp), activity.fraction?.let { f -> { f } })
    }
}
