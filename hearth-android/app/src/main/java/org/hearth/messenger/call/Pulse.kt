package org.hearth.messenger.call

/** What went over the call's connections so far: bytes in and out without the network's own check-ups, and how many of those were answered. */
data class Traffic(val received: Long, val answers: Long, val sent: Long)

/**
 * Tells a dead line from a quiet one. After a phone moves from wifi to mobile data the network's own check-ups go on being answered over the
 * new line while the server still sends everything to the old one, so answers alone say nothing. But whoever sends sound or pictures gets
 * reports back all the time: sending with nothing coming back is a dead line. Only when nothing is sent do the answers count.
 *
 * The same rule is in the web app (pulse.ts) and the desktop app (line.rs): change all three together.
 */
class Pulse {
    private var last: Traffic? = null
    private var sentThen = 0L
    private var heardAt = 0L

    /** How long nothing has been heard, in the unit of [at]. */
    fun look(at: Long, now: Traffic?): Long {
        val before = last
        if (now == null || before == null || now.received != before.received || (now.answers != before.answers && now.sent - sentThen < WORTH_A_REPORT)) {
            heardAt = at
            sentThen = now?.sent ?: 0
        }
        last = now
        return at - heardAt
    }

    /** A new connection: its counts start again. */
    fun reset(at: Long) {
        last = null
        heardAt = at
    }

    private companion object { const val WORTH_A_REPORT = 2_000L }
}
