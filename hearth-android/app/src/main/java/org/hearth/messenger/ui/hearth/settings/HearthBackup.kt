package org.hearth.messenger.ui.hearth.settings

import org.hearth.messenger.ui.back
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.documentfile.provider.DocumentFile
import androidx.navigation.NavHostController
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.BackupException
import org.hearth.messenger.data.BackupNames
import org.hearth.messenger.data.BackupScheduler
import org.hearth.messenger.data.DavTarget
import org.hearth.messenger.data.Destination
import org.hearth.messenger.data.E2eeStatus
import org.hearth.messenger.data.RemoteEntry
import org.hearth.messenger.data.Schedule
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.fileSize
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.hearth.HearthSwitch
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.hearth.PillButton

/** The windows the backup page can have open. */
private sealed interface Dlg {
    class AddRemote(val kind: String) : Dlg
    data object AddDav : Dlg
    data object Timing : Dlg
    data object KeepLast : Dlg
    data object RestoreSource : Dlg
    class Place(val index: Int) : Dlg
    class Key(val text: String, val id: String) : Dlg
    class RestoreList(val dest: Destination, val entries: List<RemoteEntry>) : Dlg
    class AskPassphrase(val then: (String) -> Unit) : Dlg
    class AskPassword(val then: (String) -> Unit) : Dlg
}

private fun whenOf(e: RemoteEntry): String {
    val ms = if (e.modified > 0) e.modified else runCatching {
        SimpleDateFormat("yyyyMMdd-HHmm", Locale.US).parse(e.name.removePrefix(BackupNames.CORE_PREFIX).take(13))?.time
    }.getOrNull() ?: 0L
    return if (ms > 0) SimpleDateFormat("d MMM yyyy, h:mm a", Locale.getDefault()).format(Date(ms)) else e.name
}

private fun ago(ms: Long): String {
    val minutes = (System.currentTimeMillis() - ms) / 60_000
    return when {
        minutes < 1 -> "just now"
        minutes < 60 -> "$minutes min ago"
        minutes < 48 * 60 -> "${minutes / 60} h ago"
        else -> "${minutes / (24 * 60)} days ago"
    }
}

/** 12-hour time with AM or PM, minutes only when there are some ("3 AM", "9:30 PM"). */
private fun clock(minute: Int): String {
    val h = minute / 60
    val m = minute % 60
    val h12 = if (h % 12 == 0) 12 else h % 12
    val ampm = if (h < 12) "AM" else "PM"
    return if (m == 0) "$h12 $ampm" else "%d:%02d %s".format(h12, m, ampm)
}

