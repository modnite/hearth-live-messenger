package org.hearth.messenger.call

import android.util.Log

/**
 * What this phone's video is sent as. LiveKit picks VP8 unless told otherwise, and many phones have no chip for making VP8: the processor then does it for
 * every size of the camera, which makes the phone hot. Every phone's chip makes H.264, and the desktop app sends it too, so everyone can show it.
 */
object CallCodec {
    val name: String by lazy {
        val chip = runCatching { livekit.org.webrtc.HardwareVideoEncoderFactory(null, true, false).supportedCodecs.map { it.name.uppercase() } }.getOrDefault(emptyList())
        pick(chip).also { Log.i("Call", "video goes out as $it (the chip makes $chip)") }
    }

    fun pick(chip: List<String>): String = if ("VP8" !in chip && "H264" in chip) "h264" else "vp8"
}
