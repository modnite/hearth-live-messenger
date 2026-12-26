package org.hearth.messenger.ui.hearth.home

import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.GroupAdd
import androidx.compose.material.icons.filled.Menu
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.material3.Text
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.BuildConfig
import org.hearth.messenger.data.Room
import org.hearth.messenger.data.User
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.Fit
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.hearth.ShortHomeHeader
import org.hearth.messenger.ui.hearth.openChat
import org.hearth.messenger.ui.hearth.StatusChoices
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.buddyOf
import org.hearth.messenger.ui.hearth.chatItem
import org.hearth.messenger.ui.hearth.fitFor
import org.hearth.messenger.ui.hearth.isMuted
import org.hearth.messenger.ui.hearth.meHeader
import org.hearth.messenger.ui.hearth.requestsOf
import org.hearth.messenger.ui.hearth.settings.SettingsHomeView
import org.hearth.messenger.ui.hearth.settings.SettingsProfile
import org.hearth.messenger.ui.hearth.sortedChats

private val Tabs = listOf("Chats", "Contacts", "Settings")

/**
 * The Hearth home: Chats, Contacts and Settings over Hearth Live Messenger's live data.
 * Phone: one screen with tabs at the bottom. Phone on its side: one screen, one-row header with the tabs in it.
 * From 840 dp (tablets, DeX windows): the list and the open chat side by side.
 */
