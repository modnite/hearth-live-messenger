package org.hearth.messenger.call

/**
 * How my camera goes out. Normally in three sizes at once, so that everyone in the call gets the one their own line can take. On a slow upload
 * (mobile data) the three compete: the small ones are paid for first, the big one never fits, and the other person sees 360 or 180 lines while
 * part of the line stays unused. With only one other person in the call one picture that adapts to the line looks much better, so that is sent then.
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
    private var patience = GOOD_FOR
    private var triedBefore = false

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
            weak = if (heldBack && available < need * 3 / 4) weak ?: at else null
            if (weak?.let { at - it >= WEAK_FOR } == true) {
                patience = if (triedBefore && at - since < SOON) minOf(patience * 2, GOOD_FOR_MOST) else GOOD_FOR
                change(Sending.One, at)
            }
        } else {
            good = if (available >= need * 11 / 10) good ?: at else null
            if (good?.let { at - it >= patience } == true) {
                triedBefore = true
                change(Sending.All, at)
            }
        }
        return sending
    }

    /** The line is a different one: what was learned about the old one no longer counts. */
    fun newLine(at: Long) {
        changed = at
        weak = null; good = null
        patience = GOOD_FOR
        triedBefore = false
    }

    private fun change(to: Sending, at: Long) {
        sending = to
        changed = at
        weak = null; good = null
    }

    /** One of the sizes being sent, with its pictures a second and the reason WebRTC gives for holding it back. */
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
        private const val SETTLE = 10L
        private const val WEAK_FOR = 6L
        private const val GOOD_FOR = 10L
        private const val GOOD_FOR_MOST = 300L
        /** Going back to three sizes and failing again within this time makes the next try wait twice as long. */
        private const val SOON = 60L
    }
}
