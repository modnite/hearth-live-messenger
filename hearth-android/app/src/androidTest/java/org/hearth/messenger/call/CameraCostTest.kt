package org.hearth.messenger.call

import android.graphics.Bitmap
import android.os.Process
import android.util.Log
import android.view.Surface
import androidx.test.platform.app.InstrumentationRegistry
import io.livekit.android.AudioOptions
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.RoomOptions
import io.livekit.android.audio.NoAudioHandler
import io.livekit.android.e2ee.BaseKeyProvider
import io.livekit.android.e2ee.E2EEOptions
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
import livekit.org.webrtc.CapturerObserver
import livekit.org.webrtc.SurfaceTextureHelper
import livekit.org.webrtc.VideoCapturer
import livekit.org.webrtc.SoftChip
import livekit.org.webrtc.VideoEncoderFactory
import livekit.org.webrtc.VideoFrame
import livekit.org.webrtc.VideoSink
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread

/**
 * What sending a camera costs this phone's processor, as VP8 and as H.264, through a real call server. Nothing shows on the screen and the camera
 * stays off: the pictures are made up. Needs a livekit-server and a token (or two) for one room:
 * adb shell am instrument -w -e class org.hearth.messenger.call.CameraCostTest -e url ws://127.0.0.1:7880 -e tokenA .. [-e tokenB ..] <package>.test/androidx.test.runner.AndroidJUnitRunner
 * Results: adb logcat -s CameraCost
 */
class CameraCostTest {
    /** A picture that moves, handed over the way a camera does it: as a texture on the graphics chip, not as bytes in memory. */
    private class MovingPicture : VideoCapturer {
        private lateinit var from: SurfaceTextureHelper
        private lateinit var to: CapturerObserver
        @Volatile private var on = false
        private var drawing: Thread? = null
        override fun initialize(helper: SurfaceTextureHelper?, context: android.content.Context?, observer: CapturerObserver) { from = helper!!; to = observer }
        override fun startCapture(width: Int, height: Int, framerate: Int) {
            on = true
            from.setTextureSize(width, height)
            from.startListening { f -> to.onFrameCaptured(f) }
            to.onCapturerStarted(true)
            // Made beforehand, a little larger than the picture, and moved about: the same small cost for every codec.
            val noise = java.util.Random(1)
            val w = width + 64
            val h = height + 64
            val picture = Bitmap.createBitmap(IntArray(w * h) { n ->
                val v = ((n % w / 5 xor n / w / 7) and 127) + 64 + noise.nextInt(6)
                (0xFF shl 24) or (v shl 16) or ((v + n % w / 16) % 256 shl 8) or (255 - v)
            }, w, h, Bitmap.Config.ARGB_8888)
            drawing = thread {
                val surface = Surface(from.surfaceTexture)
                var n = 0
                var next = System.nanoTime()
                while (on) {
                    val c = surface.lockHardwareCanvas()
                    c.drawBitmap(picture, -(n * 3 % 64).toFloat(), -(n % 64).toFloat(), null)
                    surface.unlockCanvasAndPost(c)
                    n++
                    next += 1_000_000_000L / framerate
                    val wait = next - System.nanoTime()
                    if (wait > 0) Thread.sleep(wait / 1_000_000, (wait % 1_000_000).toInt()) else next = System.nanoTime()
                }
                surface.release()
            }
        }
        override fun stopCapture() { on = false; drawing?.join(500); drawing = null; from.stopListening() }
        override fun changeCaptureFormat(width: Int, height: Int, framerate: Int) = Unit
        override fun dispose() = stopCapture()
        override fun isScreencast() = false
    }

    @Test fun cost() = runBlocking<Unit>(Dispatchers.Main) {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("url")
        assumeTrue("no call server given", url != null)
        Log.i(TAG, "${android.os.Build.MODEL}: the app would send ${CallCodec.name}")
        // Turn and turn about, so that a phone that gets warmer does not favour either.
        for (codec in listOf("vp8", "h264", "h264", "vp8", "vp8", "h264")) once(url!!, args.getString("tokenA")!!, args.getString("tokenB"), codec)
    }

