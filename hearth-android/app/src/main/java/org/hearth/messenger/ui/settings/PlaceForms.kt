package org.hearth.messenger.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.Destination
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.HearthSwitch
import androidx.compose.foundation.layout.heightIn

/** The kinds of place that need a form, with the words that go with them. */
internal data class RemoteKind(val kind: String, val title: String, val subtitle: String)

internal val REMOTE_KINDS = listOf(
    RemoteKind(Destination.KIND_S3, "S3-compatible storage", "MinIO, Backblaze B2, Wasabi, Cloudflare R2, Garage, Amazon S3"),
    RemoteKind(Destination.KIND_FTP, "FTP or FTPS", "Your own FTP server, with or without TLS"),
    RemoteKind(Destination.KIND_SFTP, "SFTP (SSH)", "Any machine you can sign in to over SSH"),
)

/**
 * The form for one kind of remote place. "Check and add" tries the place first (lists what is in it) and hands it back only if it answers, so a
 * wrong password or address is found now and not on the night of the first scheduled backup.
 */
@Composable
internal fun RemotePlaceForm(kind: String, onCancel: () -> Unit, onDone: (Destination) -> Unit) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    var host by remember { mutableStateOf("") }
    var region by remember { mutableStateOf("") }
    var bucket by remember { mutableStateOf("") }
    var folder by remember { mutableStateOf("") }
    var user by remember { mutableStateOf("") }
    var pass by remember { mutableStateOf("") }
    var tls by remember { mutableStateOf(true) }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val info = (REMOTE_KINDS + RemoteKind(Destination.KIND_DAV, "WebDAV or Nextcloud", "Your own server")).first { it.kind == kind }
    val s3 = kind == Destination.KIND_S3

    fun build(): Destination {
        val h = host.trim()
        return when (kind) {
            Destination.KIND_S3 -> Destination(UUID.randomUUID().toString().take(8), kind, "${bucket.trim()} at ${h.removePrefix("https://").removePrefix("http://").substringBefore('/')}", h, user.trim(), pass, "${region.trim()}|${bucket.trim()}|${folder.trim()}")
            Destination.KIND_FTP -> Destination(UUID.randomUUID().toString().take(8), kind, "${h.substringBefore(':').ifBlank { "FTP" }} (${if (tls) "FTPS" else "FTP"})", "${if (tls) "ftps" else "ftp"}://$h/${folder.trim().trim('/')}", user.trim(), pass)
            Destination.KIND_DAV -> Destination(UUID.randomUUID().toString().take(8), kind, runCatching { android.net.Uri.parse(h).host }.getOrNull() ?: "WebDAV", h, user.trim(), pass)
            else -> Destination(UUID.randomUUID().toString().take(8), kind, "${h.substringBefore(':').ifBlank { "SFTP" }} (SFTP)", "sftp://$h/${folder.trim().trim('/')}", user.trim(), pass)
        }
    }

    val ready = !busy && host.isNotBlank() && (!s3 || bucket.isNotBlank())
    fun check() {
        val d = build()
        busy = true; problem = null
        scope.launch {
            runCatching { withContext(Dispatchers.IO) { app.backup.target(d).list() } }
                .onSuccess { onDone(d) }
                .onFailure { problem = it.message ?: "Could not reach it." }
            busy = false
        }
    }

    HearthDialog(
        title = info.title,
        confirm = if (busy) "Checking…" else "Check and add",
        confirmEnabled = ready,
        busy = busy,
        closeOnConfirm = false,
        onConfirm = { check() },
        onDismiss = onCancel,
    ) {
        Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            HearthField(host, { host = it }, if (s3) "Address (https://…)" else if (kind == Destination.KIND_DAV) "Folder address (https://…)" else "Server")
            if (s3) {
                HearthField(region, { region = it }, "Region (optional)")
                HearthField(bucket, { bucket = it }, "Bucket")
            }
            if (kind != Destination.KIND_DAV) HearthField(folder, { folder = it }, if (s3) "Folder in the bucket (optional)" else "Folder (optional)")
            HearthField(user, { user = it }, if (s3) "Access key" else "Username")
            HearthField(pass, { pass = it }, if (s3) "Secret key" else "Password", visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { if (ready) check() }))
            if (kind == Destination.KIND_FTP) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("Encrypt the connection (FTPS)", style = H.body)
                    HearthSwitch(tls, { tls = it })
                }
            }
            problem?.let { Text(it, style = H.body.copy(color = H.Danger)) }
        }
    }
}
