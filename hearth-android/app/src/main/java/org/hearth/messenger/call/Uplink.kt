package org.hearth.messenger.call

/**
 * How my camera goes out. Normally in three sizes at once, so that everyone in the call gets the one their own line can take. On a slow upload
 * (mobile data) the three compete: the small ones are paid for first, the big one never fits, and the other person sees 360 or 180 lines while
 * part of the line stays unused. With only one other person in the call one picture that adapts to the line looks much better, so that is sent then.
 * Changing takes the picture away for a second or two, so on one line it happens at most once each way.
 *
 * The same rule and numbers are in the web app (uplink.ts) and the desktop app (uplink.rs): change all three together.
 */
class Uplink(
    /** What all sizes together may use, in bits a second. */
    private val need: Long,
) {
    enum class Sending { All, One }

    var sending = Sending.All
        private set
    private var changed: Long? = null
    private var weak: Long? = null
    private var good: Long? = null
    private var wentBack = false

    /**
     * What to send from now on. [at] is in seconds from any start, [available] is what the network could take (null when not known yet),
     * [heldBack] says that the network is what holds the picture back, [two] that only one other person is in the call.
     */
    fun look(at: Long, available: Long?, heldBack: Boolean, two: Boolean): Sending {
        val since = changed ?: at.also { changed = it }
        if (!two) {
            if (sending == Sending.One) change(Sending.All, at)
            return sending
        }
        if (available == null || at - since < SETTLE) return sending
        if (sending == Sending.All) {
            // Below this the big picture doesn't fit next to the small ones, or only just.
            weak = if (heldBack && !wentBack && available < need * 45 / 100) weak ?: at else null
            if (weak?.let { at - it >= WEAK_FOR } == true) change(Sending.One, at)
        } else {
            good = if (available >= need * 11 / 10) good ?: at else null
            if (good?.let { at - it >= GOOD_FOR } == true) {
                wentBack = true
                change(Sending.All, at)
            }
        }
        return sending
    }

    /** The line is a different one: what was learned about the old one no longer counts. */
    fun newLine(at: Long) {
        changed = at
        weak = null; good = null
        wentBack = false
    }

    private fun change(to: Sending, at: Long) {
        sending = to
        changed = at
        weak = null; good = null
    }

    /** One of the sizes being sent (not those nobody wants, which stand still on purpose), with its pictures a second and the reason WebRTC gives for holding it back. */
    data class Size(val biggest: Boolean, val rate: Double, val reason: String?)

    companion object {
        /**
         * Whether the network is what holds the biggest picture back. WebRTC often leaves the reason out when there are several sizes; then it
         * shows in the biggest one being sent only now and then while the small ones run on.
         */
        fun heldBack(sizes: List<Size>): Boolean {
            val top = sizes.firstOrNull { it.biggest } ?: return false
            return when (top.reason) {
                "bandwidth" -> true
                "cpu" -> false
                else -> top.rate * 2 < sizes.maxOf { it.rate }
            }
        }

        /** A new picture needs this long before the estimate of the line means anything. */
        private const val SETTLE = 20L
        private const val WEAK_FOR = 15L
        private const val GOOD_FOR = 60L
    }
}
