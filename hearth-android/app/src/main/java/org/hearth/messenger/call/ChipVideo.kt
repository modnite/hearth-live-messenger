package org.hearth.messenger.call

import livekit.org.webrtc.EglBase
import livekit.org.webrtc.EncodedImage
import livekit.org.webrtc.HardwareVideoEncoderFactory
import livekit.org.webrtc.SimulcastVideoEncoderFactory
import livekit.org.webrtc.SoftwareVideoEncoderFactory
import livekit.org.webrtc.VideoCodecInfo
import livekit.org.webrtc.VideoCodecStatus
import livekit.org.webrtc.VideoEncoder
import livekit.org.webrtc.VideoEncoderFactory
import livekit.org.webrtc.VideoFrame
import java.nio.ByteBuffer
import java.util.concurrent.Callable
import java.util.concurrent.Executors

/**
 * H.264 from the phone's chip in a shape an encrypted call can carry. LiveKit's own factory sends what the chip makes as it is. The receiver puts a
 * picture together again with four-byte start codes, and the encryption also covers the bytes before the picture's own data: one byte of difference
 * there and nobody can read it. So every picture is made tidy first, as the desktop app does (h264.rs).
 * Built like LiveKit's SimulcastVideoEncoderFactoryWrapper: each size of the camera has an encoder with its own thread.
 */
class ChipVideo(chip: VideoEncoderFactory, private val tidy: Boolean = true) : VideoEncoderFactory {
    private val software = SoftwareVideoEncoderFactory()
    private val chipFirst = factory(chip.supportedCodecs.filter { it.name.equals("H264", true) }.toTypedArray()) { info ->
        if (info.name.equals("H264", true)) chip.createEncoder(info)?.let { OwnThread(if (tidy) Tidy(it) else it) } else software.createEncoder(info)
    }
    private val bySize = SimulcastVideoEncoderFactory(chipFirst, chipFirst) // H.264 has no other maker here, and WebRTC wants one named

    override fun createEncoder(info: VideoCodecInfo): VideoEncoder? = bySize.createEncoder(info)

    override fun getSupportedCodecs(): Array<VideoCodecInfo> = software.supportedCodecs + chipFirst.supportedCodecs

    private fun factory(codecs: Array<VideoCodecInfo>, make: (VideoCodecInfo) -> VideoEncoder?) = object : VideoEncoderFactory {
        override fun createEncoder(info: VideoCodecInfo) = make(info)
        override fun getSupportedCodecs() = codecs
    }

    /** Hands on what [chip] makes, tidied. */
    private class Tidy(private val chip: VideoEncoder) : VideoEncoder by chip {
        override fun initEncode(settings: VideoEncoder.Settings, callback: VideoEncoder.Callback): VideoCodecStatus = chip.initEncode(settings) { image, info ->
            val data = ByteArray(image.buffer.remaining()).also { image.buffer.duplicate().get(it) }
            val tidied = H264.tidy(data)
            if (tidied.contentEquals(data)) callback.onEncodedFrame(image, info)
            else {
                val copy = EncodedImage.builder()
                    .setBuffer(ByteBuffer.allocateDirect(tidied.size).apply { put(tidied); rewind() }, null)
                    .setEncodedWidth(image.encodedWidth).setEncodedHeight(image.encodedHeight).setCaptureTimeNs(image.captureTimeNs)
                    .setFrameType(image.frameType).setRotation(image.rotation).setQp(image.qp).createEncodedImage()
                callback.onEncodedFrame(copy, info)
                copy.release()
            }
        }

        // Defaults in the interface, which "by" leaves out.
        override fun createNative(webrtcEnvRef: Long) = chip.createNative(webrtcEnvRef)
        override fun isHardwareEncoder() = chip.isHardwareEncoder
        override fun setRates(rates: VideoEncoder.RateControlParameters): VideoCodecStatus = chip.setRates(rates)
        override fun getResolutionBitrateLimits(): Array<VideoEncoder.ResolutionBitrateLimits> = chip.resolutionBitrateLimits
        override fun getEncoderInfo(): VideoEncoder.EncoderInfo = chip.encoderInfo
    }

    /** A chip encoder wants every call from the same thread, and pictures of the size it was opened for. */
    private class OwnThread(private val encoder: VideoEncoder) : VideoEncoder {
        private val thread = Executors.newSingleThreadExecutor()
        private var width = 0
        private var height = 0
        private fun <T> there(what: () -> T): T = thread.submit(Callable { what() }).get()

