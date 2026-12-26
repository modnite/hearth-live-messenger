package org.hearth.messenger.data

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/*
 * "Mira is sending a photo…": telling the others in a chat that something is on its way, and the words for it when they do.
 * The desktop (sending.rs) and web apps (sending.ts) do the same.
 */

const val RECORDING = "recording"

/** The server's word for a file. */
fun sendingKind(name: String, mime: String, size: Long): String {
    val type = realType(name, mime, size)
    return when {
        type == "image/gif" -> "gif"
        type.startsWith("image/") -> "photo"
        type.startsWith("video/") -> "video"
        type.startsWith("audio/") -> if (isRecording(name)) "voice" else "sound"
        else -> "file"
    }
}

/** What someone is doing, after "is". A word this app doesn't know yet is a file. */
fun doing(what: String): String = when (what) {
    RECORDING -> "recording a voice note"
    "voice" -> "sending a voice note"
    "photo" -> "sending a photo"
    "gif" -> "sending a GIF"
    "video" -> "sending a video"
    "sound" -> "sending a sound file"
    else -> "sending a file"
}

/** The line under the messages: who (by name) is sending what, then who is typing. Null when nobody does anything. */
fun busyLine(sending: List<Pair<String, String>>, typing: List<String>): String? {
    val parts = mutableListOf<String>()
    if (sending.size == 1) parts += "${sending[0].first} is ${doing(sending[0].second)}…"
    else if (sending.isNotEmpty()) {
        val what = sending.map { it.second }.distinct().singleOrNull()
        parts += sending.joinToString(" and ") { it.first } + " are " + (if (what != null) doing(what) else "sending files") + "…"
    }
    if (typing.isNotEmpty()) parts += typing.first() + " is typing…"
    return parts.joinToString(" ").ifEmpty { null }
}

/** What this phone is sending, per chat. The newest thing counts; when it ends, one still going shows again. */
class OnItsWay(private val scope: CoroutineScope, private val say: (roomId: String, what: String?) -> Unit) {
    private class Thing(val what: String)
    private val rooms = HashMap<String, MutableList<Thing>>()
    private var repeat: Job? = null

    /** Call the answer when it is sent, cancelled or failed; more than once does no harm. */
    @Synchronized
    fun start(roomId: String, what: String): () -> Unit {
        val thing = Thing(what)
        rooms.getOrPut(roomId) { mutableListOf() }.add(thing)
        say(roomId, what)
        if (repeat == null) repeat = scope.launch { while (true) { delay(REPEAT_MS); again() } }
        return { end(roomId, thing) }
    }

    @Synchronized
    private fun again() = rooms.forEach { (room, list) -> say(room, list.last().what) }

    @Synchronized
    private fun end(roomId: String, thing: Thing) {
        val list = rooms[roomId] ?: return
        if (!list.remove(thing)) return
        if (list.isEmpty()) rooms.remove(roomId)
        say(roomId, list.lastOrNull()?.what)
        if (rooms.isEmpty()) { repeat?.cancel(); repeat = null }
    }

    companion object {
        /** Said again this often while it lasts. */
        const val REPEAT_MS = 5_000L
        /** Without a repeat the notice goes away by itself. */
        const val FADES_MS = 15_000L
    }
}
