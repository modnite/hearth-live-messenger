package org.hearth.messenger

import org.hearth.messenger.data.Room
import org.hearth.messenger.data.User
import org.hearth.messenger.data.mentionsMe
import org.hearth.messenger.data.reachesMe
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotifyTest {
    private val me = User(id = "u1", username = "dagent", displayName = "Dage Tal")

    private fun room(mutedUntil: Long? = null, level: String = "all", encrypted: Boolean = false) =
        Room(id = "r1", kind = "group", name = "maths", encrypted = encrypted, mutedUntil = mutedUntil, notifyLevel = level)

    @Test
    fun everythingReachesMeByDefault() {
        assertTrue(room().reachesMe(mentionedMe = false))
    }

    @Test
    fun noneIsSilentEvenWhenNamed() {
        assertFalse(room(level = "none").reachesMe(mentionedMe = true))
    }

    @Test
    fun mentionsWaitsForMyName() {
        assertFalse(room(level = "mentions").reachesMe(mentionedMe = false))
        assertTrue(room(level = "mentions").reachesMe(mentionedMe = true))
    }

    @Test
    fun anEncryptedBodyCountsAsAMentionBecauseItCannotBeRead() {
        // Guessing "no" here would swallow every real mention in a sealed chat.
        assertTrue(room(level = "mentions", encrypted = true).reachesMe(mentionedMe = false))
    }

    @Test
    fun aMuteBeatsEveryLevel() {
        assertFalse(room(mutedUntil = -1L).reachesMe(mentionedMe = true))
        assertFalse(room(mutedUntil = System.currentTimeMillis() + 60_000, level = "all").reachesMe(mentionedMe = true))
    }

    @Test
    fun anExpiredMuteIsNotSilence() {
        assertTrue(room(mutedUntil = System.currentTimeMillis() - 1_000).reachesMe(mentionedMe = false))
    }

    @Test
    fun findsMyHandleOrMyNameWhateverTheCase() {
        assertTrue(mentionsMe("hey @dagent, look at this", me))
        assertTrue(mentionsMe("DAGE TAL have a look", me))
        assertFalse(mentionsMe("nothing to see here", me))
    }

    @Test
    fun ignoresOneLetterOrBlankNames() {
        assertFalse(mentionsMe("a b c", User(id = "u2", username = "a", displayName = "")))
        assertFalse(mentionsMe("", me))
        assertFalse(mentionsMe(null, me))
    }
}
