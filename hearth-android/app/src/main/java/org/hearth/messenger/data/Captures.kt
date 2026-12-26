package org.hearth.messenger.data

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/**
 * Photos and videos taken from a chat. The camera writes into a file of ours; before anything is sent it is moved to the phone's gallery, so an app that
 * is stopped, updated or loses its connection while sending never takes the only copy with it.
 */
object Captures {
    private const val PREFIX = "capture-"
    /** A file written to this recently may still be in the camera's hands. */
    private const val SETTLED_MS = 60_000L
    private val lock = Mutex()
    /** Where a file went, for a camera answer that comes after [keepLeftovers] already moved it. */
    private val moved = HashMap<String, Uri>()

    /** Not the cache: the phone may empty that when it runs out of space. */
    private fun folder(context: Context) = File(context.filesDir, "captures")

    fun newFile(context: Context, video: Boolean, now: Long = System.currentTimeMillis()): File =
        File(folder(context).also { it.mkdirs() }, PREFIX + now + if (video) ".mp4" else ".jpg")

    fun uriOf(context: Context, file: File): Uri = FileProvider.getUriForFile(context, context.packageName + ".files", file)

    /** Up to Android 9 the gallery's folders need a permission; from 10 on an app may always add to them. */
    val permissions: Array<String> =
        if (Build.VERSION.SDK_INT >= 29) arrayOf(Manifest.permission.CAMERA)
        else arrayOf(Manifest.permission.CAMERA, Manifest.permission.WRITE_EXTERNAL_STORAGE)

    private fun mayAdd(context: Context) = Build.VERSION.SDK_INT >= 29 ||
        ContextCompat.checkSelfPermission(context, Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

    /** Move one to the gallery and say where it is now. Null when that could not be done: the file is then still where it was. */
    suspend fun keep(context: Context, file: File): Uri? = withContext(Dispatchers.IO) {
        lock.withLock {
            moved[file.path] ?: try {
                move(context, file).also { moved[file.path] = it }
            } catch (e: Exception) {
                Log.w("Hearth", "could not save ${file.name} to the gallery", e)
                null
            }
        }
    }

    /** Whatever an earlier run left behind, from a send that was cut off or from versions that never saved them. Returns how many were saved. */
    suspend fun keepLeftovers(context: Context, now: Long = System.currentTimeMillis()): Int = withContext(Dispatchers.IO) {
        if (!mayAdd(context)) return@withContext 0
        listOf(folder(context), File(context.cacheDir, "shared"))
            .flatMap { it.listFiles().orEmpty().toList() }
            .filter { it.name.startsWith(PREFIX) && now - it.lastModified() > SETTLED_MS }
            .count { file ->
                // The camera was opened and closed again without taking anything.
                if (file.length() == 0L) { file.delete(); false } else keep(context, file) != null
            }
    }

    private fun move(context: Context, file: File): Uri {
        val size = file.length()
        if (size == 0L) throw IOException("nothing in it")
        val video = file.extension == "mp4"
        val taken = file.name.removePrefix(PREFIX).substringBefore('.').toLongOrNull() ?: file.lastModified()
        val name = "Hearth-" + SimpleDateFormat("yyyyMMdd-HHmmss-SSS", Locale.US).format(Date(taken)) + "." + file.extension
        val folder = if (video) Environment.DIRECTORY_MOVIES else Environment.DIRECTORY_PICTURES
        val about = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, if (video) "video/mp4" else "image/jpeg")
            put("datetaken", taken)
            if (Build.VERSION.SDK_INT >= 29) {
                put(MediaStore.MediaColumns.RELATIVE_PATH, "$folder/Hearth")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            } else @Suppress("DEPRECATION") {
                val dir = File(Environment.getExternalStoragePublicDirectory(folder), "Hearth").also { it.mkdirs() }
                put(MediaStore.MediaColumns.DATA, File(dir, name).path)
            }
        }
        val resolver = context.contentResolver
        val table = if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        val uri = resolver.insert(table, about) ?: throw IOException("the gallery took no new entry")
        try {
            val copied = (resolver.openFileDescriptor(uri, "w") ?: throw IOException("the gallery gave no file")).use { to ->
                FileInputStream(file).use { from ->
                    val out = FileOutputStream(to.fileDescriptor)
                    from.copyTo(out).also { out.flush(); to.fileDescriptor.sync() }
                }
            }
            val there = resolver.openFileDescriptor(uri, "r")?.use { it.statSize }
            if (copied != size || there != size) throw IOException("$copied copied and $there there, of $size bytes")
            if (Build.VERSION.SDK_INT >= 29) resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (e: Exception) {
            runCatching { resolver.delete(uri, null, null) }
            throw e
        }
        // Only now is ours the second copy.
        file.delete()
        return uri
    }
}
