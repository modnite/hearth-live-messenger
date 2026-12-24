package org.hearth.messenger.ui.chat

import org.hearth.messenger.ui.back
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.ui.draw.clip
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.PersonRemove
import androidx.compose.material.icons.filled.VolumeOff
import androidx.compose.material3.Checkbox
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.data.Room
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.components.RoomAvatar
import org.hearth.messenger.ui.components.UserAvatar

/** Who is in a chat and what it is called. Groups can be renamed and left; a direct chat just shows the other person. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoomDetailsScreen(nav: NavHostController, roomId: String, embedded: Boolean = false) {
    val app = LocalContext.current.hearth
    val rooms by app.repo.rooms.collectAsState()
    val me by app.repo.me.collectAsState()
    val room: Room? = rooms.firstOrNull { it.id == roomId }
    val meId = me?.id ?: ""
    val scope = rememberCoroutineScope()
    var editing by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var addingPeople by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<org.hearth.messenger.data.User?>(null) }
    var memberActions by remember { mutableStateOf<org.hearth.messenger.data.User?>(null) }
    var muting by remember { mutableStateOf(false) }
    var notifying by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var pictureMenu by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val pickPicture = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            runCatching {
                val jpeg = withContext(kotlinx.coroutines.Dispatchers.IO) { groupPictureBytes(context, uri) }
                app.api.uploadRoomAvatar(roomId, jpeg, "image/jpeg")
                app.repo.refreshAll()
            }.onFailure { error = it.message ?: "Could not set that picture." }
        }
    }

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            navigationIcon = { if (!embedded) IconButton(onClick = { nav.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
            title = { Text(if (room?.isDm == true) (if (embedded) "Contact details" else "Contact") else (if (embedded) "Group details" else "Group"), fontWeight = FontWeight.SemiBold) },
            actions = { if (room != null && !room.isDm) IconButton(onClick = { editing = true }) { Icon(Icons.Filled.Edit, "Edit group") } },
            colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
        )
        if (room == null) return@Column
        LazyColumn(Modifier.fillMaxSize().widthIn(max = 720.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            item {
                Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    // Anyone in a group can change its picture: a tap offers a new one, or none.
                    Box(Modifier.then(if (!room.isDm) Modifier.clickable { pictureMenu = true } else Modifier)) {
                        RoomAvatar(room, meId, 112.dp, showStatus = false)
                        if (!room.isDm) Box(
                            Modifier.align(Alignment.BottomEnd).size(34.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary),
                            contentAlignment = Alignment.Center,
                        ) { Icon(Icons.Filled.PhotoCamera, "Change picture", Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onPrimary) }
                        DropdownMenu(expanded = pictureMenu, onDismissRequest = { pictureMenu = false }) {
                            DropdownMenuItem(text = { Text("Choose a picture") }, onClick = {
                                pictureMenu = false
                                pickPicture.launch(androidx.activity.result.PickVisualMediaRequest(androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly))
                            })
                            if (room.avatar != null) DropdownMenuItem(text = { Text("Remove the picture") }, onClick = {
                                pictureMenu = false
                                scope.launch { runCatching { app.api.deleteRoomAvatar(roomId); app.repo.refreshAll() }.onFailure { error = it.message } }
                            })
                        }
                    }
                    Spacer(Modifier.height(14.dp))
                    Text(room.title(meId), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                    val sub = if (room.isDm) room.other(meId)?.statusMessage.orEmpty() else room.topic
                    if (sub.isNotBlank()) Text(sub, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    if (!room.isDm) TextButton(onClick = { editing = true }) {
                        Icon(Icons.Filled.Edit, null, Modifier.size(18.dp)); Spacer(Modifier.size(6.dp)); Text("Rename group")
                    }
                    if (room.encrypted) {
                        Spacer(Modifier.height(12.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Filled.Lock, null, Modifier.padding(end = 6.dp), tint = MaterialTheme.colorScheme.primary)
                            Text("End-to-end encrypted", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                        }
                    }
                }
                HorizontalDivider()
                Row(
                    Modifier.fillMaxWidth().clickable { nav.navigate("media/$roomId") }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.PhotoLibrary, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text("Shared pictures, files and voice", Modifier.padding(start = 20.dp), style = MaterialTheme.typography.bodyLarge)
                }
                HorizontalDivider()
                val mutedUntil = room?.mutedUntil?.takeIf { it == -1L || it > System.currentTimeMillis() }
                if (mutedUntil != null) Row(
                    Modifier.fillMaxWidth()
                        .clickable { scope.launch { runCatching { app.repo.setMuted(roomId, null) }.onFailure { error = it.message } } }
                        .padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.VolumeOff, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    val label = if (mutedUntil == -1L) "Muted until you turn it off"
                    else "Muted until " + java.text.SimpleDateFormat("d MMM HH:mm", java.util.Locale.getDefault()).format(java.util.Date(mutedUntil))
                    Text("$label · Unmute", Modifier.padding(start = 20.dp), style = MaterialTheme.typography.bodyLarge)
                } else Row(
                    Modifier.fillMaxWidth().clickable { muting = true }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.VolumeOff, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text("Mute this chat", Modifier.padding(start = 20.dp), style = MaterialTheme.typography.bodyLarge)
                }
                HorizontalDivider()
                val level = room?.notifyLevel ?: "all"
                Row(
                    Modifier.fillMaxWidth().clickable { notifying = true }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.Notifications, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text("Notify me", modifier = Modifier.padding(start = 20.dp).weight(1f), style = MaterialTheme.typography.bodyLarge)
                    Text(
                        when (level) { "none" -> "Nothing"; "mentions" -> "Mentions"; else -> "All" },
                        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                HorizontalDivider()
                Text(
                    "${room.members.size} ${if (room.members.size == 1) "member" else "members"}",
                    style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
                )
                if (!room.isDm) Row(
                    Modifier.fillMaxWidth().clickable { addingPeople = true }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(44.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary), contentAlignment = Alignment.Center) {
                        Icon(Icons.Filled.PersonAdd, null, tint = MaterialTheme.colorScheme.onPrimary)
                    }
                    Text("Add people", Modifier.padding(start = 14.dp), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
                }
            }
            items(room.members, key = { it.id }) { member ->
                Row(
                    Modifier.fillMaxWidth()
                        .clickable(enabled = !room.isDm && member.id != meId && (room.createdBy == null || room.createdBy == meId)) { memberActions = member }
                        .padding(horizontal = 20.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    UserAvatar(member, 44.dp, showStatus = true)
                    Column(Modifier.padding(start = 14.dp).weight(1f)) {
                        Text(
                            member.displayName.ifBlank { member.username } + if (member.id == meId) " (you)" else "",
                            style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium,
                        )
                        val line = (if (member.id == room.createdBy) "Made this group" else "").ifBlank { member.statusMessage.ifBlank { if (member.isOnline) "online" else "" } }
                        if (line.isNotBlank()) Text(line, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    // The person who made the group (or anyone, in an older group with no recorded maker) can remove the others.
                    if (!room.isDm && member.id != meId && (room.createdBy == null || room.createdBy == meId)) {
                        IconButton(onClick = { removing = member }) { Icon(Icons.Filled.PersonRemove, "Remove ${member.displayName.ifBlank { member.username }}", tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                    }
                }
            }
            if (!room.isDm) item {
                Spacer(Modifier.height(16.dp))
                HorizontalDivider()
                Text(
                    "Leave group", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyLarge,
                    modifier = Modifier.fillMaxWidth().clickable { leaving = true }.padding(horizontal = 20.dp, vertical = 16.dp),
                )
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(horizontal = 20.dp)) }
                Spacer(Modifier.height(32.dp))
            }
        }
    }

    if (editing && room != null) {
        var name by remember { mutableStateOf(room.name) }
        var topic by remember { mutableStateOf(room.topic) }
        AlertDialog(
            onDismissRequest = { editing = false },
            title = { Text("Edit group") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Name") })
                    OutlinedTextField(topic, { topic = it }, label = { Text("Topic") }, maxLines = 3)
                }
            },
            confirmButton = {
                TextButton(enabled = name.isNotBlank(), onClick = {
                    editing = false
                    scope.launch { runCatching { app.api.renameRoom(roomId, name.trim(), topic.trim()); app.repo.refreshAll() }.onFailure { error = it.message } }
                }) { Text("Save") }
            },
            dismissButton = { TextButton(onClick = { editing = false }) { Text("Cancel") } },
        )
    }
    removing?.let { who ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Remove ${who.displayName.ifBlank { who.username }}?") },
            text = { Text("They stop receiving this group's messages. Someone can add them again.") },
            confirmButton = {
                TextButton(onClick = {
                    removing = null
                    scope.launch { runCatching { app.repo.removeMember(roomId, who.id) }.onFailure { error = it.message } }
                }) { Text("Remove", color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel") } },
        )
    }
    memberActions?.let { who ->
        AlertDialog(
            onDismissRequest = { memberActions = null },
            title = { Text(who.displayName.ifBlank { who.username }) },
            text = {
                Column {
                    TextButton(onClick = {
                        memberActions = null
                        scope.launch { runCatching { app.repo.setOwner(roomId, who.id) }.onFailure { error = it.message } }
                    }) { Text("Make owner") }
                    TextButton(onClick = { memberActions = null; removing = who }) { Text("Remove from group", color = MaterialTheme.colorScheme.error) }
                }
            },
            confirmButton = { TextButton(onClick = { memberActions = null }) { Text("Cancel") } },
        )
    }
    if (muting) {
        AlertDialog(
            onDismissRequest = { muting = false },
            title = { Text("Mute this chat") },
            text = {
                Column {
                    listOf(
                        "1 hour" to 60L * 60_000,
                        "8 hours" to 8L * 60 * 60_000,
                        "1 week" to 7L * 24 * 60 * 60_000,
                    ).forEach { (label, span) ->
                        TextButton(onClick = {
                            muting = false
                            scope.launch { runCatching { app.repo.setMuted(roomId, System.currentTimeMillis() + span) }.onFailure { error = it.message } }
                        }) { Text(label) }
                    }
                    TextButton(onClick = {
                        muting = false
                        scope.launch { runCatching { app.repo.setMuted(roomId, -1L) }.onFailure { error = it.message } }
                    }) { Text("Until I turn it off") }
                }
            },
            confirmButton = { TextButton(onClick = { muting = false }) { Text("Cancel") } },
        )
    }
    if (notifying) AlertDialog(
        onDismissRequest = { notifying = false },
        title = { Text("Notify me") },
        text = {
            Column {
                val level = room?.notifyLevel ?: "all"
                listOf(
                    "all" to "Every message",
                    "mentions" to "Only when someone names me",
                    "none" to "Nothing at all",
                ).forEach { (value, label) ->
                    TextButton(onClick = {
                        notifying = false
                        scope.launch { runCatching { app.repo.setNotifyLevel(roomId, value) }.onFailure { error = it.message } }
                    }) {
                        Text(label, fontWeight = if (level == value) FontWeight.Bold else FontWeight.Normal)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { notifying = false }) { Text("Cancel") } },
    )
    if (addingPeople && room != null) AddPeopleDialog(room, onDone = { addingPeople = false })
    if (leaving) AlertDialog(
        onDismissRequest = { leaving = false },
        title = { Text("Leave this group?") },
        text = { Text("You will stop receiving its messages. Someone has to add you again to come back.") },
        confirmButton = {
            TextButton(onClick = {
                leaving = false
                scope.launch {
                    runCatching { app.api.leaveRoom(roomId); app.repo.refreshAll() }
                        .onSuccess { nav.popBackStack("home", false) }
                        .onFailure { error = it.message }
                }
            }) { Text("Leave", color = MaterialTheme.colorScheme.error) }
        },
        dismissButton = { TextButton(onClick = { leaving = false }) { Text("Cancel") } },
    )
}

/** A picture chosen for a group, cut to a centred square of at most 512 pixels and saved as JPEG, so it is small and looks right as a circle. */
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


