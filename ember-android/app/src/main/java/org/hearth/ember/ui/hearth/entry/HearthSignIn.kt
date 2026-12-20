package org.hearth.ember.ui.hearth.entry

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.hearth.ember.data.ApiException
import org.hearth.ember.ember

/**
 * Sign in to a Hearth server, or make an account on one, drawn with the Hearth SignInView. The logic is the old LoginScreen's: the server
 * address is remembered, the server's own line shows once it answers, a two-step code is asked for when the server says so, an invite code
 * when registering on a server that wants one, and a restore from a backup can start right here.
 */
@Composable
fun HearthSignIn() {
    val context = LocalContext.current
    val app = context.ember
    val scope = rememberCoroutineScope()
    var server by remember { mutableStateOf(app.store.server.removePrefix("https://").takeIf { it.isNotBlank() && !it.startsWith("http://localhost") } ?: "") }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var invite by remember { mutableStateOf("") }
    var displayName by remember { mutableStateOf("") }
    var joining by remember { mutableStateOf(false) }
    var show by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var restoring by remember { mutableStateOf(false) }
    // The server ended the last session: say so here, on the sign-in screen, and nowhere else.
    var error by remember { mutableStateOf<String?>(app.repo.signInNotice.value) }
    var code by remember { mutableStateOf("") }
    var needsCode by remember { mutableStateOf(false) }
    var needsInvite by remember { mutableStateOf(false) }

    fun submit() {
        if (busy) return
        error = null
        app.repo.signInNotice.value = null
        if (server.isBlank()) { error = "Enter your server address."; return }
        if (username.isBlank() || password.isEmpty()) { error = "Enter your username and password."; return }
        busy = true
        scope.launch {
            try {
                if (joining) app.repo.register(server, invite, username, displayName.ifBlank { username }, password)
                else { app.repo.signIn(server, username, password, if (needsCode) code.trim() else null); app.backup.offerRestoreAfterSignIn(password) }
                // The password is in hand: put the backup key under it (in the background, for backups to use later).
                app.scope.launch(Dispatchers.Default) { runCatching { app.backup.adoptPassword(password, false) } }
            } catch (e: ApiException) {
                if (e.message?.contains("two-step", ignoreCase = true) == true) needsCode = true
                if (joining && e.message?.contains("invite code", ignoreCase = true) == true) { needsInvite = true; error = "This server needs an invite code. Enter the one you were given." }
                else error = e.message
            } catch (e: Exception) {
                error = "Something went wrong. Try again."
            } finally {
                busy = false
            }
        }
    }

    // What the server offers, read once the address looks complete.
    var serverLine by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(server) {
        serverLine = null
        if (server.length < 4 || !server.contains('.')) return@LaunchedEffect
        delay(600)
        runCatching { app.api.serverInfoAt(server) }.getOrNull()?.let { i ->
            val on = listOf("calls" to "calls", "backups" to "backups", "twoStep" to "two-step").filter { i.features[it.first] == true }.joinToString(", ") { it.second }
            serverLine = (i.name ?: "Server") + (i.version?.let { " $it" } ?: "") + if (on.isNotEmpty()) " \u00B7 $on on" else ""
        }
    }

    Box(Modifier.fillMaxSize()) {
        SignInView(
            state = SignInState(
                server = server, username = username, password = password, twoStepCode = code,
                serverInfo = serverLine, askTwoStep = needsCode, inviteRequired = needsInvite, invite = invite,
                error = error, busy = busy, creating = joining, displayName = displayName,
                // The server address is always remembered; there is nothing else to remember.
                rememberShown = false, showPassword = show,
            ),
            onServer = { server = it; error = null },
            onUsername = { username = it; error = null },
            onPassword = { password = it; error = null },
            onTwoStepCode = { code = it; error = null },
            onRemember = {},
            onSignIn = { submit() },
            onInvite = { invite = it; error = null },
            onCreateAccount = { joining = true; error = null },
            onDisplayName = { displayName = it; error = null },
            onHaveAccount = { joining = false; error = null },
            onRestore = { restoring = true },
            onShowPassword = { show = it },
        )
        // A restore started from here shows its progress here too, until the app itself takes over.
        val activity by app.backup.activity.collectAsState()
        activity?.let { a -> org.hearth.ember.ui.settings.BackupActivityBar(a, padStatusBar = true) {} }
    }
    if (restoring) org.hearth.ember.ui.settings.RestoreOnSignIn(server, username, password) { restoring = false }
}
