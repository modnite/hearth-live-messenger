package org.hearth.messenger.data

import android.content.Context
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import java.io.File
import okhttp3.OkHttpClient

/** A place backups are kept, as far as backing up needs it: put a file, see what is there, fetch one, delete one. */
interface BackupTarget {
    val label: String
    fun put(name: String, file: File)
    fun list(): List<RemoteEntry>
    fun get(name: String, to: File)
    fun delete(name: String)

    /**
     * Where the pictures and files of the chats are kept in this place: each once, by its id, shared by every archive, so a backup only
     * sends what is new. A folder named [MEDIA] inside it (on the Hearth server, whose folder is flat, files named [MEDIA]-<id>).
     */
    fun media(): BackupTarget

    /** Run [block] with one connection held open for all its calls (FTP and SFTP; elsewhere every call is cheap already). */
    fun <T> batch(block: () -> T): T = block()

    companion object { const val MEDIA = StoredNames.MEDIA }
}

/** Files named with a prefix in another place, seen as a place of their own. */
class PrefixTarget(private val base: BackupTarget, private val prefix: String) : BackupTarget {
    override val label get() = base.label
    override fun put(name: String, file: File) = base.put(prefix + name, file)
    override fun list() = base.list().filter { it.name.startsWith(prefix) }.map { it.copy(name = it.name.removePrefix(prefix)) }
    override fun get(name: String, to: File) = base.get(prefix + name, to)
    override fun delete(name: String) = base.delete(prefix + name)
    override fun media() = this
}

/**
 * A folder the person chose with Android's folder picker. That reaches this phone's storage, an SD card, a USB drive, and anything a storage
 * app exposes to Android (network shares through an SMB or NFS app, cloud drives), without the backup knowing which.
 */
class FolderTarget(private val context: Context, private val destination: Destination, private val sub: String = "") : BackupTarget {
    override val label get() = destination.label
    private fun top(): DocumentFile = DocumentFile.fromTreeUri(context, Uri.parse(destination.uri))?.takeIf { it.exists() && it.canWrite() }
        ?: throw BackupException("The folder \"${destination.label}\" cannot be reached. Choose it again in the backup settings.")

    // Android's folder access answers "is this file here?" by listing the whole folder, so the listing is read once and kept up to date here.
    private var dirCache: DocumentFile? = null
    private var kids: MutableMap<String, DocumentFile>? = null

    @Synchronized private fun root(): DocumentFile = dirCache ?: run {
        val t = top()
        if (sub.isEmpty()) t else t.findFile(sub)?.takeIf { it.isDirectory } ?: t.createDirectory(sub)
            ?: throw BackupException("Could not make the folder $sub in \"${destination.label}\".")
    }.also { dirCache = it }

    @Synchronized private fun children(): MutableMap<String, DocumentFile> =
        kids ?: root().listFiles().filter { it.isFile && it.name != null }.associateBy { it.name!! }.toMutableMap().also { kids = it }

    override fun put(name: String, file: File) {
        val dir = root()
        synchronized(this) { children().remove(name) }?.delete()
        val mime = if (name.endsWith(".zip")) "application/zip" else "application/octet-stream"
        val target = dir.createFile(mime, name) ?: throw BackupException("Could not create a file in \"${destination.label}\".")
        context.contentResolver.openOutputStream(target.uri, "wt")?.use { out -> file.inputStream().use { it.copyTo(out) } }
            ?: throw BackupException("Could not write to \"${destination.label}\".")
        synchronized(this) { children()[target.name ?: name] = target }
    }
    override fun list(): List<RemoteEntry> = synchronized(this) { children().values.toList() }.mapNotNull { f -> f.name?.let { RemoteEntry(it, f.lastModified(), f.length()) } }
    override fun get(name: String, to: File) {
        val f = synchronized(this) { children()[name] } ?: throw BackupException("$name is not in \"${destination.label}\" any more.")
        context.contentResolver.openInputStream(f.uri)?.use { input -> to.outputStream().use { input.copyTo(it) } } ?: throw BackupException("Could not read $name.")
    }
    override fun delete(name: String) { synchronized(this) { children().remove(name) }?.delete() }
    override fun media(): BackupTarget = FolderTarget(context, destination, BackupTarget.MEDIA)
}

/** A WebDAV or Nextcloud folder. No cookies: the sign-in cookie of the Hearth server must never travel to another server. */
class DavTarget(private val client: OkHttpClient, private val destination: Destination, private val makeFolder: Boolean = false) : BackupTarget {
    private val dav = WebDav(client.newBuilder().cookieJar(okhttp3.CookieJar.NO_COOKIES).build(), destination.uri, destination.user, destination.pass)
    override val label get() = destination.label
    private val ready by lazy { if (makeFolder) dav.makeFolder(); true }
    override fun put(name: String, file: File) { check(ready); dav.put(name, file) }
    override fun list(): List<RemoteEntry> { check(ready); return dav.list() }
    override fun get(name: String, to: File) = dav.get(name, to)
    override fun delete(name: String) = dav.delete(name)
    override fun media(): BackupTarget = DavTarget(client, destination.copy(uri = destination.uri.trim().trimEnd('/') + "/" + BackupTarget.MEDIA), makeFolder = true)
}
