package org.hearth.messenger.ui.hearth.call

import androidx.compose.runtime.Immutable
import org.hearth.messenger.ui.hearth.home.Picture

/** Where a call is. The screens in CallViews.kt draw one phase each; the call controller moves between them. */
enum class CallPhase { Incoming, Preview, Connecting, InCall, Ended }

/** One person in the call, "You" included ([isLocal]). */
@Immutable
data class CallParticipant(
    val id: String,
    val name: String,
    val speaking: Boolean = false,
    val muted: Boolean = false,
    val cameraOff: Boolean = false,
    val isLocal: Boolean = false,
    val picture: Picture = Picture(),
    /** Silenced on this phone only (they are not told). */
    val mutedForMe: Boolean = false,
    /** Someone else's own tile: it has the button that silences them on this phone. Not you, and not a shared screen. */
    val canMuteForMe: Boolean = false,
)

/** One camera the phone can use ("Front", "Main", "Wide"). [front] says which way it faces. */
@Immutable
data class CameraLens(val id: String, val label: String, val front: Boolean = false)

/** The pre-call screen. [micLevel] is 0..1, the live input level. [audioRoute] is the current output ("Speaker", "Earpiece", "Bluetooth: Buds"). */
@Immutable
data class PreCallState(
    val title: String,
    val lenses: List<CameraLens>,
    val selectedLensId: String?,
    val micLevel: Float = 0f,
    val audioRoute: String = "Speaker",
    val cameraAllowed: Boolean = true,
    val micOn: Boolean = true,
    val cameraOn: Boolean = true,
    /** Why the call could not start, shown under the controls. */
    val error: String? = null,
    /** "Join call", "Start call" or "Answer". */
    val joinLabel: String = "Join call",
    val joinEnabled: Boolean = true,
)

/** The in-call screen. The time since the call connected is [elapsedSeconds], or runs by itself from [startedAt] (a clock time) when that is given. */
@Immutable
data class InCallState(
    val title: String,
    val participants: List<CallParticipant>,
    val elapsedSeconds: Long = 0,
    val startedAt: Long = 0,
    /** The small tag next to the title, e.g. "LiveKit · lock" (end-to-end encrypted). Null hides it. */
    val securityTag: String? = "LiveKit · lock",
    /** The yellow notice under the title ("jonas's battery is at 15%"). Null when there is none. */
    val notice: String? = null,
    val micMuted: Boolean = false,
    val cameraOn: Boolean = false,
    val audioRoute: String = "Speaker",
    val sharingScreen: Boolean = false,
    /** Replaces the "n connected · time" line while connecting or ringing ("Connecting…", "Ringing…"). */
    val status: String? = null,
    /** The tile shown large; null picks whoever speaks. */
    val featuredId: String? = null,
    /** Everyone the same size instead of one tile large. */
    val grid: Boolean = false,
) {
    val connected: Int get() = participants.size
    fun elapsedText(seconds: Long): String {
        val s = seconds.coerceAtLeast(0)
        val h = s / 3600; val m = (s / 60) % 60; val sec = s % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, sec) else "%d:%02d".format(m, sec)
    }
}

/**
 * Whether the tiles stand in a grid. With Grid chosen, a tile that was tapped ([pinned]) and a screen somebody starts sharing still get the
 * large place; [shareLeft] says the person went back to the grid while that screen was shared.
 */
fun showsGrid(gridChosen: Boolean, pinned: Boolean, sharing: Boolean, shareLeft: Boolean): Boolean = gridChosen && !pinned && (!sharing || shareLeft)

/** How many columns give [n] people the largest pictures in a space of this shape. Phones send upright pictures, so a tile counts by its shorter side. */
fun gridColumns(n: Int, width: Float, height: Float, gap: Float = 8f): Int {
    var best = 1
    var most = 0f
    for (c in 1..n.coerceAtLeast(1)) {
        val rows = (n + c - 1) / c
        val size = minOf((width - gap * (c - 1)) / c, (height - gap * (rows - 1)) / rows)
        if (size > most + 0.5f) { most = size; best = c }
    }
    return best
}

/** What the Settings button in a call opens. */
@Immutable
data class CallSettingsState(
    val sharingScreen: Boolean = false,
    val qualities: List<String> = emptyList(),
    val quality: Int = 0,
    /** Short names for the picked quality, shown on its row. */
    val qualityLabel: String = "Everyday",
    val lenses: List<CameraLens> = emptyList(),
    val lensId: String? = null,
    val background: org.hearth.messenger.call.CallBackground = org.hearth.messenger.call.CallBackground.Off,
    val colour: Int = 0,
    val mirror: Boolean = true,
    val fitVideo: Boolean = false,
    /** The layout showing now: a shared screen or a picked tile is large also when Grid is the choice. */
    val grid: Boolean = false,
    val extraEcho: Boolean = false,
    val lessNoise: Boolean = true,
)

/** The ringing screen: [caller] is calling, [others] are already in the call. */
@Immutable
data class IncomingCallState(
    val title: String,
    val caller: String,
    val others: List<String> = emptyList(),
    val kindLabel: String = "Hearth call",
    val picture: Picture = Picture(),
)
