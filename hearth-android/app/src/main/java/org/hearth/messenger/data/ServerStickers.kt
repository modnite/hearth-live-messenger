package org.hearth.messenger.data

import java.io.File
import java.security.MessageDigest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.hearth.messenger.HearthApp

/**
 * The account's sticker picker, kept on the Hearth server: installed packs, favourites, recently sent, its own stickers and the
 * Signal packs it follows. Every device of the account sees the same; a `stickers.changed` frame says when to look again.
 * The last answer is kept on the phone so the picker opens at once, also offline.
 *
 * A server without stickers (older than 1.3) answers 404: [supported] turns false and the picker falls back to the phone's own
 * favourites.
 */
class ServerStickers(private val app: HearthApp) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val lock = Mutex()
    private val _state = MutableStateFlow<StickerState?>(null)
    val state: StateFlow<StickerState?> = _state
    private val _supported = MutableStateFlow(true)
    val supported: StateFlow<Boolean> = _supported
    private var watching: Job? = null
    private var loadedFor: String? = null

    private fun cacheFile(server: String): File {
        val hash = MessageDigest.getInstance("SHA-256").digest(server.toByteArray()).joinToString("") { "%02x".format(it) }.take(16)
        return File(app.filesDir, "stickers/state-$hash.json")
    }

    /** Opens the picker's data: the copy on the phone first, then the server's, then keeps up with changes. */
    fun start() {
        val server = runCatching { app.repo.api.base }.getOrNull() ?: return
        if (loadedFor != server) {
            loadedFor = server
            _state.value = runCatching { HearthJson.decodeFromString<StickerState>(cacheFile(server).readText()) }.getOrNull()
        }
        if (watching?.isActive != true) {
            watching = scope.launch {
                app.repo.stickerChanges.collect { rev -> if (rev > (_state.value?.rev ?: -1)) refresh() }
            }
        }
        scope.launch { refresh(); migrateLocal() }
    }

    suspend fun refresh() = lock.withLock {
        try {
            val fresh = app.repo.api.stickersMe()
            _supported.value = true
            _state.value = fresh
            runCatching { cacheFile(app.repo.api.base).apply { parentFile?.mkdirs() }.writeText(HearthJson.encodeToString(StickerState.serializer(), fresh)) }
        } catch (e: ApiException) {
            if (e.status == 404) _supported.value = false
        }
    }

    /** Changes the picker at once, tells the server, and looks again if the server said no. */
    private fun change(local: (StickerState) -> StickerState, remote: suspend Api.() -> Unit) {
        _state.update { it?.let(local) }
        scope.launch {
            val ok = runCatching { app.repo.api.remote() }.isSuccess
            if (!ok) refresh()
        }
    }

    // ---- favourites, packs

    fun isFavourite(stickerId: String) = _state.value?.favourites?.any { it.id == stickerId } == true

    fun favourite(sticker: Sticker, on: Boolean) = change(
        { s -> s.copy(favourites = if (on) listOf(sticker) + s.favourites.filterNot { it.id == sticker.id } else s.favourites.filterNot { it.id == sticker.id }) },
        { favouriteSticker(sticker.id, on) },
    )

    fun install(pack: StickerPack, on: Boolean) = change(
        { s -> s.copy(packs = if (on) s.packs.filterNot { it.id == pack.id } + pack.copy(installed = true) else s.packs.filterNot { it.id == pack.id }) },
        { installStickerPack(pack.id, on); if (on) refresh() },
    )

    fun move(packId: String, by: Int) {
        val packs = _state.value?.packs ?: return
        val i = packs.indexOfFirst { it.id == packId }
        val j = (i + by).coerceIn(0, packs.lastIndex)
        if (i < 0 || i == j) return
        val order = packs.toMutableList().apply { add(j, removeAt(i)) }
        change({ it.copy(packs = order) }, { orderStickerPacks(order.map { p -> p.id }) })
    }

    fun followSignal(pack: SignalPack, title: String, on: Boolean) = change(
        { s ->
            s.copy(signalPacks = if (on) s.signalPacks.filterNot { it.id == pack.id } + SignalPackRef(pack.id, pack.key, title) else s.signalPacks.filterNot { it.id == pack.id })
        },
        { signalPack(pack.id, pack.key, title, on) },
    )

    fun isSignalFavourite(packId: String, stickerId: Int) = _state.value?.signalFavourites?.any { it.packId == packId && it.stickerId == stickerId } == true

    fun signalFavourite(pack: SignalPack, stickerId: Int, emoji: String, on: Boolean) = change(
        { s ->
            val rest = s.signalFavourites.filterNot { it.packId == pack.id && it.stickerId == stickerId }
            s.copy(signalFavourites = if (on) listOf(SignalStickerRef(pack.id, pack.key, stickerId, emoji)) + rest else rest)
        },
        { signalFavourite(pack.id, pack.key, stickerId, emoji, on) },
    )

    /** Keeps a picture (one received in a chat, or made from a photo) as this account's own sticker; it is a favourite at once. */
    suspend fun keep(bytes: ByteArray, mime: String): Sticker {
        val sticker = app.repo.api.uploadMySticker(bytes, mime)
        _state.update { s -> s?.copy(mine = listOf(sticker) + s.mine, favourites = listOf(sticker) + s.favourites) }
        return sticker
    }

    fun forget(sticker: Sticker) = change(
        { s -> s.copy(mine = s.mine.filterNot { it.id == sticker.id }, favourites = s.favourites.filterNot { it.id == sticker.id }) },
        { if (sticker.mine) deleteMySticker(sticker.id) else favouriteSticker(sticker.id, false) },
    )

    /** The server sticker a received attachment came from (its name is sticker-<id>.webp), if this account can see it. */
    fun stickerFor(filename: String): Sticker? {
        val id = STICKER_NAME.matchEntire(filename)?.groupValues?.get(1) ?: return null
        val s = _state.value ?: return null
        return (s.favourites + s.recents + s.mine + s.packs.flatMap { it.stickers }).firstOrNull { it.id == id }
            ?: Sticker(id = id, url = "/api/stickers/files/$id", thumb = "/api/stickers/files/$id?size=160")
    }

    // ---- sending

    /** Sends a server sticker. Encrypted chats get it sealed by this phone; others get it straight from the server's copy. */
    suspend fun send(roomId: String, sticker: Sticker, replyTo: String? = null) {
        _state.update { s -> s?.copy(recents = (listOf(sticker) + s.recents.filterNot { it.id == sticker.id }).take(32)) }
        val repo = app.repo
        if (repo.room(roomId)?.encrypted == true) {
            repo.uploadBytes(roomId, repo.api.stickerBytes(sticker), sticker.fileName, "image/webp")
            runCatching { repo.api.stickerUsed(sticker.id) }
        } else {
            repo.applySent(repo.api.sendSticker(roomId, sticker.id, replyTo))
        }
    }

    // ---- once: the phone's own favourites move to the account

    private suspend fun migrateLocal() {
        if (!_supported.value) return
        val server = runCatching { app.repo.api.base }.getOrNull() ?: return
        val prefs = app.getSharedPreferences(StoredNames.STICKERS, android.content.Context.MODE_PRIVATE)
        val flag = "moved:" + server
        if (prefs.getBoolean(flag, false)) return
        val files = app.stickers.items.value
        var failed = false
        for (f in files.reversed()) {
            val bytes = runCatching { f.readBytes() }.getOrNull() ?: continue
            val mime = if (f.name.endsWith(".gif")) "image/gif" else if (f.name.endsWith(".png")) "image/png" else "image/webp"
            if (runCatching { keep(bytes, mime) }.isFailure) failed = true
        }
        if (!failed) prefs.edit().putBoolean(flag, true).apply()
        refresh()
    }

    companion object {
        val STICKER_NAME = Regex("^sticker-([A-Za-z0-9_-]{8,32})\\.webp$")
    }
}
