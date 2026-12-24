package org.hearth.messenger.ui.hearth.settings

import org.hearth.messenger.ui.back
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.SmallPill
import org.hearth.messenger.ui.hearth.home.PictureFill

/** Your name, your picture and the line under your name that your contacts see. */
@Composable
fun HearthProfile(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val me by app.repo.me.collectAsState()
    val scope = rememberCoroutineScope()
    var name by remember(me?.id) { mutableStateOf(me?.displayName ?: "") }
    var about by remember(me?.id) { mutableStateOf(me?.statusMessage ?: "") }
    var saving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            runCatching {
                val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@runCatching
                app.repo.updateAvatar(bytes, context.contentResolver.getType(uri) ?: "image/jpeg")
            }.onFailure { error = it.message }
        }
    }
    val (startEdge, endEdge) = sideEdges()

    SettingsPage("Profile", onBack = { nav.back() }) {
        Column(Modifier.padding(start = 16.dp + startEdge, end = 16.dp + endEdge, top = 16.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                FramedTile(96.dp, me?.isOnline == true) { PictureFill(pictureOf(me, app.store.server)) }
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    SmallPill("Change picture") { pick.launch("image/*") }
                    Text("@" + (me?.username ?: ""), style = H.small)
                }
            }
            HearthField(name, { name = it }, "Display name")
            HearthField(about, { about = it.take(160) }, "Personal message")
            error?.let { Text(it, style = H.small.copy(color = H.Danger)) }
            PillButton(
                "Save", ButtonKind.Primary, Modifier.fillMaxWidth(), enabled = !saving && name.isNotBlank(),
                onClick = {
                    saving = true
                    scope.launch {
                        runCatching { app.repo.updateProfile(name.trim().ifBlank { null }, about.trim()) }
                            .onSuccess { nav.back() }
                            .onFailure { error = it.message }
                        saving = false
                    }
                },
            )
        }
    }
}
