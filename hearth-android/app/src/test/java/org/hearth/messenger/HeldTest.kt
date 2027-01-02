package org.hearth.messenger

import org.hearth.messenger.data.Held
import org.hearth.messenger.data.Message
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A chat is held in part, whichever way it is read (the same cases as reading.rs on the desktop). */
class HeldTest {
    private fun some(r: LongRange) = r.map { Message(id = "m$it", roomId = "r", userId = "u", body = "$it", createdAt = it) }
    private fun Held.span() = listOf(shown.first().createdAt, shown.last().createdAt, shown.size.toLong())

    @Test fun `scrolling up lets go of the newest, and back down of the oldest`() {
        var h = Held(some(951L..1000))
        var top = 951L
        while (top > 1) {
            h = h.withOlder(some(top - 50..top - 1), more = top > 51)
            top -= 50
            assertTrue(h.shown.size <= Held.KEEP)
            assertEquals(top, h.shown.first().createdAt)
        }
        assertTrue(h.fromStart && h.inPast)
        h = h.added(some(1001L..1001).single())
        assertEquals(listOf(1L, 200L, 200L), h.span())
        var end = 200L
        while (h.inPast) {
            h = h.withNewer(some(end + 1..end + 50), more = true)
            end += 50
            assertTrue(h.shown.size <= Held.KEEP)
            assertTrue("no holes", h.shown.zipWithNext().all { (a, b) -> b.createdAt == a.createdAt + 1 })
        }
        assertEquals(listOf(802L, 1001L, 200L), h.span())
        assertFalse(h.fromStart)
    }

    @Test fun `a short chat stays whole`() {
        val h = Held(some(51L..100)).withOlder(some(1L..50), more = false)
        assertTrue(h.fromStart && !h.inPast)
        assertEquals(listOf(1L, 100L, 100L), h.span())
        assertEquals(listOf(51L, 100L, 50L), h.closed().span())
        assertFalse(h.closed().fromStart)
    }

    @Test fun `going to a message`() {
        val h = Held(some(951L..1000)).at(some(1L..40), older = false, newer = true)
        assertTrue(h.inPast && h.fromStart)
        val near = h.at(some(930L..979), older = true, newer = true)
        assertFalse(near.inPast)
        assertEquals(listOf(930L, 1000L, 71L), near.span())
    }

    @Test fun `too much missed keeps the reader in place, and nobody else`() {
        val h = Held(some(1L..100)).added(some(200L..200).single())
        val read = h.withNewest(some(151L..200), more = true, onScreen = true)
        assertTrue(read.inPast)
        assertEquals(listOf(1L, 100L, 100L), read.span())
        assertEquals(listOf(151L, 200L, 50L), read.toNewest().span())
        assertEquals(listOf(151L, 200L, 50L), h.withNewest(some(151L..200), more = true, onScreen = false).span())
        // a few missed: nothing breaks off
        assertEquals(listOf(1L, 120L, 120L), Held(some(1L..100)).withNewest(some(71L..120), more = true, onScreen = true).span())
    }

    @Test fun `changes and deletions reach both stretches`() {
        val h = Held(some(90L..100)).at(some(1L..10), older = false, newer = true)
        assertEquals("x", h.changed("m5") { it.copy(body = "x") }.shown[4].body)
        assertEquals("x", h.changed("m95") { it.copy(body = "x") }.newest[5].body)
        assertEquals(9, h.without("m5").shown.size)
    }

    @Test fun `a reaction to a message that is not held leaves no hole`() {
        assertEquals(listOf(90L, 100L, 11L), Held(some(90L..100)).changed("m3") { it.copy(body = "x") }.span())
    }
}
