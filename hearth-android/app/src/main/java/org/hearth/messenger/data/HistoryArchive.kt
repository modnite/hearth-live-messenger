package org.hearth.messenger.data

import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.hearth.messenger.HearthApp

/**
 * A copy of your conversations to keep: every chat's messages as readable text, and (if asked) the pictures, videos and files in them, in one
 * zip. The messages themselves live on the Hearth server, so this is not a restore point, it is yours to keep if the server is ever gone.
 * With a passphrase each file inside is sealed (see [ArchiveCipher]), and chats that are end-to-end encrypted are written out as readable text
 * only into a sealed archive, never into a plain one.
 */
class HistoryArchive(private val app: HearthApp) {
    /** A picture, video or file of a chat, kept once in the place's media folder under [name] (see [BackupTarget.media]). */
    class MediaRef(val id: String, val roomId: String, val envelope: String, val mime: String) {
        val name: String get() = if (compressible(mime)) "$id.gz" else id
    }

    companion object {
        const val PARALLEL = 4
        /** Messages asked for at once: the most the server gives. */
        const val PAGE = 200

        /** Worth compressing: text and the documents that are mostly text. */
        fun compressible(mime: String): Boolean = mime.startsWith("text/") || mime.endsWith("json") || mime.endsWith("xml") || mime.endsWith("javascript") ||
            mime == "application/x-sh" || mime == "image/svg+xml" || mime == "image/bmp" || mime == "audio/wav" || mime == "audio/x-wav" || mime == "application/octet-stream"

        /** Larger files than this are left out of the copy, so a phone never runs out of memory holding one. */
        const val MEDIA_LIMIT = 64L * 1024 * 1024
    }

    /**
     * Write the archive: the chats as text. The pictures and files are not in it: they are listed here and returned, and [syncMedia] keeps each
     * of them once in the place itself, so a backup sends only what is new instead of every file of every chat again.
     */
    suspend fun build(file: File, cipher: ArchiveCipher, withMedia: Boolean, progress: (String) -> Unit): List<MediaRef> {
        val rooms = app.repo.rooms.value.filter { !(it.encrypted && !cipher.encrypted) }
        val skipped = app.repo.rooms.value.filter { it.encrypted && !cipher.encrypted }
            .map { "${it.title(app.store.userId)}: an end-to-end encrypted chat is not written into a plain archive. Turn encryption on to include it." }.toMutableList()
        // The chats are read from the server four at a time (the waiting is the network's), then written out in order.
        var read = 0
        val gate = Semaphore(PARALLEL)
        val pages = coroutineScope {
            rooms.map { room ->
                async(Dispatchers.IO) {
                    gate.withPermit { all(room.id).also { synchronized(this@HistoryArchive) { read++; progress("Reading chats ($read of ${rooms.size})\u2026") } } }
                }
            }.awaitAll()
        }
        val chats = ArrayList<JsonObject>()
        val media = ArrayList<MediaRef>()
        for ((room, messages) in rooms.zip(pages)) {
            chats.add(buildJsonObject {
                put("id", room.id); put("name", room.title(app.store.userId)); put("kind", room.kind); put("encrypted", room.encrypted)
                put("members", buildJsonArray { for (m in room.members) add(JsonPrimitive(m.displayName.ifBlank { m.username })) })
                put("messages", buildJsonArray {
                    for (m in messages) add(buildJsonObject {
                        put("id", m.id); put("from", m.user?.displayName ?: app.repo.userName(m.userId)); put("at", m.createdAt)
                        put("text", if (m.deletedAt != null) "" else app.repo.textOf(room.id, m.body) ?: "")
                        if (m.editedAt != null) put("editedAt", m.editedAt)
                        if (m.deletedAt != null) put("deleted", true)
                        put("attachments", buildJsonArray {
                            for (a in m.attachments) {
                                val mime = if (a.encrypted != 0) app.e2ee.mimeOf(a.envelope) ?: a.mime else a.mime
                                add(buildJsonObject { put("id", a.id); put("filename", a.filename); put("mime", mime); put("size", a.size) })
                                if (withMedia && m.deletedAt == null && a.size <= MEDIA_LIMIT) media.add(MediaRef(a.id, room.id, if (a.encrypted != 0) a.envelope else "", mime))
                            }
                        })
                    })
                })
            })
        }
        ZipOutputStream(file.outputStream().buffered()).use { zip ->
            zip.setLevel(Deflater.BEST_SPEED)
            fun put(name: String, bytes: ByteArray) { zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry() }
            put("archive.json", cipher.header().let { h -> JsonObject(h + ("mediaFolder" to JsonPrimitive(BackupTarget.MEDIA))) }.toString().toByteArray())
            put("README.txt", readme(cipher.encrypted).toByteArray())
            val index = buildJsonObject { put("chats", JsonArray(chats)); put("skipped", buildJsonArray { skipped.forEach { add(JsonPrimitive(it)) } }); put("madeAt", System.currentTimeMillis()) }
            put("chats.json", cipher.seal(BackupFormat.gzip(index.toString().toByteArray())))
        }
        return media
    }

