package org.hearth.messenger

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import org.hearth.messenger.data.OnItsWay
import org.hearth.messenger.data.busyLine
import org.hearth.messenger.data.sendingKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SendingTest {
    @Test fun namesTheKindOfFile() {
        assertEquals("voice", sendingKind("voice-123.aac", "audio/aac", 10))
        assertEquals("sound", sendingKind("song.flac", "audio/flac", 10))
        assertEquals("photo", sendingKind("a.png", "image/png", 10))
        assertEquals("gif", sendingKind("a.gif", "image/gif", 10))
        assertEquals("video", sendingKind("a.mov", "", 10))
        assertEquals("file", sendingKind("a.zip", "application/zip", 10))
    }

    @Test fun writesTheLine() {
        assertNull(busyLine(emptyList(), emptyList()))
        assertEquals("Mira is recording a voice note…", busyLine(listOf("Mira" to "recording"), emptyList()))
        assertEquals("Mira is sending a file… Jonas is typing…", busyLine(listOf("Mira" to "hologram"), listOf("Jonas")))
        assertEquals("Mira and Jonas are sending files…", busyLine(listOf("Mira" to "photo", "Jonas" to "video"), emptyList()))
    }

    @Test fun theNewestCountsAndTheOlderOneShowsAgain() {
        val said = mutableListOf<String>()
        val job = Job()
        val way = OnItsWay(CoroutineScope(job)) { r, w -> said += "$r:$w" }
        val video = way.start("a", "video")
        val photo = way.start("a", "photo")
        photo(); photo(); video()
        assertEquals(listOf("a:video", "a:photo", "a:video", "a:null"), said)
        job.cancel()
    }
}