@Composable
fun HearthHome(nav: NavHostController) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    val clipboard = LocalClipboardManager.current
    val server = app.store.server

    val me by app.repo.me.collectAsState()
    val rooms by app.repo.rooms.collectAsState()
    val users by app.repo.users.collectAsState()
    val contacts by app.repo.contacts.collectAsState()
    val blockedUsers by app.repo.blocked.collectAsState()
    val typing by app.repo.typing.collectAsState()
    val sending by app.repo.sending.collectAsState()
    val calls by app.repo.calls.collectAsState()
    val selected by app.selectedRoom.collectAsState()
    val meId = me?.id ?: ""

    var tab by rememberSaveable { mutableIntStateOf(0) }
    var showDetails by rememberSaveable { mutableStateOf(true) }
    var query by rememberSaveable { mutableStateOf("") }
    var showArchived by rememberSaveable { mutableStateOf(false) }
    // Leaving the app takes two Backs (or swipes) in a row, within two seconds (che, Dec 20). No toast: no explainer text anywhere.
    // Declared before the screen's other Back handlers, so closing the archive, a search or a sheet still comes first.
    var lastBack by remember { mutableStateOf(0L) }
    val activity = LocalContext.current as? android.app.Activity
    androidx.activity.compose.BackHandler(enabled = true) {
        val t = android.os.SystemClock.uptimeMillis()
        if (t - lastBack < 2000) activity?.moveTaskToBack(true) else lastBack = t
    }
    androidx.activity.compose.BackHandler(enabled = showArchived && tab == 0) { showArchived = false }
    var friendCode by remember { mutableStateOf<String?>(null) }
    var menuRoom by remember { mutableStateOf<Room?>(null) }
    var menuUser by remember { mutableStateOf<User?>(null) }
    var statusMenu by remember { mutableStateOf(false) }
    var finding by remember { mutableStateOf(false) }
    var editMessage by remember { mutableStateOf<String?>(null) }
    var confirmRemove by remember { mutableStateOf<User?>(null) }
    var confirmSignOut by remember { mutableStateOf(false) }
    var mainMenu by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf<org.hearth.messenger.data.Room?>(null) }

    LaunchedEffect(Unit) {
        if (app.prefs.doodles.value && app.prefs.wallpaper.value != org.hearth.messenger.ui.chat.Wallpapers.PHOTO)
            kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { org.hearth.messenger.ui.chat.DoodleSheet.warm(app) }
    }
    LaunchedEffect(tab) { if (tab == 1) runCatching { app.repo.refreshBlocked() } }
    LaunchedEffect(tab) { if (tab == 1 && friendCode == null) runCatching { app.api.friendCode() }.onSuccess { friendCode = it.display } }

    val header = meHeader(me, server)
    val connected by app.repo.connected.collectAsState()
    var wasConnected by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(connected) { if (connected) wasConnected = true }
    val syncState by app.backup.sync.now.collectAsState()
    val matching = remember(rooms, query, meId) {
        val q = query.trim()
        if (q.isEmpty()) rooms else rooms.filter { it.title(meId).contains(q, true) || (it.lastMessage?.body?.contains(q, true) == true) }
    }
    val shownRooms = remember(matching, showArchived) { sortedChats(matching.filter { it.archived == showArchived }) }
    val archivedCount = remember(matching) { matching.count { it.archived } }
    val items = shownRooms.map { r ->
        chatItem(
            r, meId, users, typing[r.id].orEmpty(), calls.containsKey(r.id), server,
            mimeOf = { a -> if (a.encrypted != 0) app.e2ee.mimeOf(a.envelope) ?: a.mime else a.mime },
            textOf = { app.repo.textOf(r.id, it) },
            sending = sending[r.id].orEmpty(),
        )
    }
    val dmTyping = remember(rooms, typing, meId) {
        rooms.filter { it.isDm }.mapNotNull { r -> r.other(meId)?.id?.takeIf { typing[r.id]?.contains(it) == true } }.toSet()
    }
    val dmSending = remember(rooms, sending, meId) {
        rooms.filter { it.isDm }.mapNotNull { r -> r.other(meId)?.id?.let { id -> sending[r.id]?.get(id)?.let { id to it } } }.toMap()
    }
    val buddies = contacts.contacts.mapNotNull { users[it] }
        .filter { query.isBlank() || it.displayName.contains(query, true) || it.username.contains(query, true) }
        .sortedBy { it.displayName.ifBlank { it.username }.lowercase() }
        .map { buddyOf(it, it.id in dmTyping).copy(sending = dmSending[it.id]) }

    fun openRoom(id: String, @Suppress("UNUSED_PARAMETER") wide: Boolean) { nav.openChat(id) }
    fun openDm(userId: String, wide: Boolean) = scope.launch { runCatching { app.repo.openDm(userId) }.onSuccess { openRoom(it.id, wide) } }

    @Composable
    fun SettingsTab(compact: Boolean) {
        SettingsHomeView(
                    profile = SettingsProfile(header.name, "@" + (me?.username ?: ""), header.statusWord, me?.isOnline == true, header.picture),
                    sendCrashReports = app.prefs.crashReports.collectAsState().value, version = BuildConfig.VERSION_NAME,
                    onEditProfile = { nav.navigate("profile") }, onStatus = { statusMenu = true },
                    onNotifications = { nav.navigate("settings/notifications") }, onAppearance = { nav.navigate("settings/appearance") },
                    onChatsAndCalls = { nav.navigate("settings/chats") }, onGifs = { nav.navigate("settings/online") },
                    onAccount = { nav.navigate("settings/account") }, onTwoStep = { nav.navigate("settings/twostep") }, onBackup = { nav.navigate("settings/backup") },
                    onAbout = { nav.navigate("settings/about") }, onSendCrashReports = { app.prefs.setCrashReports(it) },
                    onSignOut = { confirmSignOut = true }, onTab = { tab = it }, tabs = Tabs, compact = compact,
                )
    }

    @Composable
    fun ListPane(fit: Fit, modifier: Modifier) {
        val wide = false
        val hint = if (tab == 1) "Search contacts" else "Search chats and messages"
        Column(modifier.background(H.Surface)) {
            if (tab == 2 && fit != Fit.PhoneLandscape) {
                SettingsTab(false)
                return@Column
            }
            if (fit == Fit.PhoneLandscape) ShortHomeHeader(
                header, query, { query = it; if (tab == 2) tab = 0 }, hint, Tabs, tab, { tab = it },
                onStatus = { statusMenu = true }, onPicture = { nav.navigate("profile") },
                onNewChat = when (tab) { 0 -> ({ nav.navigate("newchat") }); 1 -> ({ finding = true }); else -> null },
                onEditProfile = if (tab == 2) ({ nav.navigate("profile") }) else null,
            ) else SkyHeader(header, query, { query = it }, hint, onStatus = { statusMenu = true }, onMessage = { editMessage = me?.statusMessage ?: "" }, onPicture = { nav.navigate("profile") },
                tabs = { org.hearth.messenger.ui.hearth.HeaderTabs(Tabs, tab, { tab = it }) },
                actions = {
                    org.hearth.messenger.ui.hearth.HearthIconButton({ finding = true }) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.PersonAdd, "Add a contact", tint = H.Section, modifier = Modifier.size(22.dp)) }
                    org.hearth.messenger.ui.hearth.HearthIconButton({ nav.navigate("newgroup") }) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.GroupAdd, "New group", tint = H.Section, modifier = Modifier.size(22.dp)) }
                    org.hearth.messenger.ui.hearth.HearthIconButton({ mainMenu = true }) { androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.Menu, "Menu", tint = H.Section, modifier = Modifier.size(20.dp)) }
                },
            )
            if (tab == 0 && showArchived) Box(Modifier.fillMaxWidth().background(H.bar)) { TitleBar("Archived", onBack = { showArchived = false }, modifier = Modifier.consumeWindowInsets(androidx.compose.foundation.layout.WindowInsets.statusBars).padding(start = org.hearth.messenger.ui.hearth.sideEdges().first, end = org.hearth.messenger.ui.hearth.sideEdges().second)) }
            val (e0, e1) = org.hearth.messenger.ui.hearth.sideEdges()
            Box(Modifier.weight(1f).fillMaxWidth().then(if (tab == 0) Modifier else Modifier.padding(start = e0, end = e1))) {
                if (tab == 2) SettingsTab(true)
                else if (tab == 0) ChatsList(
                    items, if (showArchived) 0 else archivedCount,
                    onOpen = { openRoom(it.id, wide) }, onMenu = { item -> menuRoom = rooms.firstOrNull { it.id == item.id } },
                    onArchived = { showArchived = true }, onNewChat = { nav.navigate("newchat") },
                    showNewChat = fit != Fit.PhoneLandscape, selected = if (wide) selected else null,
                ) else ContactsList(
                    buddies, requestsOf(contacts.incoming, contacts.outgoing), friendCode, null,
                    onOpen = { openDm(it.id, wide) }, onMenu = { b -> menuUser = users[b.id] },
                    onAccept = { r -> scope.launch { runCatching { app.repo.acceptContact(r.id) } } },
                    onIgnore = { r -> scope.launch { runCatching { app.repo.removeContact(r.id) } } },
                    onCancel = { r -> scope.launch { runCatching { app.repo.removeContact(r.id) } } },
                    onCopyCode = { friendCode?.let { clipboard.setText(AnnotatedString(it)) } },
                    onNewCode = { scope.launch { runCatching { app.api.newFriendCode() }.onSuccess { friendCode = it.display } } },
                    blocked = blockedUsers.map { buddyOf(it) }, onUnblock = { b -> scope.launch { runCatching { app.repo.unblock(b.id) } } },
                )
            }
        }
    }

    // Keyboard (DeX, desktop windows, keyboard covers): Esc closes the open chat, Ctrl+N starts a chat,
    // Ctrl+1/2/3 switch tabs, Ctrl+I shows or hides the details pane.
    val keys = remember { androidx.compose.ui.focus.FocusRequester() }
    LaunchedEffect(Unit) { runCatching { keys.requestFocus() } }
    BoxWithConstraints(Modifier.fillMaxSize().focusRequester(keys).focusable().onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
        when {
            e.key == Key.Escape && selected != null -> { app.selectedRoom.value = null; true }
            e.isCtrlPressed && e.key == Key.N -> { nav.navigate("newchat"); true }
            e.isCtrlPressed && e.key == Key.One -> { tab = 0; true }
            e.isCtrlPressed && e.key == Key.Two -> { tab = 1; true }
            e.isCtrlPressed && e.key == Key.Three -> { tab = 2; true }
            else -> false
        }
    }) {
        val fit = fitFor(maxWidth, maxHeight)
        Column(Modifier.fillMaxSize().background(H.Surface)) {
            ListPane(fit, Modifier.weight(1f).fillMaxWidth())
            val line = homeLine(connected, wasConnected, syncState, server)
            // Held sideways there is little height, so there the line shows only when it is not simply connected.
            if (fit != Fit.PhoneLandscape || line.square != org.hearth.messenger.ui.hearth.Presence.Online) HomeStatusLine(
                line,
                onTap = { app.repo.realtime.nudge() }, onAgain = { app.backup.sync.restoreAgain() },
            )
        }
    }

    menuRoom?.let { r ->
        val muted = isMuted(r)
        HearthMenu(r.title(meId), listOfNotNull(
            MenuItem("Open") { openRoom(r.id, false) },
            MenuItem(if (muted) "Unmute" else "Mute") { scope.launch { runCatching { app.repo.setMuted(r.id, if (muted) null else -1L) } } },
            MenuItem(if (r.archived) "Move out of the archive" else "Archive") { scope.launch { runCatching { app.repo.archive(r.id, !r.archived) } } },
            MenuItem("Details") { nav.navigate("room/${r.id}") },
            if (r.isDm) MenuItem("Delete chat", danger = true) { confirmDelete = r } else MenuItem("Leave group", danger = true) { confirmDelete = r },
        ), onDismiss = { menuRoom = null })
    }
    confirmDelete?.let { r ->
        HearthDialog(
            if (r.isDm) "Delete chat?" else "Leave group?", if (r.isDm) "Delete" else "Leave", danger = true,
            onConfirm = { scope.launch { runCatching { if (r.isDm) app.repo.deleteChat(r.id) else app.repo.leaveGroup(r.id) } } }, onDismiss = { confirmDelete = null },
        )
    }
    menuUser?.let { u ->
        HearthMenu(u.displayName.ifBlank { u.username }, listOf(
            MenuItem("Send a message") { openDm(u.id, false) },
            MenuItem("Remove from contacts", danger = true) { confirmRemove = u },
            MenuItem("Block", danger = true) { scope.launch { runCatching { app.repo.block(u.id) } } },
        ), onDismiss = { menuUser = null })
    }
    confirmRemove?.let { u ->
        HearthDialog(
            "Remove ${u.displayName.ifBlank { u.username }}?", "Remove", danger = true,
            onConfirm = { scope.launch { runCatching { app.repo.removeContact(u.id) } } }, onDismiss = { confirmRemove = null },
        )
    }
    if (confirmSignOut) HearthDialog(
        "Sign out?", "Sign out", danger = true,
        onConfirm = { org.hearth.messenger.notify.ReceiverService.stop(app); app.notifier.cancelAll(); app.repo.signOut() },
        onDismiss = { confirmSignOut = false },
    )
    // The menu beside the search bar: the same as the desktop app's, less what the buttons beside it already do.
    if (mainMenu) HearthMenu(null, listOf(
        MenuItem("Appearance") { nav.navigate("settings/appearance") },
        MenuItem("About") { nav.navigate("settings/about") },
        MenuItem("Sign out", danger = true) { confirmSignOut = true },
    ), onDismiss = { mainMenu = false })
    if (finding) FindDialog(onDismiss = { finding = false })
    if (statusMenu) HearthMenu(null, StatusChoices.map { (key, word) ->
        MenuItem(word, checked = me?.status == key) { app.repo.setMyStatus(key, me?.statusMessage ?: "") }
    }, onDismiss = { statusMenu = false })
    editMessage?.let { text ->
        HearthDialog(
            "Personal message", "Save",
            onConfirm = { scope.launch { runCatching { app.repo.updateProfile(null, text.trim()) } } },
            onDismiss = { editMessage = null },
        ) { HearthField(text, { editMessage = it.take(160) }, "What's on your mind?") }
    }
}
