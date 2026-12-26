package org.hearth.messenger.call

import android.os.Process
import android.util.Log
import androidx.test.platform.app.InstrumentationRegistry
import io.livekit.android.LiveKit
import io.livekit.android.RoomOptions
import io.livekit.android.room.Room
import io.livekit.android.room.participant.VideoTrackPublishOptions
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.LocalVideoTrackOptions
import io.livekit.android.room.track.RemoteTrackPublication
import io.livekit.android.room.track.RemoteVideoTrack
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoCaptureParameter
import io.livekit.android.room.track.VideoEncoding
import io.livekit.android.room.track.CustomVideoPreset
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import livekit.org.webrtc.CapturerObserver
import livekit.org.webrtc.JavaI420Buffer
import livekit.org.webrtc.SurfaceTextureHelper
import livekit.org.webrtc.VideoCapturer
import livekit.org.webrtc.VideoFrame
import livekit.org.webrtc.VideoSink
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/**
 * What sending a camera costs this phone's processor, as VP8 and as H.264, through a real call server. Nothing shows on the screen and the camera
 * stays off: the pictures are made up. Needs a livekit-server and two tokens for one room:
 * adb shell am instrument -w -e class org.hearth.messenger.call.CameraCostTest -e url ws://127.0.0.1:7880 -e tokenA .. -e tokenB .. <package>.test/androidx.test.runner.AndroidJUnitRunner
 * Results: adb logcat -s CameraCost
 */
class CameraCostTest {
    private class MovingPicture : VideoCapturer {
        private lateinit var to: CapturerObserver
        @Volatile private var on = false
        override fun initialize(helper: SurfaceTextureHelper?, context: android.content.Context?, observer: CapturerObserver) { to = observer }
        override fun startCapture(width: Int, height: Int, framerate: Int) {
            on = true
            to.onCapturerStarted(true)
            // A few pictures made beforehand, so making them does not count.
            val noise = java.util.Random(1)
            val pictures = List(12) { n ->
                JavaI420Buffer.allocate(width, height).also { b ->
                    val row = ByteArray(width)
                    for (y in 0 until height) {
                        for (x in 0 until width) row[x] = (((x + n * 9) / 5 xor (y + n * 4) / 7) and 127).plus(64 + noise.nextInt(6)).toByte()
                        b.dataY.position(y * b.strideY); b.dataY.put(row)
                    }
                    val half = ByteArray(width / 2)
                    for (y in 0 until height / 2) {
                        for (x in half.indices) half[x] = (110 + ((x + n * 5) / 16 + y / 16) % 30).toByte()
                        b.dataU.position(y * b.strideU); b.dataU.put(half); b.dataV.position(y * b.strideV); b.dataV.put(half)
                    }
                    b.dataY.position(0); b.dataU.position(0); b.dataV.position(0)
                }
            }
            thread {
                var n = 0
                var next = System.nanoTime()
                while (on) {
                    val p = pictures[n++ % pictures.size]
                    p.retain()
                    val f = VideoFrame(p, 0, System.nanoTime())
                    to.onFrameCaptured(f)
                    f.release()
                    next += 1_000_000_000L / framerate
                    val wait = next - System.nanoTime()
                    if (wait > 0) Thread.sleep(wait / 1_000_000, (wait % 1_000_000).toInt()) else next = System.nanoTime()
                }
            }
        }
        override fun stopCapture() { on = false }
        override fun changeCaptureFormat(width: Int, height: Int, framerate: Int) = Unit
        override fun dispose() = stopCapture()
        override fun isScreencast() = false
    }

    @Test fun cost() = runBlocking(Dispatchers.Main) {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("url")
        assumeTrue("no call server given", url != null)
        Log.i(TAG, "${android.os.Build.MODEL}: the app would send ${CallCodec.name}")
        for (codec in listOf("vp8", "h264")) for (everySize in listOf(false, true)) once(url!!, args.getString("tokenA")!!, args.getString("tokenB")!!, codec, everySize)
    }

