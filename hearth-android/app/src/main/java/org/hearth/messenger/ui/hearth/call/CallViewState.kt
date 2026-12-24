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

/** The in-call screen. [elapsedSeconds] counts from the moment the call connected. */
@Immutable
data class InCallState(
    val title: String,
    val participants: List<CallParticipant>,
    val elapsedSeconds: Long = 0,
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
) {
    val connected: Int get() = participants.size
    val elapsedText: String
        get() {
            val s = elapsedSeconds.coerceAtLeast(0)
            val h = s / 3600; val m = (s / 60) % 60; val sec = s % 60
            return if (h > 0) "%d:%02d:%02d".format(h, m, sec) else "%d:%02d".format(m, sec)
        }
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
    val extraEcho: Boolean = false,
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
