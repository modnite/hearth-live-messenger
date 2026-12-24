package org.hearth.messenger.data

/** A line in a chat saying someone nudged. Several from one person are one line with a count. */
class NudgeNote(val id: String, val who: String, val text: String, val at: Long, val count: Int)

/** Someone nudging again within a minute of their last nudge raises the count of their line and moves it down to now, also when others nudged in between. */
object NudgeNotes {
    const val MERGE_MS = 60_000L

    /** [notes] is newest first. Returns the new list, at most 50 long. */
    fun add(notes: List<NudgeNote>, who: String, name: String, now: Long, newId: () -> String): List<NudgeNote> {
        val last = notes.firstOrNull { it.who == who }
        return if (last != null && now - last.at < MERGE_MS) {
            val count = last.count + 1
            listOf(NudgeNote(last.id, who, "$name sent a nudge ×$count", now, count)) + notes.filter { it !== last }
        } else {
            (listOf(NudgeNote(newId(), who, "$name sent a nudge", now, 1)) + notes).take(50)
        }
    }
}
