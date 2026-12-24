package org.hearth.messenger.ui.hearth.home

import org.hearth.messenger.ui.hearth.openChat
import org.hearth.messenger.ui.back
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.data.LookupResult
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.chat.NewChatView
import org.hearth.messenger.ui.hearth.chat.NewGroupDraft
import org.hearth.messenger.ui.hearth.chat.PickContact
import org.hearth.messenger.ui.hearth.chat.PersonRow

/**
 * New chat and new group in one screen: tick one person to chat, two or more to make a group.
 * Not a contact yet: find them by username or friend code.
 */
@Composable
fun HearthNewChat(nav: NavHostController) {
    val app = LocalContext.current.hearth
    val users by app.repo.users.collectAsState()
    val me by app.repo.me.collectAsState()
    val scope = rememberCoroutineScope()
    val chosen = remember { mutableStateListOf<String>() }
    var search by remember { mutableStateOf("") }
    var draft by remember { mutableStateOf(NewGroupDraft("", "", false)) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var finding by remember { mutableStateOf(false) }

    val people = remember(users, me, search) {
        users.values.filter { it.id != me?.id }
            .filter { search.isBlank() || it.displayName.contains(search, true) || it.username.contains(search, true) }
            .sortedBy { it.displayName.lowercase() }
    }
    val server = app.store.server
    val contacts = people.map { u ->
        PickContact(u.id, u.displayName.ifBlank { u.username }, u.statusMessage.ifBlank { statusWord(u.status) }, pictureOf(u, server), u.isOnline, u.id in chosen)
    }
    val group = chosen.size >= 2
    val (startEdge, endEdge) = sideEdges()

    fun create() {
        if (busy || chosen.isEmpty()) return
        busy = true; error = null
        scope.launch {
            if (group) {
                runCatching { app.api.createRoom(draft.name.trim(), chosen.toList(), draft.topic.trim()).also { app.repo.refreshAll() } }
                    .onSuccess { room -> nav.back(); nav.openChat(room.id) }
                    .onFailure { error = it.message }
            } else {
                runCatching { app.repo.openDm(chosen.first()) }
                    .onSuccess { room -> nav.back(); nav.openChat(room.id) }
                    .onFailure { error = it.message }
            }
            busy = false
        }
    }

    Box(Modifier.fillMaxSize().background(H.Surface)) {
        NewChatView(
            contacts, search, draft,
            onBack = { nav.back() }, onSearch = { search = it },
            onToggle = { c -> if (c.id in chosen) chosen.remove(c.id) else chosen.add(c.id) },
            onDraft = { draft = it }, onFindByUsername = { finding = true }, onFriendCode = { finding = true },
            onCreate = ::create, modifier = Modifier.imePadding().padding(start = startEdge, end = endEdge),
            title = if (group) "New group" else "New chat",
            createLabel = if (group) "Create group" else "Start chat",
            createEnabled = !busy && chosen.isNotEmpty() && (!group || draft.name.isNotBlank()),
            showGroup = group, showEncrypted = false, error = error,
        )
        if (finding) FindDialog(onDismiss = { finding = false })
    }
}

/** Look someone up by exact username or friend code and send them a request. */
@Composable
internal fun FindDialog(onDismiss: () -> Unit) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<LookupResult?>(null) }
    var searched by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val server = app.store.server
    fun find() {
        if (query.isBlank() || busy) return
        busy = true
        scope.launch {
            runCatching { app.api.lookup(query.trim()) }
                .onSuccess { found = it; searched = true; note = null }
                .onFailure { note = it.message }
            busy = false
        }
    }
    HearthDialog("Find someone", "Done", onConfirm = { }, onDismiss = onDismiss) {
        Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) {
            val user = found?.user
            if (user != null) {
                PersonRow(user.displayName.ifBlank { user.username }, user.username, pictureOf(user, server), user.isOnline) {
                    when (found?.relation) {
                        "self" -> Text("That is you", style = H.small)
                        "contact" -> Text("Already added", style = H.small)
                        "outgoing" -> Text("Request sent", style = H.small)
                        "incoming" -> PillButton("Accept", ButtonKind.Primary) { scope.launch { runCatching { app.repo.acceptContact(user.id) }.onSuccess { note = "Added."; found = null } } }
                        else -> PillButton("Add", ButtonKind.Primary) {
                            scope.launch {
                                runCatching { app.repo.addContact(user.username) }
                                    .onSuccess { note = "Request sent."; found = null; query = "" }
                                    .onFailure { note = it.message }
                            }
                        }
                    }
                }
            } else {
                val message = note ?: if (searched) "No one found with that username or code." else null
                if (message != null) Text(message, style = H.body)
            }
            HearthField(
                query, { query = it; found = null; searched = false; note = null }, "Username or friend code",
                keyboard = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions(onSearch = { find() }),
            )
            PillButton("Find", ButtonKind.Primary, enabled = query.isNotBlank() && !busy) { find() }
        }
    }
}
