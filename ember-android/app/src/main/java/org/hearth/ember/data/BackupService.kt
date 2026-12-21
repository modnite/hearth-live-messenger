package org.hearth.ember.data

import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.currentCoroutineContext
import android.content.Context
import android.net.Uri
import android.util.Base64
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import org.hearth.ember.EmberApp

/**
 * Backing up what lives only on this phone: the encryption key that opens the encrypted chats (without it a lost phone means those chats
 * cannot be read again), the settings and your stickers and GIFs. Optionally also a readable copy of your chats and their files (the messages
 * themselves live on the Hearth server). It goes to every destination you set up, by hand or on a schedule, always sealed with a key that belongs to your account (see [BackupFormat]).
 */
class BackupService(private val app: EmberApp, private val context: Context) {
    val settings by lazy { BackupSettings(context) }

    private val favouriteLimit = 6L * 1024 * 1024

    val sync by lazy { BackupSync(app, this) }

    /** What this phone puts in a backup, over [base]: the parts of the shared backup that belong to the other clients are passed on untouched. */
    internal fun content(base: JsonObject = JsonObject(emptyMap())): JsonObject = JsonObject(base + buildJsonObject {
        put("createdWith", base["createdWith"] ?: JsonPrimitive("Ember"))
        put("server", app.store.server)
        put("userId", app.store.userId)
        // Kept from the device that wrote it first: any one device's opens the chats, and swapping it every time would make each device's
        // backup look changed to the next.
        put("e2eeSecret", base["e2eeSecret"]?.takeIf { it.jsonPrimitive.content.isNotEmpty() } ?: JsonPrimitive(app.store.e2eeSecret))
        put("e2eeKeys", JsonObject((base["e2eeKeys"] as? JsonObject).orEmpty() + app.e2ee.exportKeys().mapValues { JsonPrimitive(it.value) }))
        put("settings", app.prefs.dump())
        put("stickers", favourites(app.stickers))
        put("gifs", favourites(app.gifs))
    })

    private fun favourites(store: Favourites): JsonArray {
        var total = 0L
        return buildJsonArray {
            for (f in store.items.value) {
                if (total + f.length() > favouriteLimit) break
                total += f.length()
                add(JsonPrimitive(Base64.encodeToString(f.readBytes(), Base64.NO_WRAP)))
            }
        }
    }

    fun make(key: BackupKey, base: JsonObject = JsonObject(emptyMap())): ByteArray = BackupFormat.sealKeyed(content(base).toString(), key.bytes, key.id, envelopeFor(key))

    /** The password envelope goes into a backup only when the key being used is the one it holds. */
    private fun envelopeFor(key: BackupKey): JsonObject? = settings.envelope?.takeIf { settings.localKey()?.id == key.id }

    /**
     * Put the backup key under the account password: the phone makes its own random key if it has none, and seals it under [password] (Argon2id) so
     * every backup carries it. With [verify], the password is first checked against the server, so a typo cannot lock backups.
     */
    suspend fun adoptPassword(password: String, verify: Boolean) = withContext(Dispatchers.Default) {
        if (password.isEmpty()) throw BackupException("Enter your account password.")
        if (verify) {
            val username = app.repo.me.value?.username ?: throw BackupException("Sign in first.")
            runCatching { app.api.login(username, password) }.getOrElse { throw BackupException("That is not your account password.") }
        }
        val key = settings.localKey() ?: BackupKey.of(ByteArray(32).also(java.security.SecureRandom()::nextBytes))
        settings.setLocal(key, PasswordWrap.wrap(key.bytes, password))
    }

    /**
     * The key that seals this account's backups. The server gives it to the signed-in owner and it is remembered here, so a scheduled backup
     * still runs when the server cannot be reached; with neither, there is no backup.
     */
    suspend fun key(): BackupKey {
        settings.localKey()?.let { if (settings.envelope != null) return it }
        val owner = app.store.server + "|" + app.store.userId
        val fetched = runCatching { app.api.backupKey() }.getOrNull()
        if (fetched != null) {
            val key = BackupKey(java.util.Base64.getDecoder().decode(fetched.key), fetched.id)
            settings.cacheKey(owner, key)
            return key
        }
        return settings.cachedKey(owner) ?: throw BackupException("Could not get your backup key from the server. Check the connection and try again.")
    }

