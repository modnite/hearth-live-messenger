package org.hearth.messenger.call

/** What is known about someone's camera right now. */
sealed interface CameraNow<out T> {
    data class On<T>(val track: T) : CameraNow<T>
    /** Announced, but nothing has arrived yet. */
    data object Coming : CameraNow<Nothing>
    /** Still there, switched off by the person. */
    data object Muted : CameraNow<Nothing>
    data object None : CameraNow<Nothing>
}

/**
 * Someone's camera can be sent anew in the middle of a call: their app picks another way to send it when their line changes. The old picture
 * stops then, and the new one takes a second or two. This keeps the old one for that long, so their camera doesn't seem to go off and on.
 *
 * The same rule and times are in the web app (heldCamera.ts) and the desktop app (hearth-call, lib.rs): change all three together.
 */
class HeldCameras<T> {
    private class Seen<T>(val track: T, var gone: Long?)
    /** [again] is in how many ms to ask again, when a held picture is shown. */
    data class Shown<T>(val track: T?, val again: Long? = null)

    private val seen = HashMap<String, Seen<T>>()

    @Synchronized fun look(id: String, now: Long, camera: CameraNow<T>): Shown<T> {
        if (camera is CameraNow.On) {
            seen[id] = Seen(camera.track, null)
            return Shown(camera.track)
        }
        val last = seen[id] ?: return Shown(null)
        val gone = last.gone ?: now.also { last.gone = it }
        val left = (if (camera == CameraNow.Coming) COMING_MS else GONE_MS) - (now - gone)
        if (camera == CameraNow.Muted || left <= 0) {
            seen.remove(id)
            return Shown(null)
        }
        return Shown(last.track, left)
    }

    /** My own line is gone: nothing is known in that time, so it doesn't count. */
    @Synchronized fun renew() { seen.values.forEach { it.gone = null } }

    /** Forgets everyone who is no longer in the call. */
    @Synchronized fun keepOnly(ids: Set<String>) { seen.keys.retainAll(ids) }

    companion object {
        /** A camera that is gone for longer than this was turned off. */
        const val GONE_MS = 2_000L
        /** A new camera was announced: its picture gets longer to arrive. */
        const val COMING_MS = 5_000L
    }
}

/** Someone whose line changes leaves the call for a moment and comes straight back. They keep their place and their picture for that long. */
class HeldPeople<P : Any>(private val id: (P) -> String) {
    private class Seen<P>(var person: P, var gone: Long?)
    data class Shown<P>(val people: List<P>, val again: Long? = null)

    private val seen = LinkedHashMap<String, Seen<P>>()

    @Synchronized fun renew() { seen.values.forEach { it.gone = null } }
    @Synchronized fun clear() { seen.clear() }

    /** Who to show, given who is in the call now. [Shown.again] is in how many ms to ask again. */
    @Synchronized fun look(now: Long, here: List<P>): Shown<P> {
        for (p in here) seen.getOrPut(id(p)) { Seen(p, null) }.let { it.person = p; it.gone = null }
        val present = here.mapTo(HashSet(), id)
        var again: Long? = null
        val each = seen.entries.iterator()
        while (each.hasNext()) {
            val (who, s) = each.next()
            if (who in present) continue
            val left = HeldCameras.GONE_MS - (now - (s.gone ?: now.also { s.gone = it }))
            if (left <= 0) each.remove() else again = minOf(again ?: left, left)
        }
        return Shown(seen.values.map { it.person }, again)
    }
}