        override fun initEncode(settings: VideoEncoder.Settings, callback: VideoEncoder.Callback): VideoCodecStatus = there {
            width = settings.width; height = settings.height
            encoder.initEncode(settings, callback)
        }

        override fun encode(frame: VideoFrame, info: VideoEncoder.EncodeInfo): VideoCodecStatus = there {
            val b = frame.buffer
            if (b.width == width) encoder.encode(frame, info)
            else {
                val fitted = b.cropAndScale(0, 0, b.width, b.height, width, height)
                try { encoder.encode(VideoFrame(fitted, frame.rotation, frame.timestampNs), info) } finally { fitted.release() }
            }
        }

        // The encoder can be opened again after this, so the thread stays; it ends with the encoder, which nothing holds any more then.
        override fun release(): VideoCodecStatus = there { encoder.release() }
        override fun setRateAllocation(allocation: VideoEncoder.BitrateAllocation, framerate: Int): VideoCodecStatus = there { encoder.setRateAllocation(allocation, framerate) }
        override fun setRates(rates: VideoEncoder.RateControlParameters): VideoCodecStatus = there { encoder.setRates(rates) }
        override fun getScalingSettings(): VideoEncoder.ScalingSettings = there { encoder.scalingSettings }
        override fun getImplementationName(): String = there { encoder.implementationName }
        override fun createNative(webrtcEnvRef: Long): Long = there { encoder.createNative(webrtcEnvRef) }
        override fun isHardwareEncoder(): Boolean = there { encoder.isHardwareEncoder }
        override fun getResolutionBitrateLimits(): Array<VideoEncoder.ResolutionBitrateLimits> = there { encoder.resolutionBitrateLimits }
        override fun getEncoderInfo(): VideoEncoder.EncoderInfo = there { encoder.encoderInfo }
    }

    companion object {
        init { System.loadLibrary("lkjingle_peerconnection_so") } // made before LiveKit has loaded it, and the software encoders live in there
        /** The drawing context the camera's pictures and the encoders share. One for the app: LiveKit does not close one it was given. */
        val egl: EglBase by lazy { EglBase.create() }

        fun ofThisPhone() = ChipVideo(HardwareVideoEncoderFactory(egl.eglBaseContext, false, false))
    }
}

object H264 {
    /** The same picture with every part behind a four-byte start code, and only the parts a receiver needs: 1 a picture, 5 a key picture, 7 and 8 how to read them. */
    fun tidy(data: ByteArray): ByteArray {
        val starts = ArrayList<Int>()
        var i = 0
        while (i + 3 < data.size) {
            val third = data[i + 2].toInt()
            if (third != 0 && third != 1) i += 3 // no start code can begin in these three
            else if (third == 1 && data[i].toInt() == 0 && data[i + 1].toInt() == 0) { starts.add(i + 3); i += 3 }
            else i++
        }
        val out = java.io.ByteArrayOutputStream(data.size + 32)
        for ((n, at) in starts.withIndex()) {
            var end = if (n + 1 < starts.size) starts[n + 1] - 3 else data.size
            while (end > at && data[end - 1].toInt() == 0) end-- // the first zero of a longer start code, or padding
            if (end > at && (data[at].toInt() and 31).let { it == 1 || it == 5 || it == 7 || it == 8 }) {
                out.write(START)
                out.write(data, at, end - at)
            }
        }
        return out.toByteArray()
    }

    private val START = byteArrayOf(0, 0, 0, 1)
}

/**
 * Somebody who can't read a picture asks for a whole new one. Now and then that is a lost packet or a newcomer; second after second it is the pictures
 * themselves. Then they go out in the old format instead.
 */
class Unreadable {
    private var last = -1L
    private val asked = ArrayDeque<Long>()

    /** Once a second with how often a new picture was asked for so far. */
    fun look(second: Long, requests: Long): Boolean {
        // a count that went down belongs to a track sent anew
        if (last in 0 until requests) asked.add(second)
        last = requests
        while (asked.isNotEmpty() && second - asked.first() >= SPAN) asked.removeFirst()
        return asked.toSet().size >= ENOUGH
    }

    fun forget() { last = -1L; asked.clear() }

    private companion object { const val SPAN = 15L; const val ENOUGH = 8 }
}