    /** Put a backup back on this phone: the key first, then the settings and the stickers. Returns a short description of what was restored. */
    /** What a backup or a restore is doing right now, or null. The strip across every screen, the backup page and the notification show it. */
    private val _activity = kotlinx.coroutines.flow.MutableStateFlow<BackupActivity?>(null)
    val activity: kotlinx.coroutines.flow.StateFlow<BackupActivity?> = _activity

    private var activeJob: kotlinx.coroutines.Job? = null

    /** The password just typed, while the screen that asks for an earlier one is up: this account's backup is not under the one typed (null otherwise). */
    val firstLoginOffer = kotlinx.coroutines.flow.MutableStateFlow<String?>(null)

    /** Stop the backup that is running (a restore cannot be stopped half way). */
    fun cancel() { activeJob?.cancel() }

    suspend fun apply(file: ByteArray, passphrase: String?, password: String? = null): String {
        _activity.value = BackupActivity(true, "Restoring your settings and keys\u2026", false)
        try { return applyInner(file, passphrase, password) } finally { _activity.value = null }
    }

    private suspend fun applyInner(file: ByteArray, passphrase: String?, password: String?): String {
        val key = if (app.store.signedIn) runCatching { key() }.getOrNull() else null
        val data = EmberJson.parseToJsonElement(BackupFormat.open(file, passphrase, key?.bytes, key?.id, password)).jsonObject
        // A backup that was opened with the password hands its key to this phone, so new backups are sealed under the same key and password.
        if (!password.isNullOrEmpty() && BackupFormat.envelopeOf(file) != null) {
            runCatching {
                val k = BackupKey.of(BackupFormat.unwrapFile(file, password))
                settings.setLocal(k, PasswordWrap.wrap(k.bytes, password))
            }
        }
        val secret = data["e2eeSecret"]?.jsonPrimitive?.content.orEmpty()
        putBack(data, settingsToo = true)
        val kept = (data["stickers"] as? JsonArray).orEmpty().size + (data["gifs"] as? JsonArray).orEmpty().size
        return buildString {
            append(if (secret.isNotEmpty()) "Restored your encryption key and settings" else "Restored your settings")
            if (kept == 1) append(" and 1 sticker or GIF") else if (kept > 1) append(" and $kept stickers and GIFs")
            append(".")
        }
    }

    /** The keys that open the encrypted chats, files and voice notes, and with [settingsToo] the settings, stickers and GIFs. */
    internal suspend fun putBack(data: JsonObject, settingsToo: Boolean) {
        val secret = data["e2eeSecret"]?.jsonPrimitive?.content.orEmpty()
        val keys = (data["e2eeKeys"] as? JsonObject).orEmpty().mapValues { it.value.jsonPrimitive.content }
        // Not signed in: nothing can be asked of the server yet, so the old private key itself is kept and the next sign-in finds the keys with it.
        if (app.store.signedIn) app.e2ee.restore(secret, keys) else if (secret.isNotEmpty()) app.store.e2eeSecret = secret
        if (!settingsToo) return
        (data["settings"] as? JsonObject)?.let { app.prefs.restore(it) }
        for ((key, store) in listOf("stickers" to app.stickers, "gifs" to app.gifs)) (data[key] as? JsonArray)?.forEach {
            runCatching { store.add(Base64.decode(it.jsonPrimitive.content, Base64.NO_WRAP)) }
        }
        app.notifier.createChannels()
    }

    internal fun showRestoring(on: Boolean) { _activity.value = if (on) BackupActivity(true, "Restoring your backup\u2026", false) else null }

    fun readUri(uri: Uri): ByteArray = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: throw BackupException("Could not read that file.")

    fun writeUri(uri: Uri, bytes: ByteArray) {
        (context.contentResolver.openOutputStream(uri, "wt") ?: throw BackupException("Could not write that file.")).use { it.write(bytes) }
    }

