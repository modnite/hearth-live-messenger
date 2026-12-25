package org.hearth.messenger

import org.hearth.messenger.data.Attachment
import org.hearth.messenger.data.HearthJson
import org.hearth.messenger.data.Message
import org.hearth.messenger.data.User
import org.hearth.messenger.data.VoiceNotes
import org.hearth.messenger.data.canSwitchVoiceNotes
import org.hearth.messenger.data.voiceNotesOff
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VoiceNotesTest {
    private fun user(json: String) = HearthJson.decodeFromString(User.serializer(), json)
    private val me = user("""{"id":"me","displayName":"Me","voiceNotesOffSince":100}""")
    private fun msg(at: Long, name: String, mime: String = "audio/aac", body: String = "", from: String = "sam") =
        Message("m", "r", from, body, at, attachments = listOf(Attachment("a", name, mime)))

    @Test fun `an old server is told apart from on`() {
        assertFalse(user("""{"id":"x"}""").canSwitchVoiceNotes)
        val on = user("""{"id":"x","voiceNotesOffSince":null}""")
        assertTrue(on.canSwitchVoiceNotes)
        assertFalse(on.voiceNotesOff)
        assertTrue(me.voiceNotesOff)
    }

    @Test fun `only voice notes from after the switch are hidden`() {
        assertTrue(VoiceNotes.hidden(msg(200, "voice-1.aac"), me))
        assertTrue(VoiceNotes.hidden(msg(200, "voice-1.webm", "application/octet-stream"), me))
        assertFalse(VoiceNotes.hidden(msg(50, "voice-1.aac"), me))
        assertFalse(VoiceNotes.hidden(msg(200, "song.flac"), me))
        assertFalse(VoiceNotes.hidden(msg(200, "voice-1.aac", body = "listen"), me))
        assertFalse(VoiceNotes.hidden(msg(200, "voice-1.aac", from = "me"), me))
        assertFalse(VoiceNotes.hidden(msg(200, "voice-1.aac"), User("me")))
    }

    @Test fun `the line names who has them off`() {
        val sam = User("s", displayName = "Sam", voiceNotesOffSince = 1)
        val ann = User("a", displayName = "Ann", voiceNotesOffSince = null)
        assertNull(VoiceNotes.offLine(listOf(ann)))
        assertEquals("Sam has voice notes turned off.", VoiceNotes.offLine(listOf(ann, sam)))
        assertEquals("Me, Sam and Sam have voice notes turned off.", VoiceNotes.offLine(listOf(me, sam, sam)))
    }
}
