package org.hearth.messenger.data

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.OkHttpClient

/** Someone is calling this phone and nobody has answered yet. */
data class Ring(val roomId: String, val fromUserId: String, val fromName: String, val startedAt: Long)

/**
 * The one place the app's state lives: who I am, my chats, the messages in them, who is online, typing, calling. The screens only
 * read these flows and call the functions; the server's live frames and the REST calls both end up here.
 */
class Repository(
    private val context: Context,
    val store: SessionStore,
    val api: Api,
    val realtime: Realtime,
    val client: OkHttpClient,
    private val scope: CoroutineScope,
    val e2ee: E2ee,
) {
    private val _me = MutableStateFlow<User?>(null)
    val me: StateFlow<User?> = _me.asStateFlow()
    /** Sets my status. Presence frames about me are mostly ignored below, so my own header is updated here. */
    fun setMyStatus(status: String, message: String) {
        realtime.setStatus(status, message)
        _me.update { it?.copy(status = status, statusMessage = message) }
    }


    private val _rooms = MutableStateFlow<List<Room>>(emptyList())
    val rooms: StateFlow<List<Room>> = _rooms.asStateFlow()

    private val _users = MutableStateFlow<Map<String, User>>(emptyMap())
    val users: StateFlow<Map<String, User>> = _users.asStateFlow()

    private val _contacts = MutableStateFlow(ContactsResponse())
    val contacts: StateFlow<ContactsResponse> = _contacts.asStateFlow()

    private val _typing = MutableStateFlow<Map<String, Set<String>>>(emptyMap())
    val typing: StateFlow<Map<String, Set<String>>> = _typing.asStateFlow()
    private val _sending = MutableStateFlow<Map<String, Map<String, String>>>(emptyMap())
    /** Who is sending or recording something in each chat, and what (see [doing]). */
    val sending: StateFlow<Map<String, Map<String, String>>> = _sending.asStateFlow()

    private val _calls = MutableStateFlow<Map<String, ActiveCall>>(emptyMap())
    val calls: StateFlow<Map<String, ActiveCall>> = _calls.asStateFlow()

    /** I just left [roomId]'s call: take me out of it here at once, instead of showing it until the server's next update arrives. */
    fun forgetMeInCall(roomId: String) {
        val me = _me.value?.id ?: return
        _calls.update { all ->
            val c = all[roomId] ?: return@update all
            val rest = c.participants.filter { it != me }
            if (rest.isEmpty()) all - roomId else all + (roomId to c.copy(participants = rest))
        }
    }

    private val _ring = MutableStateFlow<Ring?>(null)
    val ring: StateFlow<Ring?> = _ring.asStateFlow()

    private val _nudges = kotlinx.coroutines.flow.MutableSharedFlow<Pair<String, String>>(extraBufferCapacity = 8)

    /** Someone nudged a chat (room id, who): the open chat shakes. */
    val nudges: kotlinx.coroutines.flow.SharedFlow<Pair<String, String>> = _nudges

    private val _alarm = MutableStateFlow<String?>(null)
    /** What the full-screen alarm says, while it shows (see ui/hearth/Alarm.kt). */
    val alarm: StateFlow<String?> = _alarm.asStateFlow()
    fun closeAlarm() { _alarm.value = null }

    /** The account's sticker picker changed on the server (another device, or this one): its new revision. */
    private val _stickerChanges = kotlinx.coroutines.flow.MutableSharedFlow<Long>(extraBufferCapacity = 4)
    val stickerChanges: kotlinx.coroutines.flow.SharedFlow<Long> = _stickerChanges

    private val _nudgeNotes = MutableStateFlow<Map<String, List<NudgeNote>>>(emptyMap())
    /** The nudge lines of each chat ("B sent a nudge ×17", see [NudgeNotes]). Kept while the app lives; a nudge is never a message. */
    val nudgeNotes: StateFlow<Map<String, List<NudgeNote>>> = _nudgeNotes.asStateFlow()

    fun noteNudge(room: String, userId: String, count: Int = 1) {
        val name = if (userId == _me.value?.id) "You" else users.value[userId]?.displayName ?: "Someone"
        val now = System.currentTimeMillis()
        _nudgeNotes.update { all -> all + (room to NudgeNotes.add(all[room] ?: emptyList(), userId, name, now, { "nudge-" + System.nanoTime() }, count)) }
    }

    /** Say in the chat, as its newest line, who else has voice notes off. False when nobody has. */
    fun sayVoiceNotesOff(room: Room): Boolean {
        val text = VoiceNotes.offLine(room.members.filter { it.id != _me.value?.id }.map { users.value[it.id] ?: it }) ?: return false
        val line = NudgeNote("voice-" + System.nanoTime(), "", text, System.currentTimeMillis(), 1)
        // Said again, the line moves down instead of piling up.
        _nudgeNotes.update { all -> all + (room.id to listOf(line) + all[room.id].orEmpty().filter { it.text != text }) }
        return true
    }

    private val _loaded = MutableStateFlow(false)
    /** True once the first list of chats has arrived (so the UI can tell "loading" from "empty"). */
    val loaded: StateFlow<Boolean> = _loaded.asStateFlow()

    private val _signedIn = MutableStateFlow(store.signedIn)
    val signedIn: StateFlow<Boolean> = _signedIn.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    val connected get() = realtime.connected

    /** The chat the person is looking at right now: its messages are read as they arrive and it does not notify. */
    @Volatile var viewingRoom: String? = null
        private set
    @Volatile var appVisible = false

    private val heldFlows = HashMap<String, MutableStateFlow<Held>>()
    private val typingJobs = HashMap<String, Job>()
    private val sendingJobs = HashMap<String, Job>()
    /** What this phone is sending or recording, told to the others in the chat. */
    val onItsWay = OnItsWay(scope) { roomId, what -> realtime.sending(roomId, what) }

    /** What is held of a chat: the part on screen, and the newest messages. */
    fun heldFlow(roomId: String): StateFlow<Held> = flowFor(roomId).asStateFlow()

    private fun flowFor(roomId: String) = synchronized(heldFlows) { heldFlows.getOrPut(roomId) { MutableStateFlow(Held()) } }

    /** Moves to a mirror when the server stops answering, and back when the main server is serving again. */
    private val failover = Failover(store, client, scope) {
        realtime.stop()
        realtime.start()
        refreshAll()
    }

    init {
        scope.launch { realtime.frames.collect { runCatching { handle(it) } } }
        scope.launch { watchIdle() }
        if (store.signedIn) {
            scope.launch { restore() }
        }
    }

    // ------------------------------------------------------------------ sign in / out
    private suspend fun restore() {
        try {
            val user = api.me()
            _me.value = user
            store.userId = user.id
            start()
        } catch (e: ApiException) {
            if (e.status == 401) signedOut(SESSION_ENDED) else start() // offline: carry on with what the cookie allows
        }
    }

    suspend fun signIn(server: String, username: String, password: String, code: String? = null) {
        store.server = server
        val user = api.login(username.trim(), password, code)
        afterSignIn(user)
    }

    suspend fun register(server: String, invite: String, username: String, displayName: String, password: String) {
        store.server = server
        val user = api.register(invite.trim(), username.trim(), displayName.trim(), password)
        afterSignIn(user)
    }

    private fun afterSignIn(user: User) {
        _me.value = user
        store.userId = user.id
        _signedIn.value = true
        scope.launch { start() }
    }

    private suspend fun start() {
        _signedIn.value = true
        realtime.start()
        failover.start()
        refreshAll()
    }

    suspend fun refreshAll() {
        runCatching { e2ee.init() }
        runCatching {
            val before = _rooms.value.associate { it.id to it.lastMessage?.id }
            val rooms = api.rooms()
            _rooms.update { now -> sorted(rooms.map { fresh -> keepNews(fresh, now.firstOrNull { it.id == fresh.id }, before[fresh.id]) }) }
            absorbUsers(rooms.flatMap { it.members })
            _loaded.value = true
        }.onFailure { if (_rooms.value.isEmpty()) _loaded.value = true }
        refreshPeople()
    }

    /** A message that came in live while the list was on its way is not in it yet: it stays the chat's newest. [before] was the newest when the list was asked for. */
    private fun keepNews(fresh: Room, mine: Room?, before: String?): Room {
        val last = mine?.lastMessage ?: return fresh
        if (last.id == before || last.createdAt <= (fresh.lastMessage?.createdAt ?: 0)) return fresh
        return fresh.copy(lastMessage = last, unread = mine.unread)
    }

    suspend fun refreshPeople() {
        runCatching {
            val users = api.users()
            _users.update { current -> current + users.associateBy { it.id } }
            _contacts.value = api.contacts()
        }
    }

    fun signOut() {
        scope.launch {
            runCatching { api.logout() }
            signedOut()
        }
    }

    /** Why the app went back to the sign-in screen without being asked to (the server ended the session); shown there only (che, Dec 20). */
    val signInNotice = MutableStateFlow<String?>(null)

    private fun signedOut(notice: String? = null) {
        signInNotice.value = notice
        failover.stop()
        realtime.stop()
        e2ee.clear()
        store.signOut()
        (client.cookieJar as? PersistentCookieJar)?.clear()
        _me.value = null
        _rooms.value = emptyList()
        _users.value = emptyMap()
        _calls.value = emptyMap()
        _ring.value = null
        _loaded.value = false
        synchronized(heldFlows) { heldFlows.clear() }
        _signedIn.value = false
    }

    // ------------------------------------------------------------------ chats
    private fun sorted(rooms: List<Room>) = rooms.sortedByDescending { it.lastMessage?.createdAt ?: it.createdAt }

    private fun absorbUsers(list: List<User>) {
        if (list.isEmpty()) return
        _users.update { it + list.associateBy { u -> u.id } }
    }

    fun room(id: String): Room? = _rooms.value.firstOrNull { it.id == id }

    fun title(room: Room): String = room.title(_me.value?.id ?: "")

    fun userName(id: String): String = _users.value[id]?.displayName?.ifBlank { null } ?: "Someone"

    suspend fun openDm(userId: String): Room {
        val room = api.openDm(userId)
        upsertRoom(room)
        return room
    }

    suspend fun createGroup(name: String, members: List<String>): Room {
        val room = api.createRoom(name, members)
        upsertRoom(room)
        return room
    }

    /** Add people to a group; returns what the server did, so the screen can say who was left out and why. */
    suspend fun addMembers(roomId: String, userIds: List<String>): org.hearth.messenger.data.AddMembersResponse {
        val result = api.addMembers(roomId, userIds)
        upsertRoom(result.room)
        return result
    }

    suspend fun removeMember(roomId: String, userId: String) { upsertRoom(api.removeMember(roomId, userId)) }

    /** Mute push and sound for this chat until [until], or unmute with null. */
    suspend fun setMuted(roomId: String, until: Long?) { upsertRoom(api.setMuted(roomId, until)) }

    /** Choose how much of this chat reaches me: all, mentions, none. */
    suspend fun setNotifyLevel(roomId: String, level: String) { upsertRoom(api.setNotifyLevel(roomId, level)) }

    /** Hand a group to another member; only its maker may. */
    suspend fun setOwner(roomId: String, userId: String) { upsertRoom(api.setOwner(roomId, userId)) }

    private fun upsertRoom(room: Room) {
        absorbUsers(room.members)
        _rooms.update { list ->
            val index = list.indexOfFirst { it.id == room.id }
            val merged = if (index >= 0) list.toMutableList().also { it[index] = room } else list + room
            sorted(merged)
        }
    }

    /** The person opened a chat: load it, mark it read, and keep marking as messages arrive while it is open. */
    fun enterRoom(roomId: String) {
        viewingRoom = roomId
        scope.launch {
            // Also when it was open before: what came while the live connection was down is not in it.
            loadLatest(roomId)
            markRead(roomId)
        }
    }

    /** Chats on a screen now, counted because one can show in two windows. Unlike [viewingRoom], a chat in a window that was put away is not here. */
    private val onScreen = java.util.concurrent.ConcurrentHashMap<String, Int>()
    fun isOnScreen(roomId: String) = onScreen.containsKey(roomId)
    fun shown(roomId: String) {
        onScreen.merge(roomId, 1, Int::plus)
        markRead(roomId)
    }
    fun hidden(roomId: String) {
        onScreen.computeIfPresent(roomId) { _, n -> if (n > 1) n - 1 else null }
    }

    fun leaveRoomView(roomId: String) {
        if (viewingRoom == roomId) viewingRoom = null
        // Not at once: coming back from the chat's details or a picture finds it where it was.
        scope.launch {
            delay(PUT_AWAY_MS)
            if (!isOpen(roomId)) flowFor(roomId).update { it.closed() }
        }
    }

    private fun isOpen(roomId: String) = viewingRoom == roomId || isOnScreen(roomId)

    private val lookingFor = HashSet<String>()

    /**
     * A notification, which has a connection of its own, told of a message sent at [at]. When the live connection doesn't bring it, that one is
     * most likely dead without knowing it (the phone slept): fetch the message and connect again. Called from any thread.
     */
    fun expectMessage(roomId: String, at: Long) {
        scope.launch {
            if (!lookingFor.add(roomId)) return@launch
            try {
                if (connected.value) delay(NEWS_GRACE_MS)
                if (hasMessageFrom(roomId, at)) return@launch
                if (connected.value) realtime.renew() else realtime.nudge()
                loadLatest(roomId)
                markReadIfViewing(roomId)
            } finally {
                lookingFor.remove(roomId)
            }
        }
    }

    private fun hasMessageFrom(roomId: String, at: Long): Boolean {
        val newest = maxOf(flowFor(roomId).value.newest.lastOrNull()?.createdAt ?: 0, room(roomId)?.lastMessage?.createdAt ?: 0)
        return newest >= at - SAME_MOMENT_MS
    }

    private suspend fun loadLatest(roomId: String) {
        runCatching { api.messages(roomId) }
            .onSuccess { list ->
                absorbUsers(list.mapNotNull { it.user })
                flowFor(roomId).update { it.withNewest(list, more = list.size >= Held.CHUNK, onScreen = isOpen(roomId)) }
            }
            .onFailure { _error.value = it.message; android.util.Log.w("Repo", "history failed for $roomId", it) }
    }

    /** One page older than what is on screen. The newest ones on screen go when there are too many. */
    suspend fun loadOlder(roomId: String) {
        val flow = flowFor(roomId)
        val held = flow.value
        val oldest = held.shown.firstOrNull()?.createdAt ?: return
        if (held.fromStart) return
        runCatching {
            // times can collide, so the oldest millisecond is asked for again, unless it fills a whole page
            var page = api.messagePage(roomId, "before=${oldest + 1}")
            if (page.messages.size > Held.CHUNK && page.messages.all { it.createdAt >= oldest }) page = api.messagePage(roomId, "before=$oldest")
            page
        }.onSuccess { page ->
            absorbUsers(page.messages.mapNotNull { it.user })
            // unless the reader went elsewhere meanwhile
            flow.update { if (it.shown.firstOrNull()?.createdAt == oldest) it.withOlder(page.messages, page.older ?: (page.messages.size > Held.CHUNK)) else it }
        }
    }

    /** One page newer than what is on screen, when the reader comes back down from the past. */
    suspend fun loadNewer(roomId: String) {
        val flow = flowFor(roomId)
        val newest = flow.value.takeIf { it.inPast }?.shown?.lastOrNull()?.createdAt ?: return
        runCatching {
            var page = api.messagePage(roomId, "after=${newest - 1}")
            if (page.newer == true && page.messages.all { it.createdAt <= newest }) page = api.messagePage(roomId, "after=$newest")
            page
        }.onSuccess { page ->
            absorbUsers(page.messages.mapNotNull { it.user })
            flow.update {
                if (!it.inPast || it.shown.lastOrNull()?.createdAt != newest) it
                // an older server can't read forwards: on to the newest messages
                else if (page.newer == null) it.toNewest()
                else it.withNewer(page.messages, page.newer)
            }
        }
    }

    /** Back to the newest messages, which are held all along. */
    fun toNewest(roomId: String) = flowFor(roomId).update { it.toNewest() }

    /** The reader is at the newest message: what piled up above goes. */
    fun trim(roomId: String) = flowFor(roomId).update { it.trimmed(Held.KEEP) }

    /** Brings the part of the chat around a message on screen. Returns whether it is there now. */
    suspend fun goTo(roomId: String, id: String): Boolean {
        val flow = flowFor(roomId)
        fun here() = flow.value.shown.any { it.id == id }
        if (here()) return true
        if (flow.value.newest.any { it.id == id }) { toNewest(roomId); return true }
        val page = runCatching { api.messagePage(roomId, "around=" + java.net.URLEncoder.encode(id, "UTF-8")) }.getOrNull() ?: return false
        absorbUsers(page.messages.mapNotNull { it.user })
        if (page.older != null && page.newer != null) {
            flow.update { it.at(page.messages, page.older, page.newer) }
            return here()
        }
        // an older server: back page by page
        var pages = 0
        while (!here() && !flow.value.fromStart && pages++ < 60) {
            val before = flow.value.shown.firstOrNull()?.id
            loadOlder(roomId)
            if (flow.value.shown.firstOrNull()?.id == before) break
        }
        return here()
    }

    /** Looks through the chat from the newest message back, also where it is not held: up to [most] hits, newest first, within 10,000 messages. */
    suspend fun search(roomId: String, most: Int, matches: (Message) -> Boolean): List<Message> {
        val hits = LinkedHashMap<String, Message>()
        var before: Long? = null
        for (n in 0 until 50) {
            val page = api.messages(roomId, before, SEARCH_PAGE)
            for (m in page.asReversed()) if (hits.size < most && matches(m)) hits.putIfAbsent(m.id, m)
            val oldest = page.firstOrNull()?.createdAt
            if (hits.size >= most || page.size < SEARCH_PAGE || oldest == null || oldest == before) break
            before = if (before == oldest + 1) oldest else oldest + 1
        }
        return hits.values.toList()
    }

    private fun markRead(roomId: String) {
        _rooms.update { list -> list.map { if (it.id == roomId) it.copy(unread = 0) else it } }
        scope.launch { runCatching { api.markRead(roomId) } }
    }

    fun markReadIfViewing(roomId: String) {
        if (isOnScreen(roomId)) markRead(roomId)
    }

    // ------------------------------------------------------------------ sending
    private fun sealIfNeeded(roomId: String, text: String): String =
        if (room(roomId)?.encrypted == true) e2ee.encryptText(roomId, text) else text

    /** What a message says, in words: decrypted in an encrypted chat. Null when this phone cannot read it yet. */
    fun textOf(roomId: String, body: String): String? =
        if (body.startsWith("enc:v2:") || room(roomId)?.encrypted == true && body.startsWith("enc:")) e2ee.decryptText(roomId, body) else body

    suspend fun send(roomId: String, text: String, replyTo: String? = null) {
        val message = api.sendMessage(roomId, sealIfNeeded(roomId, text), replyTo)
        applyMessage(message, mine = true)
    }

    /**
     * Send a file or picture or video. With a [quality] a photo or video is brought down to it first (see [MediaCompressor]); anything else goes as it is.
     * When that cannot be done the original goes and [onFullSize] hears of it. A video cut to a [clip] is never sent whole: then this fails instead.
     */
    suspend fun sendUri(
        roomId: String, uri: Uri, caption: String = "", quality: Quality? = null, clip: Clip? = null, onFullSize: () -> Unit = {}, onProgress: ((Long, Long) -> Unit)? = null,
    ) {
        val resolver = context.contentResolver
        var name = "file"
        resolver.query(uri, null, null, null, null)?.use { c ->
            val i = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (c.moveToFirst() && i >= 0) name = c.getString(i) ?: name
        }
        val mime = resolver.getType(uri) ?: "application/octet-stream"
        // From here on: a video can take a while to be made smaller before any of it goes out.
        val over = onItsWay.start(roomId, sendingKind(name, mime, runCatching { resolver.openAssetFileDescriptor(uri, "r")?.use { it.length } }.getOrNull() ?: 0))
        try {
            sendNamed(roomId, uri, name, mime, caption, quality, clip, onFullSize, onProgress)
        } finally {
            over()
        }
    }

    private suspend fun sendNamed(
        roomId: String, uri: Uri, name: String, mime: String, caption: String, quality: Quality?, clip: Clip?, onFullSize: () -> Unit, onProgress: ((Long, Long) -> Unit)?,
    ) {
        val resolver = context.contentResolver
        val prepared = if (quality != null) try {
            MediaCompressor(context).prepare(uri, name, mime, quality, clip)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Throwable) {
            android.util.Log.w("Hearth", "could not bring $mime down to $quality", e)
            if (clip != null) throw ApiException(0, "The video could not be trimmed on this phone, so it was not sent.")
            onFullSize()
            null
        } else null
        if (prepared == null && clip != null) throw ApiException(0, "The video could not be trimmed on this phone, so it was not sent.")
        if (prepared != null) {
            try { sendSource(roomId, PieceSource(prepared.file), prepared.name, prepared.mime, caption, onProgress) } finally { prepared.file.delete() }
            return
        }
        val length = withContext(Dispatchers.IO) { runCatching { resolver.openAssetFileDescriptor(uri, "r")?.use { it.length } }.getOrNull() ?: -1L }
        val open = { resolver.openInputStream(uri) ?: throw java.io.IOException("no stream") }
        if (length > 0) { sendSource(roomId, PieceSource(length, open), name, mime, caption, onProgress); return }
        // An app that hands over a stream without its length: through a file of our own, so nothing big has to fit in memory.
        val copy = java.io.File(context.cacheDir, "send-" + System.nanoTime() + ".tmp")
        try {
            withContext(Dispatchers.IO) {
                try { open().use { from -> copy.outputStream().use { from.copyTo(it) } } } catch (e: java.io.IOException) { throw ApiException(0, "Could not read that file.") }
            }
            sendSource(roomId, PieceSource(copy), name, mime, caption, onProgress)
        } finally {
            copy.delete()
        }
    }

    private suspend fun sendSource(roomId: String, source: PieceSource, name: String, mime: String, caption: String, onProgress: ((Long, Long) -> Unit)?) = source.use {
        val encrypted = room(roomId)?.encrypted == true
        if (encrypted && source.size > SEALED_MAX) throw ApiException(0, "Files in an encrypted chat can be up to 200 MB.")
        if (!encrypted && source.size > PIECES_FROM) {
            api.uploadPieces(roomId, source, name, mime, caption, null, onProgress)?.let { applyMessage(it, mine = true); return@use }
            if (source.size > SEALED_MAX) throw ApiException(0, "This server takes files up to 200 MB.")
        }
        val bytes = withContext(Dispatchers.IO) {
            try { source.piece(0, source.size.toInt()) } catch (e: java.io.IOException) { throw ApiException(0, "Could not read that file.") }
        }
        uploadBytes(roomId, bytes, name, mime, caption, onProgress)
    }

    suspend fun sendBytes(roomId: String, bytes: ByteArray, name: String, mime: String, caption: String = "", onProgress: ((Long, Long) -> Unit)? = null) {
        val over = onItsWay.start(roomId, sendingKind(name, mime, bytes.size.toLong()))
        try { uploadBytes(roomId, bytes, name, mime, caption, onProgress) } finally { over() }
    }

    /** The same without telling the others first: a sticker is there at once. */
    suspend fun uploadBytes(roomId: String, bytes: ByteArray, name: String, mime: String, caption: String = "", onProgress: ((Long, Long) -> Unit)? = null) {
        val message = if (room(roomId)?.encrypted == true) {
            val (envelope, sealed) = e2ee.sealFile(roomId, bytes, mime)
            api.upload(roomId, sealed, name, "application/octet-stream", if (caption.isNotBlank()) sealIfNeeded(roomId, caption) else "", envelope, onProgress)
        } else api.upload(roomId, bytes, name, mime, caption, null, onProgress)
        applyMessage(message, mine = true)
    }

    /** A message the server already made for us (a sticker from the server's packs). */
    fun applySent(message: Message) = applyMessage(message, mine = true)

    suspend fun edit(message: Message, text: String) = applyUpdate(api.editMessage(message.id, sealIfNeeded(message.roomId, text)))
    suspend fun delete(message: Message) = api.deleteMessage(message.id)
    suspend fun react(message: Message, emoji: String) = applyUpdate(api.react(message.id, emoji))
    suspend fun pin(message: Message) = api.pin(message.id)

    // ------------------------------------------------------------------ pinned history (mine, kept by the server)
    private fun setPinsClosed(roomId: String, f: (List<String>) -> List<String>) =
        _rooms.update { l -> l.map { if (it.id == roomId) it.copy(pinsClosed = f(it.pinsClosed)) else it } }

    /** Close the pinned banner: it stays closed here at once, and on my other devices once the server has it. */
    suspend fun closePin(roomId: String, messageId: String) {
        setPinsClosed(roomId) { (it + messageId).distinct() }
        api.closePin(roomId, messageId)
    }

    suspend fun pinHistory(roomId: String): List<PinHistoryItem> =
        api.pinHistory(roomId).also { r -> setPinsClosed(roomId) { r.closed } }.items

    suspend fun purgePin(roomId: String, messageId: String) = api.purgePin(roomId, messageId)
    suspend fun purgePins(roomId: String) = api.purgePins(roomId)
    suspend fun purgeAllPins() = api.purgeAllPins()
    suspend fun forward(message: Message, roomId: String) {
        applyMessage(api.forward(message.id, roomId), mine = true)
    }

    fun typing(roomId: String, on: Boolean) = realtime.typing(roomId, on)

    // ------------------------------------------------------------------ people
    suspend fun addContact(username: String) {
        api.addContact(username)
        refreshPeople()
    }

    suspend fun acceptContact(id: String) {
        api.acceptContact(id)
        refreshPeople()
    }

    suspend fun removeContact(id: String) {
        api.removeContact(id)
        refreshPeople()
    }

    /** Archive or unarchive a chat (for me only). Archived chats leave the main list and stop notifying; the unread count is kept. */
    /** Delete a chat for me only; a new message brings it back. */
    suspend fun deleteChat(roomId: String) {
        api.deleteChat(roomId)
        _rooms.update { l -> l.filterNot { it.id == roomId } }
    }

    /** Leave a group: it leaves my list on every device of mine. */
    suspend fun leaveGroup(roomId: String) {
        api.leaveRoom(roomId)
        _rooms.update { l -> l.filterNot { it.id == roomId } }
    }

    suspend fun archive(roomId: String, archived: Boolean) {
        upsertRoom(api.archiveRoom(roomId, archived))
    }

    private val _blocked = MutableStateFlow<List<User>>(emptyList())
    val blocked: StateFlow<List<User>> = _blocked.asStateFlow()

    suspend fun refreshBlocked() {
        _blocked.value = api.blocks().blocked
    }

    suspend fun block(id: String) {
        api.block(id)
        refreshPeople()
        refreshBlocked()
    }

    suspend fun unblock(id: String) {
        api.unblock(id)
        refreshBlocked()
    }

    suspend fun changeUsername(username: String, password: String) {
        _me.value = api.changeUsername(username.trim(), password)
    }

    /** Change the password. The server signs other devices out; this one stays signed in. */
    suspend fun changePassword(current: String, next: String) {
        api.changePassword(current, next)
    }

    /** Switch voice notes on or off, on every device of mine. */
    suspend fun setVoiceNotes(on: Boolean) { _me.value = api.updateMe(voiceNotes = on) }

    suspend fun updateProfile(displayName: String?, statusMessage: String?) {
        _me.value = api.updateMe(displayName, statusMessage)
    }

    suspend fun updateAvatar(bytes: ByteArray, mime: String) {
        _me.value = api.uploadAvatar(bytes, mime)
    }

    fun dismissRing() {
        _ring.value = null
    }

    fun clearError() {
        _error.value = null
    }

    // ------------------------------------------------------------------ live frames
    private fun JsonObject.str(key: String) = this[key]?.let { (it as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull }

    private fun applyMessage(message: Message, mine: Boolean) {
        // a chat nobody has open does not pile up
        flowFor(message.roomId).update { held -> held.added(message).let { if (isOpen(message.roomId)) it else it.trimmed(Held.CHUNK) } }
        message.user?.let { absorbUsers(listOf(it)) }
        _rooms.update { list ->
            sorted(
                list.map { room ->
                    if (room.id != message.roomId) room
                    else {
                        val viewing = isOnScreen(room.id)
                        room.copy(
                            lastMessage = message,
                            unread = if (mine || viewing) 0 else room.unread + 1,
                        )
                    }
                },
            )
        }
    }

    private fun applyUpdate(message: Message) {
        flowFor(message.roomId).update { held -> held.changed(message.id) { message } }
        _rooms.update { list -> list.map { if (it.lastMessage?.id == message.id) it.copy(lastMessage = message) else it } }
    }

    private suspend fun handle(frame: JsonObject) {
        val myId = _me.value?.id
        when (frame.str("t")) {
            "auth.lost" -> signedOut(SESSION_ENDED)
            "ready" -> {
                frame["me"]?.let { runCatching { HearthJson.decodeFromJsonElement(User.serializer(), it) }.getOrNull() }?.let { _me.value = it }
                frame["online"]?.let { runCatching { HearthJson.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(User.serializer()), it) }.getOrNull() }
                    ?.let { absorbUsers(it) }
                _calls.value = frame["calls"]?.jsonArray?.mapNotNull { callOf(it.jsonObject) }?.associateBy { it.roomId } ?: emptyMap()
                // A new connection starts out "in use" on the server: tell it straight away if nobody is.
                reportedIdle = null
                reportIdle()
                // Anything that happened while the socket was down. On the side: a slow answer must not hold up the live messages behind this frame.
                scope.launch { refreshAll() }
                viewingRoom?.let { id ->
                    scope.launch {
                        runCatching { api.messages(id) }.onSuccess { l -> flowFor(id).update { it.withNewest(l, more = l.size >= Held.CHUNK, onScreen = isOpen(id)) } }
                    }
                }
            }
            "presence" -> frame["user"]?.let { runCatching { HearthJson.decodeFromJsonElement(User.serializer(), it) }.getOrNull() }?.let {
                // Switched on another device of mine.
                if (it.id == myId) _me.update { me -> me?.copy(voiceNotesOffSince = it.voiceNotesOffSince) }
                if (it.id != myId) absorbUsers(listOf(it))
                // Automatic Away and back to Available happen on the server: show them here too. Nothing more about me is taken from
                // these frames (they show Appear offline as offline).
                else if (it.status in AUTO_STATUSES) _me.update { me -> if (me != null && me.status in AUTO_STATUSES) me.copy(status = it.status) else me }
            }
            "message" -> frame["message"]?.let { runCatching { HearthJson.decodeFromJsonElement(Message.serializer(), it) }.getOrNull() }?.let { m ->
                applyMessage(m, mine = m.userId == myId)
                if (m.userId != myId) {
                    _typing.update { t -> t[m.roomId]?.let { t + (m.roomId to (it - m.userId)) } ?: t }
                    // The file is here. Words sent meanwhile don't mean that.
                    if (m.attachments.isNotEmpty()) setSending(m.roomId, m.userId, null)
                    markReadIfViewing(m.roomId)
                }
            }
            "message.deleted" -> {
                // Deleted for good: it leaves the conversation without a trace.
                val room = frame.str("roomId") ?: return
                val id = frame.str("id") ?: return
                val flow = flowFor(room)
                flow.update { it.without(id) }
                _rooms.value = _rooms.value.map { r ->
                    if (r.id != room) r else r.copy(lastMessage = if (r.lastMessage?.id == id) flow.value.newest.lastOrNull() else r.lastMessage, pinned = r.pinned.filterNot { it.id == id })
                }
            }
            "message.updated" -> frame["message"]?.let { runCatching { HearthJson.decodeFromJsonElement(Message.serializer(), it) }.getOrNull() }?.let { applyUpdate(it) }
            "room.updated" -> frame["room"]?.let { runCatching { HearthJson.decodeFromJsonElement(Room.serializer(), it) }.getOrNull() }?.let { upsertRoom(it) }
            "room.removed" -> frame.str("roomId")?.let { id -> _rooms.update { l -> l.filterNot { it.id == id } } }
            "typing" -> {
                val room = frame.str("roomId") ?: return
                val user = frame.str("userId") ?: return
                if (user == myId) return
                val on = frame["typing"]?.jsonPrimitive?.booleanOrNull ?: false
                setTyping(room, user, on)
            }
            "sending" -> {
                val room = frame.str("roomId") ?: return
                val user = frame.str("userId") ?: return
                if (user != myId) setSending(room, user, frame.str("what"))
            }
            "read" -> {
                val room = frame.str("roomId") ?: return
                val user = frame.str("userId") ?: return
                val at = frame["at"]?.jsonPrimitive?.longOrNull ?: return
                _rooms.update { list ->
                    list.map {
                        if (it.id != room) it
                        else it.copy(reads = it.reads.filterNot { r -> r.userId == user } + RoomRead(user, at))
                    }
                }
            }
            "pins" -> {
                val room = frame.str("roomId") ?: return
                val pinned = frame["pinned"]?.let { runCatching { HearthJson.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(Message.serializer()), it) }.getOrNull() } ?: return
                // A message pinned anew opens its banner again (the server forgets that I had closed it).
                _rooms.update { list ->
                    list.map {
                        if (it.id != room) it
                        else {
                            val fresh = pinned.map { m -> m.id } - it.pinned.map { m -> m.id }.toSet()
                            it.copy(pinned = pinned, pinsClosed = it.pinsClosed - fresh.toSet())
                        }
                    }
                }
            }
            "pinHistory" -> {
                // My other device closed a banner or emptied history: a room's closed set, or (roomId null) everything emptied.
                val room = frame.str("roomId") ?: return
                val closed = frame["closed"]?.let { runCatching { HearthJson.decodeFromJsonElement(kotlinx.serialization.builtins.ListSerializer(kotlinx.serialization.serializer<String>()), it) }.getOrNull() } ?: return
                setPinsClosed(room) { closed }
            }
            "nudge" -> {
                val room = frame.str("roomId") ?: return
                val from = frame.str("userId") ?: return
                if (from != myId) { noteNudge(room, from, (frame["count"]?.jsonPrimitive?.intOrNull ?: 1).coerceAtLeast(1)); _nudges.tryEmit(room to from) }
            }
            "nudge.surprise" -> if (appVisible) _alarm.compareAndSet(null, frame.str("text")?.take(300)?.ifBlank { null })
            "contacts.changed" -> refreshPeople()
            "stickers.changed" -> _stickerChanges.tryEmit(frame["rev"]?.jsonPrimitive?.longOrNull ?: 0L)
            "call.active" -> callOf(frame)?.let { call ->
                _calls.update { it + (call.roomId to call) }
            }
            "call.end" -> frame.str("roomId")?.let { id ->
                _calls.update { it - id }
                if (_ring.value?.roomId == id) _ring.value = null
            }
            "call.ring" -> {
                val room = frame.str("roomId") ?: return
                val from = frame.str("fromUserId") ?: ""
                if (from != myId) _ring.value = Ring(room, from, frame.str("fromName") ?: userName(from), frame["startedAt"]?.jsonPrimitive?.longOrNull ?: System.currentTimeMillis())
            }
            "call.ring.stop", "call.accepted", "call.declined" -> frame.str("roomId")?.let { id -> if (_ring.value?.roomId == id) _ring.value = null }
        }
    }

    private fun callOf(f: JsonObject): ActiveCall? {
        val room = f.str("roomId") ?: return null
        return ActiveCall(
            roomId = room,
            ringing = f["ringing"]?.jsonPrimitive?.booleanOrNull ?: false,
            startedBy = f.str("startedBy") ?: "",
            startedByName = f.str("startedByName") ?: "Someone",
            startedAt = f["startedAt"]?.jsonPrimitive?.longOrNull ?: 0,
            participants = f["participants"]?.jsonArray?.mapNotNull { (it as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull }?.map { it.substringBefore(':') }?.distinct() ?: emptyList(),
        )
    }

    private fun setSending(room: String, user: String, what: String?) {
        val key = "$room:$user"
        sendingJobs.remove(key)?.cancel()
        _sending.update { s ->
            val there = s[room].orEmpty()
            s + (room to if (what != null) there + (user to what) else there - user)
        }
        // The end of it can get lost.
        if (what != null) sendingJobs[key] = scope.launch {
            delay(OnItsWay.FADES_MS)
            setSending(room, user, null)
        }
    }

    private fun setTyping(room: String, user: String, on: Boolean) {
        val key = "$room:$user"
        typingJobs.remove(key)?.cancel()
        _typing.update { t ->
            val set = (t[room] ?: emptySet()).let { if (on) it + user else it - user }
            t + (room to set)
        }
        if (on) typingJobs[key] = scope.launch {
            delay(6_000)
            setTyping(room, user, false)
        }
    }

    /** The network came back (airplane mode off, wifi restored): reconnect now, do not wait out the backoff. */
    fun onNetworkAvailable() {
        realtime.renew()
    }
    /** The app came back to the front: be live now, and catch up on anything missed. */
    fun onForeground() {
        onUserActivity()
        appVisible = true
        realtime.nudge()
        realtime.check()
        realtime.presence(true)
    }

    fun onBackground() {
        appVisible = false
        realtime.presence(false)
    }

    // ------------------------------------------------------------------ automatic Away
    // Nobody has touched the app for over 20 minutes: tell the server, which shows an Available person as Away until they
    // come back (Busy, Away and Appear offline chosen by hand are left alone there). Being in a call counts as being here.
    @Volatile private var lastActivityAt = System.currentTimeMillis()
    @Volatile private var reportedIdle: Boolean? = null

    /** A touch, a key or a click anywhere in the app. */
    fun onUserActivity() {
        lastActivityAt = System.currentTimeMillis()
        if (reportedIdle == true) reportIdle()
    }

    private fun isIdle(): Boolean {
        val me = _me.value?.id
        if (me != null && _calls.value.values.any { !it.ringing && me in it.participants }) {
            lastActivityAt = System.currentTimeMillis()
            return false
        }
        return System.currentTimeMillis() - lastActivityAt >= IDLE_AFTER_MS
    }

    private fun reportIdle() {
        if (!realtime.connected.value) return
        val idle = isIdle()
        if (idle == reportedIdle) return
        reportedIdle = idle
        realtime.send(buildJsonObject { put("t", "presence.idle"); put("idle", idle) })
    }

    private suspend fun watchIdle() {
        while (true) {
            kotlinx.coroutines.delay(30_000)
            runCatching { reportIdle() }
        }
    }
}

/** How long a message may take on the live connection after its notification. */
private const val NEWS_GRACE_MS = 1_500L
/** How long a chat that was left keeps the place the reader was at. */
private const val PUT_AWAY_MS = 120_000L
private const val SEARCH_PAGE = 200
/** A notification is made this much later than its message at most (both by the server's clock). */
private const val SAME_MOMENT_MS = 500L
private const val IDLE_AFTER_MS = 20 * 60 * 1000L
private val AUTO_STATUSES = setOf("online", "away")
const val SESSION_ENDED = "The server signed this device out. Sign in again."
