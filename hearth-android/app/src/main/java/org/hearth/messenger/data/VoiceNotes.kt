package org.hearth.messenger.data

/** Voice notes can be switched off per account (the server keeps the choice): then nobody sends me one, and I send none. */
val User.voiceNotesOff get() = (voiceNotesOffSince ?: 0) > 0

/** False with a server too old to know about this: there is no switch then. */
val User.canSwitchVoiceNotes get() = voiceNotesOffSince != -1L

object VoiceNotes {
    /** By the name, as on the server: a sealed recording carries no type of its own, so the type only rules out pictures and videos. */
    fun isOne(a: Attachment) = isRecording(a.filename) && !a.mime.startsWith("image/") && !a.mime.startsWith("video/")

    /** A voice note that reached me in a group while I have them off: a line in the chat, not a player. What came before that moment still plays. */
    fun hidden(a: Attachment, from: String, at: Long, me: User?) =
        me != null && me.voiceNotesOff && from != me.id && at >= (me.voiceNotesOffSince ?: 0) && isOne(a)

    /** Nothing but voice notes I don't take. */
    fun hidden(m: Message, me: User?) = m.body.isEmpty() && m.attachments.isNotEmpty() && m.attachments.all { hidden(it, m.userId, m.createdAt, me) }

    /** Who among [others] has them off, as the line the chat shows; null when nobody has. */
    fun offLine(others: List<User>): String? {
        val names = others.filter { it.voiceNotesOff }.map { it.displayName }
        return when (names.size) {
            0 -> null
            1 -> "${names[0]} has voice notes turned off."
            else -> "${names.dropLast(1).joinToString(", ")} and ${names.last()} have voice notes turned off."
        }
    }
}
