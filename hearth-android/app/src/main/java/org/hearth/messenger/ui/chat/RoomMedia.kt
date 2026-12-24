package org.hearth.messenger.ui.chat

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import org.hearth.messenger.HearthApp
import org.hearth.messenger.data.Attachment
import org.hearth.messenger.data.Message
import org.hearth.messenger.data.RoomMediaItem

/** What a shared thing is, and so where it is listed and how it opens. The desktop app sorts them the same way (media.rs). */
enum class MediaKind {
    Photo, Video, Voice, Pdf, Text, File, Sticker;

    /** What the viewer moves through. */
    val visual get() = this == Photo || this == Video

    /** Files the viewer shows as pages or text. */
    val document get() = this == Pdf || this == Text

    companion object {
        fun of(name: String, mime: String): MediaKind {
            val n = name.lowercase()
            val m = mime.lowercase()
            return when {
                n.startsWith("sticker-") && m.startsWith("image/") -> Sticker
                m.startsWith("image/svg") -> File
                m.startsWith("image/") -> Photo
                org.hearth.messenger.data.isVideo(name, mime) -> Video
                m.startsWith("audio/") -> Voice
                m == "application/pdf" || n.endsWith(".pdf") -> Pdf
                m.startsWith("text/") || m == "application/json" || listOf(".txt", ".md", ".log", ".csv", ".json").any { n.endsWith(it) } -> Text
                else -> File
            }
        }
    }
}

/** What a sealed file really is: the real type is kept inside its envelope. */
fun realMime(app: HearthApp, a: Attachment): String =
    (if (a.encrypted != 0 && a.envelope.isNotBlank()) app.e2ee.mimeOf(a.envelope) else null) ?: a.mime

fun kindOf(app: HearthApp, a: Attachment): MediaKind = MediaKind.of(a.filename, realMime(app, a))

/** An attachment of a message, as the room's media list has it. */
fun Message.shared(a: Attachment) = RoomMediaItem(a.id, a.filename, a.mime, a.size, a.width, a.height, a.encrypted, a.envelope, createdAt, id, userId)

/** The file itself, opened with the chat's key when it was sent encrypted; null when this phone does not have the key. */
suspend fun clearBytes(app: HearthApp, a: Attachment, roomId: String, onProgress: ((Long, Long) -> Unit)? = null): ByteArray? = withContext(Dispatchers.IO) {
    val bytes = app.api.downloadAttachment(a.id, onProgress)
    if (a.encrypted == 0) bytes else app.e2ee.openFile(roomId, a.envelope, bytes)
}

/** Everything shared in a chat, newest first, a page at a time. The browser and the viewer it opens share one. */
class RoomMedia(private val app: HearthApp, private val roomId: String) {
    var items by mutableStateOf<List<RoomMediaItem>>(emptyList())
        private set
    var more by mutableStateOf(true)
        private set
    var busy by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set

    suspend fun load() {
        if (busy || !more) return
        busy = true
        failed = false
        try {
            val page = app.api.roomMedia(roomId, items.lastOrNull()?.createdAt)
            val have = items.mapTo(HashSet()) { it.id }
            items = items + page.filter { it.id !in have }
            more = page.size >= PAGE
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            failed = true
        } finally {
            busy = false
        }
    }

    private companion object {
        const val PAGE = 60
    }
}

/** "Show in chat": the message a chat should scroll to when it is on screen again. */
object ShowInChat {
    class Ask(val roomId: String, val messageId: String)

    val asked = MutableStateFlow<Ask?>(null)
}
