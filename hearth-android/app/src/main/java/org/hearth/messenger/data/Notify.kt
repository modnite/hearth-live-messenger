package org.hearth.messenger.data

/**
 * Whether a message in this chat should make a sound or raise a notice for me.
 *
 * Two separate things decide it. The mute is a moment that ends by itself; the notify level is a
 * standing choice. A chat with level "none" is silent even while the chat is open, "mentions" only
 * fires when the text names me, and an encrypted body cannot be read here — so it counts as a
 * mention rather than being guessed away.
 */
fun Room.reachesMe(
    mentionedMe: Boolean,
    now: Long = System.currentTimeMillis(),
): Boolean {
    val muted = mutedUntil != null && (mutedUntil == MUTED_FOREVER || mutedUntil > now)
    if (muted) return false
    return when (notifyLevel) {
        "none" -> false
        "mentions" -> encrypted || mentionedMe
        else -> true
    }
}

/** Muted with no end, as the server puts it on the wire. */
const val MUTED_FOREVER: Long = -1L

/** Does this text name me — handle or display name, whatever the case, ignoring one-letter names? */
fun mentionsMe(body: String?, me: User?): Boolean {
    if (body.isNullOrBlank() || me == null) return false
    val text = body.lowercase()
    return listOf(me.username, me.displayName)
        .filter { it.trim().length > 1 }
        .any { text.contains(it.trim().lowercase()) }
}