/** Backup and restore over Hearth Live Messenger's backup engine, drawn with Hearth. Everything the old page did is here. */
@Composable
fun HearthBackupPage(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val settings = app.backup.settings
    val revision by settings.revision.collectAsState()
    val scope = rememberCoroutineScope()
    var dialog by remember { mutableStateOf<Dlg?>(null) }
    var progress by remember { mutableStateOf<String?>(null) }
    var pass by remember { mutableStateOf("") }
    var turningOn by remember { mutableStateOf(false) }
    val activity by app.backup.activity.collectAsState()
    val backingUp = activity?.restore == false
    val syncNow by app.backup.sync.now.collectAsState()
    val syncFailed by app.backup.sync.failed.collectAsState()
    val busy = progress != null || activity != null
    val e2ee by app.e2ee.status.collectAsState()
    // Read here so the page redraws whenever a backup setting changes.
    @Suppress("UNUSED_VARIABLE") val rev = revision

    fun say(text: String) = Toast.makeText(context, text, Toast.LENGTH_LONG).show()
    fun problem(e: Throwable) = say(e.message ?: "Something went wrong.")
    fun reschedule() = BackupScheduler.apply(context, settings)
    fun backUpNow() { BackupScheduler.startManual(context) }

    val addFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        val wasTurningOn = turningOn
        turningOn = false
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching { context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) }
        val name = DocumentFile.fromTreeUri(context, uri)?.name ?: "Folder"
        settings.destinations = settings.destinations.filter { it.uri != uri.toString() } + Destination(UUID.randomUUID().toString().take(8), Destination.KIND_FOLDER, name, uri.toString())
        // The one switch: a folder, a daily backup at the usual hour, and a first backup right away so it is known to work.
        if (wasTurningOn) { settings.schedule = Schedule.Daily; reschedule(); backUpNow() }
    }

    /** Restore from a file's bytes; an old passphrase-sealed one asks for its passphrase. */
    fun restoreBytes(bytes: ByteArray, passphrase: String?, password: String? = null) {
        app.scope.launch {
            progress = "Restoring…"
            runCatching { app.backup.apply(bytes, passphrase, password) }.onSuccess { say(it) }.onFailure { e ->
                if (e is BackupException && e.needsPassword) dialog = Dlg.AskPassword { p -> restoreBytes(bytes, passphrase, p) }
                else if (e is BackupException && e.needsPassphrase) dialog = Dlg.AskPassphrase { p -> restoreBytes(bytes, p) } else problem(e)
            }
            progress = null
        }
    }
    fun restoreEntry(d: Destination, name: String, passphrase: String?, password: String? = null) {
        app.scope.launch {
            progress = "Restoring…"
            runCatching { app.backup.restoreFrom(d, name, passphrase, password) }.onSuccess { say(it) }.onFailure { e ->
                if (e is BackupException && e.needsPassword) dialog = Dlg.AskPassword { p -> restoreEntry(d, name, passphrase, p) }
                else if (e is BackupException && e.needsPassphrase) dialog = Dlg.AskPassphrase { p -> restoreEntry(d, name, p) } else problem(e)
            }
            progress = null
        }
    }
    val openFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) scope.launch { runCatching { withContext(Dispatchers.IO) { app.backup.readUri(uri) } }.onSuccess { restoreBytes(it, settings.passphrase.ifEmpty { null }) }.onFailure { problem(it) } }
    }

    val auto = settings.schedule != Schedule.Off
    val lastRun = settings.lastRuns.values.maxOfOrNull { it.at }
    val last = when {
        settings.destinations.isEmpty() -> "Add a place first"
        lastRun == null -> "Not backed up yet"
        else -> "Last backup ${ago(lastRun)}"
    }
    val places = settings.destinations.map { d ->
        val run = settings.lastRuns[d.id]
        PlaceItem(
            d.label,
            when { run == null -> "Nothing backed up here yet"; run.ok -> "${ago(run.at)}, ${fileSize(run.bytes)}"; else -> "Failed ${ago(run.at)}: ${run.message}" },
            failed = run != null && !run.ok,
        )
    }
    val state = BackupState(
        quotaMb = 0, fileMaxMb = 0, usedMb = 0,
        scheduleOn = auto,
        scheduleValue = if (auto) "${settings.schedule.label} at ${clock(settings.atMinute)}" + (if (settings.wifiOnly) ", Wi-Fi only" else "") else "Off",
        chatHistory = settings.includeHistory, media = settings.includeMedia && settings.includeHistory, keepLast = settings.keep,
        keyCipher = "",
        places = places, serverAdded = settings.destinations.any { it.kind == Destination.KIND_SERVER },
        backUpNowValue = last,
        activity = if (backingUp) activity?.text.orEmpty() else progress ?: activity?.text,
        progress = if (backingUp) activity?.fraction else null,
        canCancel = backingUp,
        encryption = encryptionLine(app.e2ee.latestKeyId, e2ee), syncOn = settings.syncOn,
        syncing = syncNow == org.hearth.messenger.data.BackupSync.Now.Syncing, syncFailed = syncFailed,
    )

    BackupSettingsView(
        state = state, onBack = { nav.back() },
        onThisServer = {
            scope.launch {
                val d = Destination("server", Destination.KIND_SERVER, app.store.server.removePrefix("https://").removePrefix("http://"), app.store.server)
                progress = "Checking the server\u2026"
                runCatching { withContext(Dispatchers.IO) { app.backup.target(d).list() } }.onSuccess { settings.destinations = settings.destinations + d; say("Added ${d.label}.") }.onFailure { problem(it) }
                progress = null
            }
        },
        onFolder = { turningOn = false; addFolder.launch(null) },
        onWebDav = { dialog = Dlg.AddDav },
        onS3 = { dialog = Dlg.AddRemote(Destination.KIND_S3) },
        onFtp = { dialog = Dlg.AddRemote(Destination.KIND_FTP) },
        onSftp = { dialog = Dlg.AddRemote(Destination.KIND_SFTP) },
        onSchedule = { on ->
            when {
                !on -> { settings.schedule = Schedule.Off; reschedule() }
                settings.destinations.isEmpty() -> { turningOn = true; addFolder.launch(null) }
                else -> { settings.schedule = Schedule.Daily; reschedule() }
            }
        },
        onScheduleEdit = { if (auto) dialog = Dlg.Timing },
        onChatHistory = { settings.includeHistory = it },
        onMedia = { if (settings.includeHistory) settings.includeMedia = it },
        onKeepLast = { dialog = Dlg.KeepLast },
        onKey = { scope.launch { runCatching { app.backup.key() }.onSuccess { dialog = Dlg.Key(it.text, it.id) }.onFailure { problem(it) } } },
        onRestore = { dialog = Dlg.RestoreSource },
        onPlace = { dialog = Dlg.Place(it) },
        onBackUpNow = {
            if (settings.destinations.isEmpty()) say("Add a place to keep backups first.") else if (!busy) backUpNow()
        },
        onSync = { on -> settings.syncOn = on; if (on) app.backup.sync.syncNow() },
        onSyncAgain = { app.backup.sync.syncNow() },
        onCancelBackup = { BackupScheduler.cancel(context) },
        status = org.hearth.messenger.ui.settings.BackupStatus.of(settings.destinations, settings.lastRuns, activity, settings.nextAt, settings.schedule != Schedule.Off, BackupScheduler.exactAllowed(context)),
        onAllowExact = {
            if (android.os.Build.VERSION.SDK_INT >= 31) runCatching { context.startActivity(android.content.Intent(android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, android.net.Uri.parse("package:" + context.packageName))) }
        },
        onEncryption = { scope.launch { runCatching { app.e2ee.init(createIfMissing = e2ee == E2eeStatus.None) } } },
    )

    val close = { dialog = null; pass = "" }
    when (val d = dialog) {
        null -> {}
        Dlg.AddDav -> PlaceForm(Destination.KIND_DAV, onCancel = close) { dest -> add(app, dest, ::say, ::problem) { progress = it } }
        is Dlg.AddRemote -> PlaceForm(d.kind, onCancel = close) { dest -> add(app, dest, ::say, ::problem) { progress = it } }
        is Dlg.Place -> {
            val p = settings.destinations.getOrNull(d.index)
            if (p == null) dialog = null else HearthMenu(
                p.label,
                listOf(MenuItem("Remove", danger = true) { settings.destinations = settings.destinations.filter { it.id != p.id }; settings.lastRuns = settings.lastRuns - p.id }),
                close,
            )
        }
        Dlg.Timing -> HearthDialog("Automatic backup", "Done", onConfirm = {}, onDismiss = close, showCancel = false) {
            @Suppress("UNUSED_VARIABLE") val r = revision
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for (s in Schedule.entries.filter { it != Schedule.Off }) Row(
                    Modifier.fillMaxWidth().clickable { settings.schedule = s; reschedule() }.padding(vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(s.label, style = H.body, modifier = Modifier.weight(1f))
                    if (settings.schedule == s) Text("✓", style = H.bold.copy(color = H.Accent))
                }
                Row(Modifier.fillMaxWidth().padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Time", style = H.body, modifier = Modifier.weight(1f))
                    val hour = settings.atMinute / 60
                    PillButton("−") { settings.atMinute = ((hour + 23) % 24) * 60; reschedule() }
                    Text(clock(settings.atMinute), style = H.bold.copy(color = H.Accent))
                    PillButton("+") { settings.atMinute = ((hour + 1) % 24) * 60; reschedule() }
                }
                Row(
                    Modifier.fillMaxWidth().clickable { settings.wifiOnly = !settings.wifiOnly; reschedule() }.padding(vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Only on Wi-Fi", style = H.body, modifier = Modifier.weight(1f))
                    HearthSwitch(settings.wifiOnly, { settings.wifiOnly = it; reschedule() })
                }
            }
        }
        Dlg.KeepLast -> HearthDialog("Keep the last", "Done", onConfirm = {}, onDismiss = close, showCancel = false) {
            @Suppress("UNUSED_VARIABLE") val r = revision
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton("−", enabled = settings.keep > 1) { settings.keep = settings.keep - 1 }
                Text("${settings.keep}", style = H.section, modifier = Modifier.weight(1f))
                PillButton("+", enabled = settings.keep < 30) { settings.keep = settings.keep + 1 }
            }
        }
        is Dlg.Key -> HearthDialog("Backup key", "Copy", onConfirm = {
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Hearth backup key", d.text))
            say("Copied.")
        }, onDismiss = close) {
            Column(Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SelectionContainer { Text(d.text, style = H.body.copy(fontFamily = FontFamily.Monospace), modifier = Modifier.fillMaxWidth()) }
                Text("Key ID ${d.id}", style = H.small)
            }
        }
        Dlg.RestoreSource -> HearthMenu(
            "Restore from",
            settings.destinations.map { dest ->
                MenuItem(dest.label) {
                    scope.launch {
                        progress = "Looking in ${dest.label}…"
                        runCatching { app.backup.backupsIn(dest) }.onSuccess { list -> if (list.isEmpty()) say("No Hearth backups in ${dest.label}.") else dialog = Dlg.RestoreList(dest, list) }.onFailure { problem(it) }
                        progress = null
                    }
                }
            } + MenuItem("A file") { openFile.launch(arrayOf("*/*")) },
            close,
        )
        is Dlg.RestoreList -> HearthMenu(
            "Choose a backup",
            d.entries.take(10).map { e -> MenuItem(whenOf(e) + if (e.size > 0) "  ·  ${fileSize(e.size)}" else "") { restoreEntry(d.dest, e.name, settings.passphrase.ifEmpty { null }) } },
            close,
        )
        is Dlg.AskPassword -> HearthDialog(
            "Your account password", "Restore", onConfirm = { val p = pass; pass = ""; d.then(p) }, onDismiss = close, confirmEnabled = pass.isNotEmpty(),
        ) { HearthField(pass, { pass = it }, "Password", visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(keyboardType = KeyboardType.Password)) }
        is Dlg.AskPassphrase -> HearthDialog(
            "An older backup, sealed with a passphrase", "Restore", onConfirm = { val p = pass; pass = ""; d.then(p) }, onDismiss = close, confirmEnabled = pass.isNotEmpty(),
        ) { HearthField(pass, { pass = it }, "Passphrase", visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(keyboardType = KeyboardType.Password)) }
    }
}

