package org.hearth.messenger.ui.hearth.chat

import org.hearth.messenger.ui.back
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.navigation.NavHostController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.data.User
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.*

private fun nameOf(u: User) = u.displayName.ifBlank { u.username }

/** Who is in a chat and what it is called, in the Hearth look. Groups: rename, picture, members, add, remove, make maker, leave. Direct chats: the person. */
@Composable
fun HearthRoomDetails(nav: NavHostController, roomId: String, embedded: Boolean = false) {
    val context = LocalContext.current
    val app = context.hearth
    val rooms by app.repo.rooms.collectAsState()
    val me by app.repo.me.collectAsState()
    val users by app.repo.users.collectAsState()
    val blocked by app.repo.blocked.collectAsState()
    val room = rooms.firstOrNull { it.id == roomId }
    val meId = me?.id ?: ""
    val scope = rememberCoroutineScope()
    val server = app.store.server
    var editing by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var addingPeople by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<User?>(null) }
    var muting by remember { mutableStateOf(false) }
    var notifying by remember { mutableStateOf(false) }
    var pictureMenu by remember { mutableStateOf(false) }
    var encryption by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(room?.isDm) { if (room?.isDm == true) runCatching { app.repo.refreshBlocked() } }

    val pickPicture = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            runCatching {
                val jpeg = withContext(Dispatchers.IO) { groupPictureBytes(context, uri) }
                app.api.uploadRoomAvatar(roomId, jpeg, "image/jpeg")
                app.repo.refreshAll()
            }.onFailure { error = it.message ?: "Could not set that picture." }
        }
    }

    val (startEdge, endEdge) = sideEdges()
    Box(Modifier.fillMaxSize().background(H.Surface)) {
        if (room == null) {
            Column(Modifier.fillMaxSize()) { TitleBar(if (embedded) "Details" else "Chat", if (embedded) null else ({ nav.back() })) }
            return@Box
        }
        val other = room.other(meId)
        val canManage = !room.isDm && (room.createdBy == null || room.createdBy == meId)
        val mutedUntil = room.mutedUntil?.takeIf { it == -1L || it > System.currentTimeMillis() }
        val muteValue = when {
            mutedUntil == null -> "Off"
            mutedUntil == -1L -> "Until I turn it off"
            else -> "Until " + java.text.SimpleDateFormat("d MMM HH:mm", java.util.Locale.getDefault()).format(java.util.Date(mutedUntil))
        }
        val isBlocked = other != null && blocked.any { it.id == other.id }
        val info = GroupInfo(
            name = room.title(meId),
            topic = if (room.isDm) other?.statusMessage.orEmpty() else room.topic,
            picture = pictureOf(room, meId, server),
            members = room.members.map { m ->
                GroupMember(
                    m.id, nameOf(m) + if (m.id == meId) " (you)" else "", m.statusMessage.ifBlank { statusWord(m.status) },
                    pictureOf(m, server), m.isOnline, maker = m.id == room.createdBy,
                    canMakeMaker = canManage && m.id != meId, canRemove = canManage && m.id != meId,
                    rank = when (m.status) { "busy" -> 1; "away" -> 2; else -> 0 },
                )
            },
            mediaCount = "", muteValue = muteValue,
            notifyValue = when (room.notifyLevel) { "none" -> "Nothing"; "mentions" -> "Mentions"; else -> "All" },
            encrypted = room.encrypted, dm = room.isDm, archived = room.archived, blocked = isBlocked,
        )
        GroupDetailsView(
            info, if (embedded) null else ({ nav.back() }),
            onEdit = { editing = true }, onChangePicture = { pictureMenu = true },
            onMakeMaker = { m -> scope.launch { runCatching { app.repo.setOwner(roomId, m.id) }.onFailure { error = it.message } } },
            onRemove = { m -> removing = room.members.firstOrNull { it.id == m.id } },
            onAddPeople = { addingPeople = true }, onMedia = { nav.navigate("media/$roomId") },
            onMute = {
                if (mutedUntil != null) scope.launch { runCatching { app.repo.setMuted(roomId, null) }.onFailure { error = it.message } }
                else muting = true
            },
            onNotify = { notifying = true }, onInvite = {}, onEncryption = { encryption = true },
            onArchive = { scope.launch { runCatching { app.repo.archive(roomId, !room.archived) }.onFailure { error = it.message } } },
            onLeave = { leaving = true },
            modifier = Modifier.padding(start = startEdge, end = endEdge),
            onBlock = other?.let { u ->
                { scope.launch { runCatching { if (isBlocked) app.repo.unblock(u.id) else app.repo.block(u.id) }.onFailure { error = it.message } } }
            },
            showInvite = false, error = error,
        )

        if (editing) {
            var name by remember { mutableStateOf(room.name) }
            var topic by remember { mutableStateOf(room.topic) }
            HearthDialog(
                "Edit group", "Save", confirmEnabled = name.isNotBlank(), onDismiss = { editing = false },
                onConfirm = { scope.launch { runCatching { app.api.renameRoom(roomId, name.trim(), topic.trim()); app.repo.refreshAll() }.onFailure { error = it.message } } },
            ) {
                Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) {
                    HearthField(name, { name = it }, "Group name")
                    HearthField(topic, { topic = it }, "Topic", singleLine = false)
                }
            }
        }
        if (pictureMenu) HearthMenu(
            null,
            listOfNotNull(
                MenuItem("Choose a picture") { pickPicture.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                if (room.avatar != null) MenuItem("Remove the picture") {
                    scope.launch { runCatching { app.api.deleteRoomAvatar(roomId); app.repo.refreshAll() }.onFailure { error = it.message } }
                } else null,
            ),
            onDismiss = { pictureMenu = false },
        )
        removing?.let { who ->
            HearthDialog(
                "Remove ${nameOf(who)}?", "Remove", danger = true, onDismiss = { removing = null },
                onConfirm = { scope.launch { runCatching { app.repo.removeMember(roomId, who.id) }.onFailure { error = it.message } } },
            )
        }
        if (muting) HearthMenu(
            "Mute this chat",
            listOf("1 hour" to 60L * 60_000, "8 hours" to 8L * 60 * 60_000, "1 week" to 7L * 24 * 60 * 60_000).map { (label, span) ->
                MenuItem(label) { scope.launch { runCatching { app.repo.setMuted(roomId, System.currentTimeMillis() + span) }.onFailure { error = it.message } } }
            } + MenuItem("Until I turn it off") { scope.launch { runCatching { app.repo.setMuted(roomId, -1L) }.onFailure { error = it.message } } },
            onDismiss = { muting = false },
        )
        if (notifying) HearthMenu(
            "Notify me",
            listOf("all" to "Every message", "mentions" to "Only when someone names me", "none" to "Nothing at all").map { (value, label) ->
                MenuItem(label, checked = room.notifyLevel == value) { scope.launch { runCatching { app.repo.setNotifyLevel(roomId, value) }.onFailure { error = it.message } } }
            },
            onDismiss = { notifying = false },
        )
        if (encryption) HearthDialog("End-to-end encrypted", "OK", onConfirm = {}, onDismiss = { encryption = false })
        if (addingPeople) {
            val chosen = remember { mutableStateListOf<String>() }
            val inGroup = room.members.map { it.id }.toSet()
            val people = remember(users, me, room.members) { users.values.filter { it.id != meId && it.id !in inGroup }.sortedBy { it.displayName.lowercase() } }
            HearthDialog(
                "Add people", if (chosen.isEmpty()) "Add" else "Add ${chosen.size}", confirmEnabled = chosen.isNotEmpty(),
                onDismiss = { addingPeople = false },
                onConfirm = {
                    val ids = chosen.toList()
                    scope.launch {
                        runCatching { app.repo.addMembers(roomId, ids) }
                            .onSuccess { r ->
                                if (r.skipped.isNotEmpty()) {
                                    val names = users.mapValues { nameOf(it.value) }
                                    error = (if (r.added.isNotEmpty()) "Added the others. " else "") + r.skipped.joinToString("\n") { "${names[it.id] ?: "Someone"}: ${it.reason}" }
                                }
                            }
                            .onFailure { error = it.message ?: "Could not add them." }
                    }
                },
            ) {
                Column(Modifier.heightIn(max = 320.dp).verticalScroll(rememberScrollState())) {
                    people.forEach { u ->
                        PersonRow(nameOf(u), u.username, pictureOf(u, server), u.isOnline, onClick = { if (u.id in chosen) chosen.remove(u.id) else chosen.add(u.id) }) {
                            HearthCheck(u.id in chosen)
                        }
                    }
                }
            }
        }
        if (leaving) HearthDialog(
            "Leave this group?", "Leave", danger = true, onDismiss = { leaving = false },
            onConfirm = {
                scope.launch {
                    runCatching { app.api.leaveRoom(roomId); app.repo.refreshAll() }
                        .onSuccess { nav.popBackStack("home", false) }
                        .onFailure { error = it.message }
                }
            },
        )
    }
}

/** A picture chosen for a group, cut to a centred square of at most 512 pixels and saved as JPEG. */
private fun groupPictureBytes(context: android.content.Context, uri: android.net.Uri): ByteArray {
    val resolver = context.contentResolver
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, bounds) }
    var sample = 1
    while (minOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= 512) sample *= 2
    val source = resolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it, null, android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }) }
        ?: throw IllegalStateException("Could not read that picture.")
    val side = minOf(source.width, source.height)
    val square = android.graphics.Bitmap.createBitmap(source, (source.width - side) / 2, (source.height - side) / 2, side, side)
    val scaled = if (side > 512) android.graphics.Bitmap.createScaledBitmap(square, 512, 512, true) else square
    return java.io.ByteArrayOutputStream().also { scaled.compress(android.graphics.Bitmap.CompressFormat.JPEG, 90, it) }.toByteArray()
}
