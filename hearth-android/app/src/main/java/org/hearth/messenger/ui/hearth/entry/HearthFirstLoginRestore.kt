package org.hearth.messenger.ui.hearth.entry

import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.documentfile.provider.DocumentFile
import java.text.DateFormat
import java.util.Date
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.BackupException
import org.hearth.messenger.data.Destination
import org.hearth.messenger.data.RemoteEntry
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.settings.REMOTE_KINDS

/**
 * Signing in found a backup that the password just typed does not open (it was reset, or the backup is an old one under a passphrase). A backup
 * that does open is put back by BackupSync without this screen. Asks for the earlier password, offers another place (a file, a folder or cloud
 * drive, WebDAV or Nextcloud, S3, FTP, SFTP), or starts fresh.
 */
@Composable
fun HearthFirstLoginRestore(password: String, onClose: () -> Unit) {
    val context = LocalContext.current
    val app = context.hearth
    var checking by remember { mutableStateOf(true) }
    var found by remember { mutableStateOf<Pair<Destination, RemoteEntry>?>(null) }
    var choosing by remember { mutableStateOf(false) }
    var form by remember { mutableStateOf<String?>(null) }
    var usePassphrase by remember { mutableStateOf(false) }
    var secret by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val serverPlace = remember { Destination("server", Destination.KIND_SERVER, app.store.server.removePrefix("https://").removePrefix("http://"), app.store.server) }

    fun say(text: String) = Toast.makeText(context.applicationContext, text, Toast.LENGTH_LONG).show()
    fun finish(fresh: Boolean) { app.store.restoreOffered = true; app.backup.firstLoginOffer.value = null; app.backup.sync.settled(password, fresh); onClose() }
    // The account password opens a backup sealed under it; a passphrase opens an older one.
    fun accountPassword() = if (usePassphrase) password else secret.ifEmpty { password }
    fun passphrase() = if (usePassphrase) secret.takeIf { it.isNotEmpty() } else null
    fun failed(e: Throwable, fallback: String) {
        if (e is BackupException && e.needsPassphrase) { usePassphrase = true; secret = ""; error = "This backup was sealed with a passphrase." }
        else { error = e.message ?: fallback; say(error!!) }
    }

    /** Restore the newest backup in [dest] (or [entry]). */
    fun restore(dest: Destination, entry: RemoteEntry? = null) {
        val pass = passphrase()
        val pw = accountPassword()
        busy = true; error = null
        app.scope.launch {
            runCatching {
                val e = entry ?: app.backup.backupsIn(dest).firstOrNull() ?: throw BackupException("No backup found in ${dest.label}.")
                app.backup.restoreFrom(dest, e.name, pass, pw)
            }.onSuccess { say(it); finish(fresh = false) }.onFailure { failed(it, "Something went wrong.") }
            busy = false
        }
    }

    LaunchedEffect(Unit) {
        found = runCatching {
            withContext(Dispatchers.IO) { app.backup.backupsIn(serverPlace).firstOrNull()?.let { serverPlace to it } }
        }.getOrNull()
        checking = false
        // Only offered when a backup was actually found: otherwise step aside (and ask again on a later first sign-in).
        if (found == null && !choosing && form == null) { app.backup.firstLoginOffer.value = null; onClose() }
    }

    val openFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val pass = passphrase()
        val pw = accountPassword()
        busy = true; error = null
        app.scope.launch {
            runCatching {
                val bytes = withContext(Dispatchers.IO) { app.backup.readUri(uri) }
                app.backup.apply(bytes, pass, pw)
            }.onSuccess { say(it); finish(fresh = false) }.onFailure { failed(it, "Could not read that file.") }
            busy = false
        }
    }
    val openFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        runCatching { context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) }
        val name = DocumentFile.fromTreeUri(context, uri)?.name ?: "Folder"
        restore(Destination(UUID.randomUUID().toString().take(8), Destination.KIND_FOLDER, name, uri.toString()))
    }

    form?.let { kind ->
        BackHandler { form = null }
        org.hearth.messenger.ui.settings.RemotePlaceForm(kind, onCancel = { form = null }) { dest -> form = null; restore(dest) }
        return
    }

    // Going back leaves things as they are: the next sign-in with a password asks again.
    BackHandler { app.backup.firstLoginOffer.value = null; onClose() }
    if (checking || found == null && !choosing) return
    val when_ = found?.second?.modified?.let { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(it)) }
    val size = found?.second?.size?.takeIf { it > 0 }?.let { " \u00B7 " + android.text.format.Formatter.formatShortFileSize(context, it) } ?: ""
    RestoreView(
        state = RestoreState(
            summary = when {
                checking -> "Looking for a backup\u2026"
                found != null -> "Newest: $when_ on ${serverPlace.label}$size"
                else -> serverPlace.label
            },
            headline = when { checking -> "Restore a backup"; found != null -> "A backup was found"; else -> "No backup on this server" },
            found = true,
            restoreLabel = if (found != null || checking) "Restore" else "Choose a source",
            usePassphrase = usePassphrase,
            secret = secret,
            busy = busy || checking,
            error = error,
        ),
        onUseAccountPassword = { if (usePassphrase) { usePassphrase = false; secret = "" } },
        onUsePassphrase = { if (!usePassphrase) { usePassphrase = true; secret = "" } },
        onSecret = { secret = it },
        onRestore = { val f = found; if (f != null) restore(f.first, f.second) else choosing = true },
        onSkip = { finish(fresh = true) },
        onOtherSource = if (found != null) ({ choosing = true }) else null,
        footer = { org.hearth.messenger.ui.settings.ActivityLine() },
    )

    if (choosing) HearthMenu(
        "Restore from",
        buildList {
            found?.let { (d, e) -> add(MenuItem("Your backup on this server") { restore(d, e) }) }
            add(MenuItem("A file") { openFile.launch(arrayOf("*/*")) })
            add(MenuItem("A folder or cloud drive") { openFolder.launch(null) })
            add(MenuItem("WebDAV or Nextcloud") { form = Destination.KIND_DAV })
            for (k in REMOTE_KINDS) add(MenuItem(k.title) { form = k.kind })
        },
    ) { choosing = false }
}
