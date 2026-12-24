package org.hearth.messenger.ui.send

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.hearth.messenger.data.Clip

enum class EditTool { Crop, Draw, Text, Hide }
enum class Pen { Pen, Marker, Arrow, Box, Ring }

/** One photo, video or file waiting to go. */
class Outgoing(val uri: Uri, val mime: String, val name: String) {
    val photo = mime.startsWith("image/")
    val video = mime.startsWith("video/")
    /** A picture that moves keeps its movement: it goes as it is. */
    val editable = photo && mime != "image/gif"

    /** A small copy for the strip, and for a video the frame it shows. */
    var thumb by mutableStateOf<Picture?>(null)
    /** What is on screen, also halfway through a stroke; [history] has the finished steps. */
    var live by mutableStateOf<PhotoEdit?>(null)
    private var history by mutableStateOf<EditHistory?>(null)
    var canUndo by mutableStateOf(false); private set
    var canRedo by mutableStateOf(false); private set
    val edited get() = live?.untouched == false

    /** A video's length in milliseconds, the part of it that goes, and small frames for its film strip. */
    var length by mutableLongStateOf(0L); private set
    var clip by mutableStateOf<Clip?>(null)
    val film = mutableStateListOf<Bitmap>()
    val trimmed get() = clip.let { it != null && (it.from > 0 || it.to < length) }
    /** What the video is cut to, or null when it goes whole and with its sound. */
    val cut get() = clip?.takeIf { trimmed || it.mute }
    fun ready(ms: Long) { if (clip == null) { length = ms; clip = Clip(0, ms, false) } }

    fun ready(w: Float, h: Float) { if (live == null) { val e = PhotoEdit(w, h); live = e; history = EditHistory(e) } }
    private fun look() { live = history?.now; canUndo = history?.canUndo == true; canRedo = history?.canRedo == true }
    fun commit() { live?.let { history?.push(it) }; look() }
    fun undo() { history?.undo(); look() }
    fun redo() { history?.redo(); look() }
    fun mark() = history?.copy()
    fun back(to: EditHistory?) { if (to != null) { history = to; look() } }

    companion object {
        fun of(context: Context, uri: Uri): Outgoing {
            val name = runCatching {
                context.contentResolver.query(uri, null, null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { c.getString(it) } else null
                }
            }.getOrNull()
            return Outgoing(uri, context.contentResolver.getType(uri).orEmpty(), name ?: "File")
        }
    }
}

/** One waiting thing on its way: a photo with its edits drawn in, a video cut to its clip, both at [quality]; files and moving pictures as they are. */
suspend fun org.hearth.messenger.data.Repository.sendOutgoing(
    context: Context, roomId: String, item: Outgoing, caption: String, quality: org.hearth.messenger.data.Quality, font: android.graphics.Typeface,
    onFullSize: () -> Unit, onProgress: (Long, Long) -> Unit,
) {
    val edit = item.live?.takeIf { item.edited }
    if (edit == null) { sendUri(roomId, item.uri, caption, quality, item.cut, onFullSize, onProgress); return }
    // Never the original instead: something may have been cut off or covered for a reason.
    val bytes = renderEdited(context, item.uri, edit, quality, font) ?: throw org.hearth.messenger.data.ApiException(0, "${item.name} could not be edited, so it was not sent.")
    sendBytes(roomId, bytes, item.name.substringBeforeLast('.', item.name) + ".jpg", "image/jpeg", caption, onProgress)
}