/**
 * Pick people to add to a group: everyone this phone knows who is not in it yet. The server has the last word (a person who blocked you, or
 * who is not your contact, is left out and the reason is shown). Anyone added can read what was said before, which the dialog says.
 */
@Composable
private fun AddPeopleDialog(room: Room, onDone: () -> Unit) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    val users by app.repo.users.collectAsState()
    val me by app.repo.me.collectAsState()
    val chosen = remember { androidx.compose.runtime.mutableStateListOf<String>() }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val inGroup = room.members.map { it.id }.toSet()
    val people = remember(users, me, room.members) { users.values.filter { it.id != me?.id && it.id !in inGroup }.sortedBy { it.displayName.lowercase() } }
    AlertDialog(
        onDismissRequest = { if (!busy) onDone() },
        title = { Text("Add people") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (people.isEmpty()) Text("Everyone you know is already in this group.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                for (u in people) {
                    Row(
                        Modifier.fillMaxWidth().clickable { if (u.id in chosen) chosen.remove(u.id) else chosen.add(u.id) }.padding(vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        UserAvatar(u, 40.dp, showStatus = false)
                        Column(Modifier.padding(start = 12.dp).weight(1f)) {
                            Text(u.displayName.ifBlank { u.username }, style = MaterialTheme.typography.bodyLarge)
                            Text(u.username, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        Checkbox(checked = u.id in chosen, onCheckedChange = { if (it) chosen.add(u.id) else chosen.remove(u.id) })
                    }
                }
                if (people.isNotEmpty()) Text(
                    "People you add can read the messages sent before they joined.",
                    style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 10.dp),
                )
                problem?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(top = 8.dp)) }
            }
        },
        confirmButton = {
            TextButton(enabled = chosen.isNotEmpty() && !busy, onClick = {
                busy = true; problem = null
                scope.launch {
                    runCatching { app.repo.addMembers(room.id, chosen.toList()) }
                        .onSuccess { r ->
                            if (r.skipped.isEmpty()) onDone()
                            else {
                                // Say who was left out, and why; the ones that went in are already in the group.
                                val names = users.mapValues { it.value.displayName.ifBlank { it.value.username } }
                                problem = (if (r.added.isNotEmpty()) "Added the others. " else "") + r.skipped.joinToString("\n") { "${names[it.id] ?: "Someone"}: ${it.reason}" }
                                chosen.clear()
                            }
                        }
                        .onFailure { problem = it.message ?: "Could not add them." }
                    busy = false
                }
            }) { Text(if (chosen.isEmpty()) "Add" else "Add ${chosen.size}") }
        },
        dismissButton = { TextButton(enabled = !busy, onClick = onDone) { Text("Close") } },
    )
}
