package org.hearth.messenger.ui.settings

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.SystemUpdate
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthProgress
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.hearth.messenger.BuildConfig
import org.hearth.messenger.data.UpdateInfo
import org.hearth.messenger.hearth

/** The version line in Settings: it says whether Hearth Live Messenger is up to date, checks on a tap, and offers the update when there is one. */
@Composable
fun UpdateRow() {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    val available by app.updater.available.collectAsState()
    var status by remember { mutableStateOf<String?>(null) }
    var show by remember { mutableStateOf(false) }

    val subtitle = status ?: available?.let { "Version ${it.version} is available. Tap to update." } ?: "You have Hearth ${BuildConfig.VERSION_NAME}. Tap to look for a newer one."
    ActionRow(if (available != null) Icons.Filled.SystemUpdate else Icons.Filled.Info, if (available != null) "Update available" else "Check for updates", subtitle) {
        if (available != null) show = true
        else scope.launch {
            status = "Checking…"
            app.updater.check().onSuccess { status = if (it == null) "You have the latest version." else null; if (it != null) show = true }
                .onFailure { status = "Could not check: ${it.message ?: "no connection"}" }
        }
    }
    if (show) available?.let { UpdateDialog(it) { show = false } }
}

/** The switch for update notifications; it lives with the other notification settings. */
@Composable
fun UpdateNotifyRow() {
    val app = LocalContext.current.hearth
    var tell by remember { mutableStateOf(app.updater.notifyEnabled) }
    ToggleRow(Icons.Filled.Notifications, "Tell me about updates", "A notification when a newer Hearth is ready", tell) { tell = it; app.updater.notifyEnabled = it }
}

/** What an update offers: its notes, a download with progress, then Android's own installer. */
@Composable
fun UpdateDialog(info: UpdateInfo, onClose: () -> Unit) {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var progress by remember { mutableFloatStateOf(0f) }
    var problem by remember { mutableStateOf<String?>(null) }
    HearthDialog(
        title = "Version ${info.version} is ready",
        confirm = if (busy) "Downloading…" else "Update",
        cancel = "Later",
        busy = busy,
        closeOnConfirm = false,
        onDismiss = onClose,
        onConfirm = {
            // Android only installs apps from sources the person has allowed; the first time it has to be allowed for this app.
            if (!context.packageManager.canRequestPackageInstalls()) {
                problem = "Allow installing updates, then tap Update again."
                context.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } else {
                busy = true; problem = null
                scope.launch {
                    runCatching { app.updater.download(info) { progress = it } }
                        .onSuccess { app.updater.install(it); onClose() }
                        .onFailure { problem = it.message ?: "The download failed."; busy = false }
                }
            }
        },
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (info.notes.isNotBlank()) Text(info.notes.take(600), style = H.body, modifier = Modifier.heightIn(max = 260.dp).verticalScroll(rememberScrollState()))
            if (info.size > 0) Text("${"%.0f".format(info.size / 1048576.0)} MB", style = H.small)
            if (busy) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                HearthProgress(progress, Modifier.weight(1f))
                Text("${(progress.coerceIn(0f, 1f) * 100).toInt()}%", style = H.small)
            }
            problem?.let { Text(it, style = H.body.copy(color = H.Danger)) }
        }
    }
}