    /**
     * Make a place's media folder hold exactly [refs]: what it lacks is downloaded (once for all places: [cache] keeps it for the next place),
     * sealed and sent, four at a time; what no chat has any more is deleted. Returns how many were sent and how many could not be fetched.
     */
    suspend fun syncMedia(target: BackupTarget, refs: List<MediaRef>, cipher: ArchiveCipher, cache: File, progress: (String) -> Unit): Pair<Int, Int> {
        // The place may hold one connection for all of it (FTP, SFTP); Cancel still reaches the work inside.
        val parent = currentCoroutineContext()[kotlinx.coroutines.Job]
        return target.batch { blockingUnder(parent) {
            val have = target.list().map { it.name }.toHashSet()
            val wanted = refs.associateBy { it.name }
            val missing = wanted.values.filter { it.name !in have }
            var done = 0
            var lost = 0
            val gate = Semaphore(PARALLEL)
            coroutineScope {
                missing.map { ref ->
                    async {
                        gate.withPermit {
                            currentCoroutineContext().ensureActive()
                            val file = File(cache, ref.name)
                            if (!file.exists()) {
                                val raw = runCatching { app.api.downloadAttachment(ref.id) }.getOrNull()
                                val bytes = raw?.let { if (ref.envelope.isNotEmpty()) runCatching { app.e2ee.openFile(ref.roomId, ref.envelope, it) }.getOrNull() else it }
                                if (bytes != null && bytes.size <= MEDIA_LIMIT) file.writeBytes(cipher.seal(if (compressible(ref.mime)) BackupFormat.gzip(bytes) else bytes))
                            }
                            if (file.exists()) target.put(ref.name, file) else synchronized(this@HistoryArchive) { lost++ }
                            synchronized(this@HistoryArchive) { done++; progress("Saving pictures and files to ${target.label} ($done of ${missing.size})\u2026") }
                        }
                    }
                }.awaitAll()
            }
            // Only once everything is there: a file no chat has any more (its message was deleted) goes.
            for (old in have) if (old !in wanted) runCatching { target.delete(old) }
            (missing.size - lost) to lost
        } }
    }

    /** Every message of a chat, oldest first, fetched a page at a time. */
    private suspend fun all(roomId: String): List<Message> {
        val out = LinkedHashMap<String, Message>()
        var before: Long? = null
        while (true) {
            val page = app.api.messages(roomId, before, PAGE)
            if (page.isEmpty()) break
            val oldest = page.minOf { it.createdAt }
            val before0 = before
            for (m in page) out.putIfAbsent(m.id, m)
            if (before0 != null && oldest >= before0) break
            before = oldest
            if (page.size < PAGE) break
        }
        return out.values.sortedBy { it.createdAt }
    }

    private fun readme(encrypted: Boolean) = buildString {
        appendLine("A Hearth copy of your conversations.")
        appendLine()
        appendLine("chats.json   every chat with its messages, as text (compressed with gzip, then sealed)")
        appendLine("${StoredNames.MEDIA}/ (next to this archive) the pictures, videos and files in the chats, each kept once for every archive, named by their id")
        appendLine("             (the names and types are in chats.json); a .gz name means compressed. On a Hearth server they are ${StoredNames.MEDIA}-<id>.")
        appendLine("archive.json says whether the files are sealed")
        appendLine()
        if (encrypted) {
            appendLine("The files are sealed with your backup passphrase: AES-256-GCM, a key from PBKDF2-SHA256 (rounds and salt are in archive.json),")
            appendLine("and each file is its 12 byte nonce followed by the sealed data. hearth-android/tools/open_archive.py opens them.")
        } else appendLine("The files are not sealed: chats.json is plain JSON and the files in media/ are the originals.")
    }
}

/**
 * Run suspending work on this thread as part of [parent]: cancelling the parent stops it, and a failure is thrown here without failing the
 * parent. The job in between has to be completed: left open, the parent waits for it for ever, and a backup would never let go of its lock.
 */
internal fun <T> blockingUnder(parent: kotlinx.coroutines.Job?, block: suspend kotlinx.coroutines.CoroutineScope.() -> T): T {
    val job = kotlinx.coroutines.SupervisorJob(parent)
    try { return kotlinx.coroutines.runBlocking(Dispatchers.IO + job, block) } finally { job.complete() }
}
