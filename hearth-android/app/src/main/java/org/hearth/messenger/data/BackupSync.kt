package org.hearth.messenger.data

import java.io.File
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.hearth.messenger.HearthApp

/**
 * One backup per account, shared by every client. Signing in with a password puts it back without being asked: the keys that open the encrypted
 * chats, files and voice notes, and on a new phone the settings, stickers and GIFs. Messages and attachments themselves live on the server, so
 * with the keys in hand every client shows the same content.
 *
 * It is the ordinary version 3 backup file, kept on the Hearth server and sealed under a random key that only the account password opens, so the
 * server cannot read it. Each client changes only its own part: the table is in desktop/hearth-core/src/backup_sync.rs, which does the same.
 */
class BackupSync(private val app: HearthApp, private val backup: BackupService) {
    enum class SignIn { Restored, Fresh, NeedsEarlierPassword, Off }
    enum class Saved { Written, Current, CannotOpen, NoPassword, Off }

    /** What the line under the list and the sync row on the backup page say. */
    enum class Now { Idle, Restoring, RestoreFailed, Syncing }

    private val _now = MutableStateFlow(Now.Idle)
    val now: StateFlow<Now> = _now.asStateFlow()

    /** Why the last sync did not work, or null. */
    private val _failed = MutableStateFlow<String?>(null)
    val failed: StateFlow<String?> = _failed.asStateFlow()

    /** The password just typed, until its backup is back: "Try again" needs it. */
    private var password: String? = null

    private val settings get() = backup.settings
    private val gate = Mutex()
    private var job: Job? = null

    private class Opened(val content: JsonObject, val key: BackupKey, val envelope: JsonObject?)

    private fun target() = ServerTarget(app.client, app.store.server, Destination("sync", Destination.KIND_SERVER, "your Hearth server", app.store.server))

    /** This phone's key for the person signed in. A key left by someone else who used this phone is dropped. */
    private fun ownKey(): BackupKey? {
        val me = app.store.userId
        if (settings.localOwner.isNotEmpty() && settings.localOwner != me) settings.forgetLocal()
        settings.localOwner = me
        return settings.localKey()
    }

    private suspend fun newest(): ByteArray? = withContext(Dispatchers.IO) {
        val t = target()
        val entry = t.list().filter { BackupNames.isCore(it.name) }.maxByOrNull { it.modified } ?: return@withContext null
        val file = File(app.cacheDir, "sync-" + UUID.randomUUID())
        try { t.get(entry.name, file); file.readBytes() } finally { file.delete() }
    }

    /** Open with this phone's own key, with the password, or (older ones) with the key the server keeps for the account. */
    private suspend fun open(file: ByteArray, password: String?): Opened = withContext(Dispatchers.Default) {
        val envelope = BackupFormat.envelopeOf(file)
        val sealedWith = BackupFormat.keyIdOf(file)
        val key = ownKey()?.takeIf { it.id == sealedWith } ?: when {
            envelope != null && password != null -> BackupKey.of(PasswordWrap.unwrap(envelope, password))
            envelope == null && sealedWith != null -> app.api.backupKey().let { BackupKey(java.util.Base64.getDecoder().decode(it.key), it.id) }
            else -> null
        }
        val content = HearthJson.parseToJsonElement(BackupFormat.open(file, password, key?.bytes, key?.id, null)).jsonObject
        // The server's own key is never used for the shared backup: it is sealed so that the server cannot open it.
        Opened(content, if (envelope != null && key != null) key else BackupKey.of(ByteArray(32).also(java.security.SecureRandom()::nextBytes)), envelope)
    }

    /** Right after signing in with [password] (or joining): puts the backup back in the background, asking only when the password does not open it. */
    fun afterSignIn(password: String) {
        job?.cancel()
        this.password = password
        _now.value = Now.Idle
        _failed.value = null
        job = app.scope.launch(Dispatchers.Default) {
            for (wait in longArrayOf(0, 15_000, 60_000)) {
                delay(wait)
                val found = try { signedIn(password) } catch (e: CancellationException) { throw e } catch (e: Exception) { _now.value = Now.RestoreFailed; continue }
                this@BackupSync.password = null
                _now.value = Now.Idle
                if (found == SignIn.NeedsEarlierPassword) backup.firstLoginOffer.value = password
                return@launch
            }
            // The server did not answer: at least put the key under the password, for the next save.
            runCatching { backup.adoptPassword(password, false) }
        }
    }

    /** "Try again" in the line under the list. */
    fun restoreAgain() { password?.let { afterSignIn(it) } }

    /** This phone's settings are already this account's: a sign-in leaves them as they are. */
    private fun settingsHere(me: String) = settings.settingsHere(me) || app.prefs.settingsOf == me

    private fun noteSettingsHere(me: String) {
        settings.noteSettingsHere(me)
        if (app.prefs.settingsOf != me) app.prefs.settingsOf = me
    }