internal fun encryptionLine(keyId: Any?, status: E2eeStatus): String = when (status) {
    E2eeStatus.Ready -> "Key $keyId"
    E2eeStatus.Waiting -> "Waiting to be let in from another device"
    E2eeStatus.None -> "Not set up yet"
    else -> "Checking…"
}

/** Tries the place first and keeps it only if it answers, so a wrong password is found now and not on the night of the first scheduled backup. */
private fun add(
    app: org.hearth.messenger.HearthApp, dest: Destination, say: (String) -> Unit, problem: (Throwable) -> Unit, progress: (String?) -> Unit,
) {
    app.scope.launch {
        progress("Checking ${dest.label}…")
        runCatching {
            withContext(Dispatchers.IO) { if (dest.kind == Destination.KIND_DAV) DavTarget(app.client, dest).list() else app.backup.target(dest).list() }
        }.onSuccess {
            val settings = app.backup.settings
            settings.destinations = settings.destinations + dest
            say("Added ${dest.label}.")
        }.onFailure(problem)
        progress(null)
    }
}

/** The form for one kind of place: address, sign-in and, for S3 and FTP, the few extras they need. */
@Composable
private fun PlaceForm(kind: String, onCancel: () -> Unit, onDone: (Destination) -> Unit) {
    var host by remember { mutableStateOf("") }
    var region by remember { mutableStateOf("") }
    var bucket by remember { mutableStateOf("") }
    var folder by remember { mutableStateOf("") }
    var user by remember { mutableStateOf("") }
    var pw by remember { mutableStateOf("") }
    var tls by remember { mutableStateOf(true) }
    val s3 = kind == Destination.KIND_S3
    val title = when (kind) {
        Destination.KIND_S3 -> "S3-compatible storage"
        Destination.KIND_FTP -> "FTP or FTPS"
        Destination.KIND_SFTP -> "SFTP"
        else -> "WebDAV or Nextcloud"
    }

    fun build(): Destination {
        val h = host.trim()
        val id = UUID.randomUUID().toString().take(8)
        return when (kind) {
            Destination.KIND_S3 -> Destination(id, kind, "${bucket.trim()} at ${h.removePrefix("https://").removePrefix("http://").substringBefore('/')}", h, user.trim(), pw, "${region.trim()}|${bucket.trim()}|${folder.trim()}")
            Destination.KIND_FTP -> Destination(id, kind, "${h.substringBefore(':').ifBlank { "FTP" }} (${if (tls) "FTPS" else "FTP"})", "${if (tls) "ftps" else "ftp"}://$h/${folder.trim().trim('/')}", user.trim(), pw)
            Destination.KIND_DAV -> Destination(id, kind, runCatching { Uri.parse(h).host }.getOrNull() ?: "WebDAV", h, user.trim(), pw)
            else -> Destination(id, kind, "${h.substringBefore(':').ifBlank { "SFTP" }} (SFTP)", "sftp://$h/${folder.trim().trim('/')}", user.trim(), pw)
        }
    }

    HearthDialog(
        title, "Check and add", onConfirm = { onDone(build()) }, onDismiss = onCancel,
        confirmEnabled = host.isNotBlank() && (!s3 || bucket.isNotBlank()),
    ) {
        Column(Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            HearthField(
                host, { host = it },
                when { s3 -> "Address, https://s3.example.com"; kind == Destination.KIND_DAV -> "Folder address"; else -> "Server, server.example.com:2222" },
                keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri),
            )
            if (s3) {
                HearthField(region, { region = it }, "Region (optional)")
                HearthField(bucket, { bucket = it }, "Bucket")
            }
            if (kind != Destination.KIND_DAV) HearthField(folder, { folder = it }, if (s3) "Folder in the bucket (optional)" else "Folder (optional)")
            HearthField(user, { user = it }, if (s3) "Access key" else "Username")
            HearthField(pw, { pw = it }, if (s3) "Secret key" else "Password", visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(keyboardType = KeyboardType.Password))
            if (kind == Destination.KIND_FTP) Row(Modifier.fillMaxWidth().clickable { tls = !tls }, verticalAlignment = Alignment.CenterVertically) {
                Text("Encrypt the connection (FTPS)", style = H.body, modifier = Modifier.weight(1f))
                HearthSwitch(tls, { tls = it })
            }
        }
    }
}