    fun target(d: Destination): BackupTarget = when (d.kind) {
        Destination.KIND_FOLDER -> FolderTarget(context, d)
        Destination.KIND_SERVER -> ServerTarget(app.client, app.store.server, d)
        Destination.KIND_S3 -> S3Target(app.client, d)
        Destination.KIND_FTP -> FtpTarget(d)
        Destination.KIND_SFTP -> SftpTarget(d)
        else -> DavTarget(app.client, d)
    }

    private fun workDir() = File(context.cacheDir, "backups").also { it.deleteRecursively(); it.mkdirs() }

    /** Back up now to every destination. One destination failing does not stop the others; each gets its own result, remembered for the settings page. */
    /** [force] makes a fresh chat archive even when no chat changed: "Back up now" always gives a complete backup, only the scheduled ones skip an archive that would be identical. */
    suspend fun runNow(onProgress: (String) -> Unit = {}, force: Boolean = false): List<Pair<Destination, BackupRun>> = runLock.withLock { withContext(Dispatchers.IO) {
        // What this backup is doing is published for every screen to show, and the running job is kept so Cancel can stop it.
        val progress: (String) -> Unit = { text -> _activity.value = BackupActivity(false, text, true); onProgress(text) }
        activeJob = currentCoroutineContext()[kotlinx.coroutines.Job]
        progress("Starting\u2026")
        val destinations = settings.destinations
        if (destinations.isEmpty()) { activeJob = null; _activity.value = null; throw BackupException("Add a place to back up to first.") }
        val now = System.currentTimeMillis()
        settings.runningSince = now
        val dir = workDir()
        try {
            val key = key()
            progress("Preparing\u2026")
            val core = File(dir, BackupNames.core(now)).also { it.writeBytes(make(key, sync.othersPart())) }
            // The archive (the chats as text) is made again only when a chat has something new since the last complete one (or a week went by),
            // or a place has not had a good backup yet.
            val stamp = archiveStamp()
            val runs = settings.lastRuns
            val unchanged = !force && settings.includeHistory && stamp == settings.archiveStamp && stamp.isNotEmpty() && destinations.all { runs[it.id]?.ok == true }
            val cipher = ArchiveCipher.keyed(key.bytes, key.id, envelopeFor(key))
            val history = HistoryArchive(app)
            var media: List<HistoryArchive.MediaRef>? = null
            val archive = if (settings.includeHistory && !unchanged) File(dir, BackupNames.archive(now)).also {
                media = history.build(it, cipher, settings.includeMedia, progress).takeIf { settings.includeMedia }
            } else null
            val mediaCache = File(dir, "media").also { it.mkdirs() }
            val results = destinations.map { d ->
                currentCoroutineContext().ensureActive()
                val started = System.currentTimeMillis()
                val run = try {
                    progress("Saving to ${d.label}\u2026")
                    val t = target(d)
                    t.put(core.name, core)
                    archive?.let { t.put(it.name, it) }
                    // The pictures and files: each kept once in the place, so only new ones travel.
                    val (sent, lost) = media?.let { history.syncMedia(t.media(), it, cipher, mediaCache, progress) } ?: (0 to 0)
                    prune(t)
                    BackupRun(now, lost == 0, when {
                        lost > 0 -> "Backed up, but $lost ${if (lost == 1) "picture or file" else "pictures and files"} could not be downloaded from the server."
                        !settings.includeHistory -> "Backed up key and settings only. Chat history is switched off."
                        unchanged -> "Backed up. No chat changed since the last archive, so that one was kept."
                        sent > 0 -> "Backed up, with $sent new ${if (sent == 1) "picture or file" else "pictures and files"}"
                        else -> "Backed up"
                    }, core.length() + (archive?.length() ?: if (settings.includeHistory) settings.archiveBytes else 0L), System.currentTimeMillis() - started)
                } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) {
                    BackupRun(now, false, e.message ?: "The backup failed.", tookMs = System.currentTimeMillis() - started)
                }
                settings.record(d.id, run)
                d to run
            }
            if (archive != null && results.all { it.second.ok }) { settings.archiveStamp = stamp; settings.archiveAt = now; settings.archiveBytes = archive.length() }
            results
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            // Nothing reached any place (no key, the chats could not be read): every place shows why, so a failure is never silent.
            val reason = e.message ?: "The backup failed."
            for (d in destinations) settings.record(d.id, BackupRun(now, false, reason, tookMs = System.currentTimeMillis() - now))
            throw if (e is BackupException) e else BackupException(reason)
        } finally {
            settings.runningSince = 0L
            activeJob = null
            _activity.value = null
            dir.deleteRecursively()
        }
    } }

    /**
     * Called when the app starts: a backup that was running when Android ended the app never got to say how it went. Each place it did not
     * reach is marked failed, and the notification says so. True when one was found.
     */
    fun noteInterrupted(): Boolean {
        // A backup that is running now (the alarm that started this process) is not an interrupted one.
        if (!runLock.tryLock()) return false
        try { return noteInterruptedLocked() } finally { runLock.unlock() }
    }

    private fun noteInterruptedLocked(): Boolean {
        val since = settings.runningSince
        if (since == 0L) return false
        settings.runningSince = 0L
        val runs = settings.lastRuns
        for (d in settings.destinations) if ((runs[d.id]?.at ?: 0L) < since) settings.record(d.id, BackupRun(since, false, "Android stopped the backup before it finished."))
        return true
    }

    /** Two backups at once would share one working folder: a second waits for the first. */
    private val runLock = kotlinx.coroutines.sync.Mutex()

    /** A fingerprint of the chats: each one's newest message, the week, and whether files are included. A change of any of them means a new archive. */
    internal fun archiveStamp(): String {
        val rooms = app.repo.rooms.value.sortedBy { it.id }
        val text = rooms.joinToString("|") { r -> "${r.id}:${r.lastMessage?.id}:${r.lastMessage?.editedAt}:${r.lastMessage?.deletedAt}:${r.members.size}" } +
            "#${settings.includeMedia}#${System.currentTimeMillis() / (7L * 24 * 3600 * 1000)}"
        return java.security.MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }.take(24)
    }

    /** Keep only the newest few of each kind of file in a destination. */
    private fun prune(t: BackupTarget) {
        val names = t.list().map { it.name }
        for (kind in listOf(names.filter { BackupNames.isCore(it) }, names.filter { BackupNames.isArchive(it) })) {
            for (old in BackupNames.stale(kind, settings.keep)) runCatching { t.delete(old) }
        }
    }

    /** The backups found in a destination, newest first. */
    suspend fun backupsIn(d: Destination): List<RemoteEntry> = withContext(Dispatchers.IO) {
        // On the server by its own clock: several devices write there, and the names carry each one's local time.
        target(d).list().filter { BackupNames.isCore(it.name) }.let { all ->
            if (d.kind == Destination.KIND_SERVER) all.sortedByDescending { it.modified } else all.sortedByDescending { it.name }
        }
    }

    suspend fun restoreFrom(d: Destination, name: String, passphrase: String?, password: String? = null): String {
        _activity.value = BackupActivity(true, "Reading the backup from ${d.label}\u2026", false)
        try {
            val bytes = withContext(Dispatchers.IO) {
                val file = File(workDir(), name)
                try { target(d).get(name, file); file.readBytes() } finally { file.delete() }
            }
            return apply(bytes, passphrase, password)
        } finally { _activity.value = null }
    }
}

/** A backup or a restore that is going on right now. */
data class BackupActivity(val restore: Boolean, val text: String, val canCancel: Boolean) {
    /** Steps done and in all, read from a step's own text ("Reading Kitchen (3 of 12)…"); 0 and 0 while the step has no count. */
    val done: Int get() = COUNT.find(text)?.groupValues?.get(1)?.toIntOrNull() ?: 0
    val total: Int get() = COUNT.find(text)?.groupValues?.get(2)?.toIntOrNull() ?: 0
    /** 0 to 1 when the step is counting, else null (the bar then just moves). */
    val fraction: Float? get() = if (total > 0) (done.toFloat() / total).coerceIn(0f, 1f) else null

    private companion object { val COUNT = Regex("""\((\d+) of (\d+)\)""") }
}