    /**
     * All three sizes, as in a group. Without [tokenB] only sending is measured: somebody else has to be in the room and take the video
     * (`lk room join --auto-subscribe`). With it this phone also watches, which shows that the video arrives but adds the cost of unpacking it.
     */
    private suspend fun once(url: String, tokenA: String, tokenB: String?, codec: String) {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        val sender = silent(app, RoomOptions(dynacast = false))
        val viewer = tokenB?.let { silent(app, RoomOptions()) }
        try {
            sender.connect(url, tokenA)
            viewer?.connect(url, tokenB)
            val track = sender.localParticipant.createVideoTrack("camera", MovingPicture(), LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)))
            track.startCapture()
            assertTrue(sender.localParticipant.publishVideoTrack(track, VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = codec)))
            val got = viewer?.let { watch(it) }
            delay(12_000)
            Log.i(TAG, "$codec begins")
            val pictures = got?.first?.get() ?: 0
            val before = encoded(track)
            val cpu = Process.getElapsedCpuTime()
            val t = android.os.SystemClock.elapsedRealtime()
            delay(20_000)
            val share = 100.0 * (Process.getElapsedCpuTime() - cpu) / (android.os.SystemClock.elapsedRealtime() - t)
            val after = encoded(track)
            Log.i(TAG, "$codec ends: ${"%.0f".format(share)} % of one core; pictures/s ${after.mapValues { (k, v) -> "%.1f".format((v - (before[k] ?: 0L)) / 20.0) }}; ${made(track)}")
            if (got != null) {
                val seen = (got.first.get() - pictures) / 20.0
                Log.i(TAG, "$codec arrived ${got.second()} at ${"%.1f".format(seen)}/s")
                assertTrue("$codec arrives", seen > 5)
            }
        } finally {
            sender.disconnect(); viewer?.disconnect(); sender.release(); viewer?.release()
            delay(2_000)
        }
    }

    /** In an encrypted call too, what this phone sends must arrive as a picture and not as grey or nothing. Needs both tokens. With -e seconds 120 there is time to join
     * the room with another app too; the key is "a key for this test only". */
    @Test fun arrivesSealed() = runBlocking<Unit>(Dispatchers.Main) {
        val (n, spread, _) = sealed(if (CallCodec.name == "h264") ChipVideo.ofThisPhone() else ChipVideo(SoftChip(ChipVideo.egl.eglBaseContext, false)), "tidy",
            InstrumentationRegistry.getArguments().getString("seconds")?.toInt() ?: 12)
        assertTrue("pictures arrive", n > 40)
        assertTrue("with something on them", spread > 60)
    }

    /** A chip that writes marker parts and short start codes. */
    @Test fun arrivesSealedFromAMessyChip() = runBlocking<Unit>(Dispatchers.Main) {
        val (n, spread, _) = sealed(ChipVideo(SoftChip(ChipVideo.egl.eglBaseContext, true)), "messy, tidied")
        assertTrue("pictures arrive", n > 40)
        assertTrue("with something on them", spread > 60)
    }

    /** The same without tidying can't be read, and that is noticed soon. */
    @Test fun unreadableIsNoticed() = runBlocking<Unit>(Dispatchers.Main) {
        val (n, _, noticed) = sealed(ChipVideo(SoftChip(ChipVideo.egl.eglBaseContext, true), tidy = false), "messy, as it is", 30)
        assertTrue("$n pictures arrived although they should not", n < 5)
        assertTrue("noticed after $noticed s", noticed in 1..20)
    }

    private suspend fun sealed(chip: VideoEncoderFactory, name: String, seconds: Int = 12): Triple<Int, Int, Int> {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("url")
        val tokenB = args.getString("tokenB")
        assumeTrue("no call server given", url != null && tokenB != null)
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        System.loadLibrary("lkjingle_peerconnection_so") // the key needs it before LiveKit has loaded it
        fun options() = RoomOptions(dynacast = true, e2eeOptions = E2EEOptions(keyProvider = BaseKeyProvider().also { it.setSharedKey("a key for this test only") }))
        val sender = silent(app, options(), chip)
        val viewer = silent(app, options())
        try {
            sender.connect(url!!, args.getString("tokenA")!!)
            viewer.connect(url, tokenB!!)
            val track = sender.localParticipant.createVideoTrack("camera", MovingPicture(), LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)))
            track.startCapture()
            assertTrue(sender.localParticipant.publishVideoTrack(track, VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = "h264")))
            var spread = 0
            val got = watch(viewer) { f ->
                val b = f.buffer.toI420() ?: return@watch
                val row = List(b.width) { x -> b.dataY.get(b.height / 2 * b.strideY + x).toInt() and 255 }
                spread = row.max() - row.min()
                b.release()
            }
            val unreadable = Unreadable()
            var noticed = -1
            var asked = ""
            for (t in 1..seconds) {
                delay(1_000)
                val n = track.getRTCStats()?.statsMap?.values.orEmpty().filter { it.type == "outbound-rtp" }.sumOf { (it.members["pliCount"] as? Number)?.toLong() ?: 0L }
                asked += " $n"
                if (unreadable.look(t.toLong(), n) && noticed < 0) noticed = t
            }
            Log.i(TAG, "sealed h264, $name: ${got.first.get()} pictures in $seconds s, last ${got.second()}, light to dark $spread; asked anew$asked, noticed at $noticed; ${made(track)}")
            return Triple(got.first.get(), spread, noticed)
        } finally {
            sender.disconnect(); viewer.disconnect(); sender.release(); viewer.release()
            delay(1_500)
        }
    }

    /**
     * A call that leaves the phone's sound alone. A normal one takes the sound and switches between speaker and earpiece, which pauses the music or
     * video of whoever is using the phone. While something plays, the test does not run at all.
     */
    private fun silent(app: android.content.Context, options: RoomOptions, chip: VideoEncoderFactory? = null): Room {
        val sound = app.getSystemService(android.media.AudioManager::class.java)
        assumeTrue("the phone is playing something", !sound.isMusicActive)
        assumeTrue("the phone is in a call", sound.mode == android.media.AudioManager.MODE_NORMAL)
        return LiveKit.create(app, options, LiveKitOverrides(
            audioOptions = AudioOptions(audioHandler = NoAudioHandler()), videoEncoderFactory = chip, eglBase = if (chip != null) ChipVideo.egl else null,
        ))
    }

    private suspend fun encoded(track: LocalVideoTrack): Map<String, Long> = track.getRTCStats()?.statsMap?.values.orEmpty()
        .filter { it.type == "outbound-rtp" && it.members["kind"] == "video" }.associate { "${it.members["rid"]}" to ((it.members["framesEncoded"] as? Number)?.toLong() ?: 0L) }

    /** Whether the chip makes a shared screen in two sizes next to the camera's three. Only logs: what a phone manages differs. */
    @Test fun shareInTwoSizes() = runBlocking<Unit>(Dispatchers.Main) {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("url")
        assumeTrue("no call server given", url != null)
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext
        val sender = silent(app, RoomOptions(dynacast = false))
        val viewer = silent(app, RoomOptions())
        try {
            sender.connect(url!!, args.getString("tokenA")!!)
            args.getString("tokenB")?.let { viewer.connect(url, it) }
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
        .joinToString { "${it.members["rid"]}:${it.members["frameWidth"]}x${it.members["frameHeight"]}@${it.members["framesPerSecond"]} by ${it.members["encoderImplementation"]}, held back by ${it.members["qualityLimitationReason"]}" }

    private suspend fun watch(viewer: Room, look: (VideoFrame) -> Unit = {}): Pair<AtomicInteger, () -> String> {
        val n = AtomicInteger()
        var size = ""
        repeat(100) {
            val pub = viewer.remoteParticipants.values.firstOrNull()?.getTrackPublication(Track.Source.CAMERA) as? RemoteTrackPublication
            val track = pub?.track as? RemoteVideoTrack
            if (track != null) {
                track.addRenderer(VideoSink { f -> n.incrementAndGet(); size = "${f.rotatedWidth}x${f.rotatedHeight}"; look(f) })
                return n to { size }
            }
            delay(100)
        }
        error("the camera never arrived")
    }

    private companion object { const val TAG = "CameraCost" }
}
