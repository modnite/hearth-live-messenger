package org.hearth.messenger.data

/**
 * What is held of a chat while someone reads it. Two stretches at most, each without holes: the newest messages, where live ones are added,
 * and the stretch on screen when the reader has scrolled so far up that it no longer touches the newest ones. Neither grows past [KEEP]: what
 * is added at one end pushes out what is furthest away at the other. The desktop does the same (reading.rs).
 */
data class Held(
    val newest: List<Message> = emptyList(),
    /** The newest messages go back to the first one of the chat. */
    private val newestFromStart: Boolean = false,
    private val past: List<Message>? = null,
    private val pastFromStart: Boolean = false,
) {
    /** The messages on screen, oldest first. */
    val shown: List<Message> get() = past ?: newest
    /** The reader is further back than the newest messages: new ones are held, but not among those on screen. */
    val inPast: Boolean get() = past != null
    /** What is on screen goes back to the first message of the chat. */
    val fromStart: Boolean get() = if (past != null) pastFromStart else newestFromStart

    fun toNewest() = copy(past = null, pastFromStart = false)

    /** Lets go of the oldest of the newest messages. */
    fun trimmed(keep: Int) = if (newest.size <= keep) this else copy(newest = newest.takeLast(keep), newestFromStart = false)

    /** The chat went off the screen: only the newest few stay, so it opens at once the next time. */
    fun closed() = toNewest().trimmed(CHUNK)

    fun added(message: Message) = copy(newest = merge(newest, listOf(message)))

    fun changed(id: String, f: (Message) -> Message): Held {
        fun List<Message>.changed() = if (none { it.id == id }) this else map { if (it.id == id) f(it) else it }
        return copy(newest = newest.changed(), past = past?.changed())
    }

    fun without(id: String) = copy(newest = newest.filterNot { it.id == id }, past = past?.filterNot { it.id == id })

    /**
     * The newest page from the server. When it does not reach back to what is held, too much was missed in between: the old messages stay only
     * for whoever is reading them.
     */
    fun withNewest(page: List<Message>, more: Boolean, onScreen: Boolean): Held {
        val first = page.firstOrNull() ?: return this
        val old = newest.takeWhile { it.createdAt < first.createdAt }
        if (old.isEmpty() || !more || newest.any { it.id == first.id }) return copy(newest = merge(newest, page), newestFromStart = !more || (newestFromStart && newest.isNotEmpty()))
        val rest = merge(newest.drop(old.size), page)
        return if (onScreen && past == null) Held(rest, false, old, newestFromStart) else copy(newest = rest, newestFromStart = false)
    }

    /** A page from before the oldest message on screen. */
    fun withOlder(page: List<Message>, more: Boolean): Held {
        val all = merge(page, shown)
        return when {
            past != null -> copy(past = all.take(KEEP), pastFromStart = !more)
            all.size <= KEEP -> copy(newest = all, newestFromStart = !more)
            // the reader leaves the newest messages behind
            else -> trimmed(CHUNK).copy(past = all.take(KEEP), pastFromStart = !more)
        }
    }

    /** A page from after the newest message on screen, while that is in the past. */
    fun withNewer(page: List<Message>, more: Boolean): Held {
        val all = merge(past ?: return this, page)
        return joined(all, pastFromStart, more) ?: copy(past = all.takeLast(KEEP), pastFromStart = pastFromStart && all.size <= KEEP)
    }

    /** The stretch around one message, to show it. */
    fun at(page: List<Message>, older: Boolean, newer: Boolean): Held = joined(page, !older, newer) ?: copy(past = page, pastFromStart = !older)

    /** One stretch of the two when they touch, or null. */
    private fun joined(stretch: List<Message>, fromStart: Boolean, more: Boolean): Held? {
        val end = stretch.lastOrNull() ?: return toNewest()
        val start = newest.firstOrNull()
        if (more && (start == null || end.createdAt < start.createdAt)) return null
        val goesBack = if (start == null || stretch.first().createdAt < start.createdAt) fromStart else newestFromStart
        return Held(merge(stretch, newest), goesBack).trimmed(KEEP)
    }

    companion object {
        /** How many messages are fetched at a time, and how many stay of a chat that is closed. */
        const val CHUNK = 50
        /** The most that is held of one stretch. */
        const val KEEP = 200

        /** [b] wins where both have a message. */
        fun merge(a: List<Message>, b: List<Message>): List<Message> = (a + b).associateBy { it.id }.values.sortedBy { it.createdAt }
    }
}