    suspend fun signedIn(password: String): SignIn {
        if (!settings.syncOn) { ownKey(); backup.adoptPassword(password, false); return SignIn.Off }
        val found = gate.withLock {
            ownKey()
            val file = try { newest() } catch (e: BackupException) {
                // This server keeps no backups; the key is still put under the password for the other places.
                if (app.api.serverInfoAt(app.store.server).features["backups"] == true) throw e
                backup.adoptPassword(password, false)
                return SignIn.Off
            }
            if (file == null) { backup.adoptPassword(password, false); false } else {
                _now.value = Now.Restoring
                val shown = System.nanoTime()
                val o = try { open(file, password) } catch (e: BackupException) {
                    if (e.needsPassword || e.needsPassphrase) return SignIn.NeedsEarlierPassword
                    throw e
                }
                val me = app.store.userId
                backup.putBack(o.content, settingsToo = !settingsHere(me))
                noteSettingsHere(me)
                // Already under this password: keep its envelope, so signing in does not write the same backup again.
                if (o.envelope != null && runCatching { PasswordWrap.unwrap(o.envelope, password) }.isSuccess) settings.setLocal(o.key, o.envelope, isNew = false)
                else settings.setLocal(o.key, PasswordWrap.wrap(o.key.bytes, password))
                app.store.restoreOffered = true
                stay(shown)
                true
            }
        }
        // What was there is back; a save that fails is tried again the next time the app is opened.
        runCatching { save() }
        return if (found) SignIn.Restored else SignIn.Fresh
    }

    /** The earlier password opened the backup, or the person chose to go on without it ([fresh]): from here on it is under [password]. */
    fun settled(password: String, fresh: Boolean) {
        app.scope.launch(Dispatchers.Default) {
            runCatching {
                backup.adoptPassword(password, false)
                if (fresh) gate.withLock { write(JsonObject(emptyMap())) } else save()
            }
        }
    }

    /** The account password was changed here: the backup goes under the new one. */
    suspend fun passwordChanged(password: String) {
        ownKey()
        backup.adoptPassword(password, false)
        save()
    }

    /** Once a day at most, when the app comes to the front. */
    fun daily() {
        if (!app.store.signedIn || System.currentTimeMillis() - settings.syncAt(app.store.userId) < 20 * 3600_000L || job?.isActive == true) return
        syncNow()
    }

    /** Save now, saying so on the backup page. */
    fun syncNow() {
        if (!app.store.signedIn || !settings.syncOn || job?.isActive == true) return
        job = app.scope.launch(Dispatchers.Default) {
            _failed.value = null
            _now.value = Now.Syncing
            val shown = System.nanoTime()
            val why = try { save(); null } catch (e: CancellationException) { throw e } catch (e: java.io.IOException) { "Couldn't reach the server" } catch (e: Exception) { (e.message ?: "The sync didn't finish").trimEnd('.') }
            stay(shown)
            _now.value = Now.Idle
            _failed.value = why
        }
    }

    /** The work takes well under a second; what is shown stays long enough to be read. */
    private suspend fun stay(shown: Long) = delay(1000 - (System.nanoTime() - shown) / 1_000_000)

    /** Bring the server's copy up to date, if syncing is on. A backup this phone cannot open is left alone, never buried under a newer one. */
    suspend fun save(): Saved {
        if (!settings.syncOn) return Saved.Off
        return gate.withLock {
            if (ownKey() == null || settings.envelope == null) return@withLock Saved.NoPassword
            var base = JsonObject(emptyMap())
            newest()?.let { file ->
                val o = try { open(file, null) } catch (e: BackupException) { return@withLock Saved.CannotOpen }
                if (!settings.envelopeIsNew && o.envelope != null) {
                    // The password was changed on another device: its envelope is the one that opens now.
                    if (o.envelope != settings.envelope) settings.setLocal(o.key, o.envelope, isNew = false)
                    if (backup.content(o.content) == o.content) {
                        settings.setSyncAt(app.store.userId, System.currentTimeMillis())
                        noteSettingsHere(app.store.userId)
                        return@withLock Saved.Current
                    }
                }
                base = o.content
            }
            write(base)
            Saved.Written
        }
    }

    /** The newest shared backup's content, so a backup made on this phone's own schedule carries the other clients' parts too. */
    suspend fun othersPart(): JsonObject = runCatching { newest()?.let { open(it, null).content } }.getOrNull() ?: JsonObject(emptyMap())

    private suspend fun write(base: JsonObject) = withContext(Dispatchers.IO) {
        val key = ownKey() ?: return@withContext
        val now = System.currentTimeMillis()
        val file = File(app.cacheDir, "sync-" + UUID.randomUUID())
        val t = target()
        try { file.writeBytes(backup.make(key, base)); t.put(BackupNames.core(now), file) } finally { file.delete() }
        settings.envelopeIsNew = false
        settings.setSyncAt(app.store.userId, now)
        noteSettingsHere(app.store.userId)
        // Never fewer than a person's own schedule may want to keep.
        runCatching { for (old in t.list().filter { BackupNames.isCore(it.name) }.sortedByDescending { it.modified }.drop(30)) t.delete(old.name) }
    }
}