    /** With [everySize] all three sizes are made, as in a group; otherwise only the one that is watched. */
    private suspend fun once(url: String, tokenA: String, tokenB: String, codec: String, everySize: Boolean) {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        val sender = LiveKit.create(app, RoomOptions(dynacast = !everySize))
        val viewer = LiveKit.create(app, RoomOptions())
        try {
            sender.connect(url, tokenA)
            viewer.connect(url, tokenB)
            val track = sender.localParticipant.createVideoTrack("camera", MovingPicture(), LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)))
            track.startCapture()
            assertTrue(sender.localParticipant.publishVideoTrack(track, VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = codec)))
            val got = watch(viewer)
            delay(8_000)
            val pictures = got.first.get()
            val cpu = Process.getElapsedCpuTime()
            val t = android.os.SystemClock.elapsedRealtime()
            delay(15_000)
            val share = 100.0 * (Process.getElapsedCpuTime() - cpu) / (android.os.SystemClock.elapsedRealtime() - t)
            val seen = (got.first.get() - pictures) / 15.0
            Log.i(TAG, "$codec, ${if (everySize) "all sizes" else "watched size"}: ${"%.0f".format(share)} % of one core; arrived ${got.second()} at ${"%.1f".format(seen)}/s; sent ${made(track)}")
            assertTrue("$codec arrives", seen > 5)
        } finally {
            withContext(Dispatchers.Main) { sender.disconnect(); viewer.disconnect(); sender.release(); viewer.release() }
            delay(2_000)
        }
    }

    /** Whether the chip makes a shared screen in two sizes next to the camera's three. Only logs: what a phone manages differs. */
    @Test fun shareInTwoSizes() = runBlocking(Dispatchers.Main) {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("url")
        assumeTrue("no call server given", url != null)
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        val sender = LiveKit.create(app, RoomOptions(dynacast = false))
        val viewer = LiveKit.create(app, RoomOptions())
        try {
            sender.connect(url!!, args.getString("tokenA")!!)
            viewer.connect(url, args.getString("tokenB")!!)
            val me = sender.localParticipant
            val camera = me.createVideoTrack("camera", MovingPicture(), LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)))
            camera.startCapture()
            me.publishVideoTrack(camera, VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = CallCodec.name))
            val screen = me.createVideoTrack("screen", MovingPicture(), LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1920, 1080, 30)))
            screen.startCapture()
            me.publishVideoTrack(screen, VideoTrackPublishOptions(
                name = "screen", source = Track.Source.SCREEN_SHARE, videoCodec = CallCodec.name, videoEncoding = VideoEncoding(4_000_000, 30), simulcast = true,
                simulcastLayers = listOf(CustomVideoPreset(VideoCaptureParameter(960, 540, 15), VideoEncoding(500_000, 15))),
            ))
            delay(10_000)
            val cpu = Process.getElapsedCpuTime()
            val t = android.os.SystemClock.elapsedRealtime()
            delay(10_000)
            val share = 100.0 * (Process.getElapsedCpuTime() - cpu) / (android.os.SystemClock.elapsedRealtime() - t)
            Log.i(TAG, "camera and share: ${"%.0f".format(share)} % of one core; camera ${made(camera)}; share ${made(screen)}")
        } finally {
            sender.disconnect(); viewer.disconnect(); sender.release(); viewer.release()
        }
    }

    private suspend fun made(track: LocalVideoTrack) = track.getRTCStats()?.statsMap?.values.orEmpty().filter { it.type == "outbound-rtp" && it.members["kind"] == "video" }
        .joinToString { "${it.members["rid"]}:${it.members["frameWidth"]}x${it.members["frameHeight"]}@${it.members["framesPerSecond"]} by ${it.members["encoderImplementation"]}" }

    private suspend fun watch(viewer: Room): Pair<AtomicInteger, () -> String> {
        val n = AtomicInteger()
        var size = ""
        repeat(100) {
            val pub = viewer.remoteParticipants.values.firstOrNull()?.getTrackPublication(Track.Source.CAMERA) as? RemoteTrackPublication
            val track = pub?.track as? RemoteVideoTrack
            if (track != null) {
                track.addRenderer(VideoSink { f -> n.incrementAndGet(); size = "${f.rotatedWidth}x${f.rotatedHeight}" })
                return n to { size }
            }
            delay(100)
        }
        error("the camera never arrived")
    }

    private companion object { const val TAG = "CameraCost" }
}
