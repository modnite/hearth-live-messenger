package org.hearth.messenger.call

import android.app.Activity
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import android.util.Log
import android.util.Rational
import com.twilio.audioswitch.AudioDevice
import io.livekit.android.LiveKit
import io.livekit.android.LiveKitOverrides
import io.livekit.android.audio.AudioSwitchHandler
import io.livekit.android.events.RoomEvent
import io.livekit.android.room.Room
import io.livekit.android.RoomOptions
import io.livekit.android.AudioOptions
import io.livekit.android.room.participant.LocalParticipant
import io.livekit.android.room.participant.Participant
import io.livekit.android.room.participant.VideoTrackPublishOptions
import io.livekit.android.room.track.LocalVideoTrack
import io.livekit.android.room.track.LocalVideoTrackOptions
import io.livekit.android.room.track.Track
import io.livekit.android.room.track.VideoCaptureParameter
import io.livekit.android.room.track.VideoTrack
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.hearth.messenger.HearthApp
import org.hearth.messenger.R
import org.hearth.messenger.notify.NotificationActionReceiver

enum class Phase { Idle, Lobby, Connecting, Connected, Failed }

/** One person in the call, as the screen needs to draw them. */
data class CallPerson(
    val identity: String,
    val userId: String,
    val name: String,
    val isLocal: Boolean,
    val micOn: Boolean,
    val camOn: Boolean,
    val speaking: Boolean,
    val camera: VideoTrack?,
    val screen: VideoTrack?,
    /** Width over height of the shared screen, so it can be fitted whole into any window. */
    val screenRatio: Float = 16f / 9f,
    /** You switched this person's sound off, for yourself only: they are not told. */
    val mutedByMe: Boolean = false,
)

data class CallOutput(val id: String, val label: String, val kind: Kind) {
    enum class Kind { Earpiece, Speaker, Bluetooth, Wired, Other }
}

data class CallState(
    val phase: Phase = Phase.Idle,
    val roomId: String? = null,
    val title: String = "",
    val video: Boolean = true,
    val micOn: Boolean = true,
    val camOn: Boolean = true,
    val lenses: List<Lens> = emptyList(),
    val lens: Lens? = null,
    val people: List<CallPerson> = emptyList(),
    val outputs: List<CallOutput> = emptyList(),
    val output: CallOutput? = null,
    val startedAt: Long = 0,
    val ringing: Boolean = false,
    val error: String? = null,
    val preview: VideoTrack? = null,
    val screenOn: Boolean = false,
    /** My own battery level while it is low in this call (null once I plug in). */
    val lowBattery: Int? = null,
    /** Others in the call whose battery is low, by identity. */
    val peerBattery: Map<String, PeerBattery> = emptyMap(),
    /** The network dropped and LiveKit is trying to get the call back. */
    val reconnecting: Boolean = false,
    /** Sealed end to end, as the server said when the call was joined. */
    val sealed: Boolean = false,
)

data class PeerBattery(val name: String, val level: Int)

/**
 * The phone's call engine. It owns the LiveKit room, the camera (our own Camera2 source, so every lens works) and the audio route, and tells
 * the Hearth server who is in the call. The screens only draw [state] and call the functions here, so a call survives the screen it started on:
 * leaving the app, rotating, or floating in a small window does not touch it.
 */
class CallController(private val app: HearthApp) {
    private val _state = MutableStateFlow(CallState())
    val state: StateFlow<CallState> = _state.asStateFlow()
    val pipMode = MutableStateFlow(false)
    /** Width over height of the picture the floating window will show, so the window takes that shape instead of cropping it. */
    val pipRatio = MutableStateFlow(9f / 16f)
    private val viewPrefs = app.getSharedPreferences(org.hearth.messenger.data.StoredNames.CALL, Context.MODE_PRIVATE)

    // ------------------------------------------------------------------ low battery
    private var batteryWatch: BatteryWatch? = null
    private val announcedSteps = mutableSetOf<Int>()
    private var told = false
    private var lastBattery: Pair<Int, Boolean>? = null

    /** While in a call: watch the battery, warn me at 20, 15, 10 and 5 percent, and tell the others in the call. */
    private fun startBattery() {
        batteryWatch?.stop()
        announcedSteps.clear()
        told = false
        batteryWatch = BatteryWatch(app) { level, charging -> onBattery(level, charging) }.also { it.start() }
    }

    private fun stopBattery() {
        batteryWatch?.stop()
        batteryWatch = null
        announcedSteps.clear()
        told = false
        lastBattery = null
        app.notifier.clearLowBattery()
    }

    private fun onBattery(level: Int, charging: Boolean) {
        if (_state.value.phase != Phase.Connected || !app.prefs.lowBatteryAlerts.value) return
        lastBattery = level to charging
        val showing = _state.value.lowBattery != null
        if ((charging || level > LowBattery.STEPS.first()) && showing) {
            _state.update { it.copy(lowBattery = null) }
            app.notifier.clearLowBattery()
            if (told) tellBattery(level, charging)
            told = false
        }
        if (LowBattery.crossed(level, charging, announcedSteps)) {
            _state.update { it.copy(lowBattery = level) }
            app.notifier.lowBattery(level)
            buzz()
            told = true
            tellBattery(level, false)
        }
    }

    private fun tellBattery(level: Int, charging: Boolean) {
        val r = room ?: return
        app.scope.launch { runCatching { r.localParticipant.publishData(LowBattery.encode(level, charging), topic = LowBattery.TOPIC) } }
    }

    private fun onPeerBattery(identity: String?, data: ByteArray) {
        val (level, charging) = LowBattery.decode(data) ?: return
        val id = identity ?: return
        if (charging || level > LowBattery.STEPS.first()) {
            _state.update { it.copy(peerBattery = it.peerBattery - id) }
            return
        }
        val name = _state.value.people.firstOrNull { it.identity == id }?.name
            ?: app.repo.users.value[id.substringBefore(':')]?.displayName ?: "Someone"
        _state.update { it.copy(peerBattery = it.peerBattery + (id to PeerBattery(name, level))) }
        buzz()
    }

    private fun buzz() = runCatching {
        val vibrator = app.getSystemService(Context.VIBRATOR_SERVICE) as? android.os.Vibrator
        val pattern = longArrayOf(0, 250, 120, 250)
        if (Build.VERSION.SDK_INT >= 26) vibrator?.vibrate(android.os.VibrationEffect.createWaveform(pattern, -1))
        else @Suppress("DEPRECATION") vibrator?.vibrate(pattern, -1)
    }

    /** Where your own small picture sits, as a fraction of the room it has to move in (0,0 top left to 1,1 bottom right): free, and kept across turning the phone and across calls. */
    val selfPos = MutableStateFlow(androidx.compose.ui.geometry.Offset(viewPrefs.getFloat("selfX", 0.86f), viewPrefs.getFloat("selfY", 0.06f)))
    /** Where the little picture of the other person sits over the rest of the app while a call goes on, as a fraction of the room it can move in. */
    val miniPos = MutableStateFlow(androidx.compose.ui.geometry.Offset(viewPrefs.getFloat("miniX", 1f), viewPrefs.getFloat("miniY", 0.12f)))
    fun saveMiniPos() { viewPrefs.edit().putFloat("miniX", miniPos.value.x).putFloat("miniY", miniPos.value.y).apply() }
    fun saveSelfPos() { viewPrefs.edit().putFloat("selfX", selfPos.value.x).putFloat("selfY", selfPos.value.y).apply() }

    /** People whose sound you switched off for yourself (by identity). Only this phone's playback changes. */
    val mutedForMe = MutableStateFlow<Set<String>>(emptySet())
    fun toggleMuteFor(identity: String) {
        mutedForMe.update { if (identity in it) it - identity else it + identity }
        checkRemoteAudio("local playback choice")
        rebuild()
    }

    /** How people's pictures are drawn: true = whole picture, false = filling the window. Fill until someone picks Fit; the choice is remembered. Shared screens are always whole. */
    val fitMode = MutableStateFlow<Boolean?>(viewPrefs.getBoolean("fit", false))
    /** What is on screen right now, so the button can say what a press will do. */
    val shownFit = MutableStateFlow(viewPrefs.getBoolean("fit", false))
    /** In a group each tile fits or fills by itself until the button is pressed: what each tile shows now, so the button reflects the tiles and not just the last choice. */
    val tileFit = java.util.concurrent.ConcurrentHashMap<String, Boolean>()
    fun gridFit(): Boolean = fitMode.value ?: tileFit.values.any { it }
    fun toggleFit() {
        // Taken from what is shown and applied to what is shown at once, so a quick second press never acts on a value that has not caught up yet.
        val next = !shownFit.value
        shownFit.value = next
        setFit(next)
    }
    /** Set it from what a tile is showing right now, so a quick second press never acts on a value that has not caught up yet. */
    fun setFit(fit: Boolean) { fitMode.value = fit; viewPrefs.edit().putBoolean("fit", fit).apply() }
    /** The call's layout: true = everyone the same size, false = one person large. Focus until someone picks Grid; the choice is remembered. */
    val gridLayout = MutableStateFlow(viewPrefs.getBoolean("grid", false))
    fun setGrid(grid: Boolean) { gridLayout.value = grid; viewPrefs.edit().putBoolean("grid", grid).apply() }
    private val frameRatios = java.util.concurrent.ConcurrentHashMap<String, Float>()
    @Volatile private var pipIdentity: String? = null

    /** The last shape seen for someone's picture (0 when none yet), so a picture that changes places is drawn in its own shape at once. */
    fun knownRatio(identity: String): Float = frameRatios[identity] ?: 0f

    /** The real shape of someone's picture as it arrives, which is what the floating window has to match (the published size can say landscape for a portrait phone). */
    fun noteFrame(identity: String, ratio: Float) {
        frameRatios[identity] = ratio
        if (identity == pipIdentity) setPipRatio(ratio)
    }

    private fun setPipRatio(raw: Float) {
        val ratio = raw.coerceIn(0.42f, 2.3f)
        if (Math.abs(ratio - pipRatio.value) > 0.04f) pipRatio.value = ratio
    }

    var room: Room? = null
        private set
    private var audio = AudioSwitchHandler(app)
    private var capturer: LensCapturer? = null
    private var cameraTrack: LocalVideoTrack? = null
    /** A second track with the same pictures, while it is sent instead of [cameraTrack] or about to be (see [sendAnew]). */
    private var cameraCopy: LocalVideoTrack? = null
    private var sentCamera: LocalVideoTrack? = null
    private var anewJob: Job? = null
    private var job: Job? = null
    private var connectJob: Job? = null
    private var receiveJob: Job? = null
    private var microphoneActivity = MicrophoneActivity()
    private var meterTrack: io.livekit.android.room.track.LocalAudioTrack? = null
    private var meterSink: livekit.org.webrtc.AudioTrackSink? = null
    private var meterJob: Job? = null
    @Volatile private var meterGeneration = 0
    private var localSpeaking = false
    private val receiveHealth = ReceiveHealth()
    private val repairing = mutableSetOf<String>()
    private val lastSpeech = mutableMapOf<String, Long>()
    private var heartbeat: Job? = null
    private var video = true
    private val telecom = TelecomBridge(app)
    /** There only while the call is sealed (see [seal]). */
    private var keyProvider: io.livekit.android.e2ee.BaseKeyProvider? = null
    private val callKeys = CallKeys(app.api, app.e2ee, { app.store.deviceId })

    // The chip's H.264, unless the others could not read it: once settles the call, twice settles it for this version of the app.
    private var refusedNow = false
    private val refusedKey = "chipVideoRefused-${org.hearth.messenger.BuildConfig.VERSION_CODE}"
    private fun videoCodec() = if (refusedNow || viewPrefs.getInt(refusedKey, 0) >= 2) "vp8" else CallCodec.name
    private val cameraRead = Unreadable()
    private val shareRead = Unreadable()

    /** Once a second: whether the others can read what this phone's chip makes. If not, it goes out the way it did before, which costs more but shows. */
    private suspend fun watchReadable(r: Room) {
        if (videoCodec() != "h264") return
        suspend fun requests(source: Track.Source): Long? {
            val track = r.localParticipant.getTrackPublication(source)?.track as? LocalVideoTrack ?: return null
            val report = try { track.getRTCStats() } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { null } ?: return null
            return report.statsMap.values.filter { it.type == "outbound-rtp" }
                .sumOf { s -> listOf("pliCount", "firCount").sumOf { (s.members[it] as? Number)?.toLong() ?: 0L } }
        }
        val second = android.os.SystemClock.elapsedRealtime() / 1000
        val camera = requests(Track.Source.CAMERA)?.let { cameraRead.look(second, it) } ?: false.also { cameraRead.forget() }
        val share = requests(Track.Source.SCREEN_SHARE)?.let { shareRead.look(second, it) } ?: false.also { shareRead.forget() }
        if ((!camera && !share) || room !== r) return
        Log.w("Call", "the others can't read this phone's H.264 (${if (camera) "camera" else "share"}): sending VP8")
        refusedNow = true
        viewPrefs.edit().putInt(refusedKey, viewPrefs.getInt(refusedKey, 0) + 1).apply()
        cameraRead.forget(); shareRead.forget()
        if (sentCamera != null) {
            val running = anewJob
            val options = VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = videoCodec())
            anewJob = app.scope.launch {
                running?.join() // two are being sent: first that comes to its end
                val track = sentCamera ?: return@launch
                runCatching { sendAnew(r, track, options) }
                    .onFailure { if (it is kotlinx.coroutines.CancellationException) throw it; Log.w("Call", "the camera could not be sent anew", it) }
            }
        }
        if (_state.value.screenOn && !sharingStarting) shareInQuality(shareQuality)
    }
    private var wantSpeaker = false

    fun liveCallExists(roomId: String?): Boolean = roomId != null && app.repo.calls.value.containsKey(roomId)

    // ------------------------------------------------------------------ lobby
    /** Open the screen before the call: a preview of yourself and the choices, like Element Call's. Nothing is signalled yet. */
    fun openLobby(roomId: String, video: Boolean) {
        if (_state.value.roomId == roomId && _state.value.phase != Phase.Idle) return
        if (_state.value.phase != Phase.Idle) hangup()
        val room0 = app.repo.room(roomId)
        this.video = video
        // The speaker or the earpiece you last chose is where the next call starts; with nothing chosen yet, a video call starts on the speaker.
        wantSpeaker = if (viewPrefs.contains("speaker")) viewPrefs.getBoolean("speaker", false) else video
        val lenses = Lenses.list(app)
        // A video call starts with the camera on. Joining or answering starts the way the camera was left last time (on or off).
        val camWanted = video || (viewPrefs.contains("cam") && viewPrefs.getBoolean("cam", false))
        _state.value = CallState(
            phase = Phase.Lobby, roomId = roomId, title = room0?.title(app.repo.me.value?.id ?: "") ?: "Call", video = video,
            micOn = true, camOn = camWanted && lenses.isNotEmpty(), lenses = lenses, lens = lenses.firstOrNull { it.front } ?: lenses.firstOrNull(),
            ringing = false,
        )
        ensureRoom()
        if (_state.value.camOn) startCamera()
    }

    private var resting = false

    /**
     * The screen before the call went out of sight (another app, the screen off): its camera stops, because nobody is in a call yet and a preview
     * nobody sees costs as much as one on screen. [wakeLobby] brings it back.
     */
    fun restLobby() {
        if (_state.value.phase != Phase.Lobby && _state.value.phase != Phase.Failed) return
        if (!_state.value.camOn) return
        resting = true
        stopCamera()
    }

    fun wakeLobby() {
        if (!resting) return
        resting = false
        if (_state.value.phase == Phase.Lobby || _state.value.phase == Phase.Failed) startCamera()
    }

    private fun ensureRoom(): Room {
        room?.let { return it }
        // A released room owns/stops its handler. Never share it with a rejoin.
        audio = AudioSwitchHandler(app)
        // Borrowed, not taken for good: music and videos that paused for the call go on after it.
        audio.focusMode = android.media.AudioManager.AUDIOFOCUS_GAIN_TRANSIENT
        audio.preferredDeviceList = listOf(
            com.twilio.audioswitch.AudioDevice.BluetoothHeadset::class.java,
            com.twilio.audioswitch.AudioDevice.WiredHeadset::class.java,
            com.twilio.audioswitch.AudioDevice.Earpiece::class.java,
            com.twilio.audioswitch.AudioDevice.Speakerphone::class.java,
        )
        // Screen sharing is tuned for motion (games, video): 1080p at 60 frames, a high bitrate and one layer.
        if (org.hearth.messenger.BuildConfig.DEBUG) { io.livekit.android.LiveKit.loggingLevel = io.livekit.android.util.LoggingLevel.VERBOSE; io.livekit.android.LiveKit.enableWebRTCLogging = true }
        keyProvider = null // whether the call is sealed comes with the token
        val share = RoomOptions(
            // adaptiveStream is off on purpose: it pauses a picture the moment its view leaves the screen (into the floating window, or while the call
            // screen is not showing), and bringing everyone's pictures back on return then takes seconds in a group. Dynacast still saves the sender's work.
            adaptiveStream = false, dynacast = true,
            audioTrackCaptureDefaults = io.livekit.android.room.track.LocalAudioTrackOptions(noiseSuppression = app.prefs.lessNoise.value),
            screenShareTrackCaptureDefaults = LocalVideoTrackOptions(isScreencast = true, captureParams = VideoCaptureParameter(1920, 1080, 60)),
            screenShareTrackPublishDefaults = io.livekit.android.room.participant.VideoTrackPublishDefaults(
                videoEncoding = io.livekit.android.room.track.VideoEncoding(8_000_000, 60), simulcastLayers = listOf(SMALL_SHARE), videoCodec = videoCodec(),
            ),
        )
        val r = LiveKit.create(app, share, LiveKitOverrides(
            okHttpClient = okhttp3.OkHttpClient.Builder().socketFactory(sockets).build(),
            videoEncoderFactory = if (CallCodec.name == "h264") ChipVideo.ofThisPhone() else null,
            eglBase = if (CallCodec.name == "h264") ChipVideo.egl else null,
            audioOptions = AudioOptions(
                audioHandler = audio,
                // By default the phone's own echo canceller and noise suppressor do the work, as they always did. Settings can switch to WebRTC's
                // software ones for a phone whose own does badly on speakerphone.
                // Low-latency playback (AAudio's fast path where the phone has it) keeps the speaker side short, like the desktop's.
                javaAudioDeviceModuleCustomizer = { b ->
                    b.setUseLowLatency(true)
                    if (app.prefs.softwareEcho.value) b.setUseHardwareAcousticEchoCanceler(false).setUseHardwareNoiseSuppressor(false)
                },
            ),
        ))
        room = r
        job = app.scope.launch { r.events.events.collect { onEvent(it) } }
        holdWifi(true)
        return r
    }

    /**
     * Sealed end to end, the server only relays frames it cannot read. LiveKit looks at this when it connects, so the room the preview runs in is the
     * one the call is made in, whatever the server says. Everyone takes the key as base64, so all ends derive the same frame keys.
     */
    private fun seal(r: Room, key: ByteArray?) {
        keyProvider = key?.let {
            System.loadLibrary("lkjingle_peerconnection_so") // the frame encryption lives in the same native library as the call engine
            io.livekit.android.e2ee.BaseKeyProvider().apply { setSharedKey(android.util.Base64.encodeToString(it, android.util.Base64.NO_WRAP)) }
        }
        r.e2eeOptions = keyProvider?.let { io.livekit.android.e2ee.E2EEOptions(keyProvider = it) }
        _state.update { it.copy(sealed = key != null) }
    }

    private fun chatEncrypted(roomId: String) = app.repo.room(roomId)?.encrypted == true

    /**
     * How much voice the phone may hold back before playing it. WebRTC's jitter buffer grows when packets arrive in bursts (phone Wi-Fi in
     * power-save mode hands them over in clumps) and by default shrinks back only slowly, so a phone could end up a second behind a desktop
     * in the same call. A smaller ceiling plus fast catch-up keeps it close to live; the Wi-Fi lock below stops most of the clumping.
     */
    private fun fastAudio() = io.livekit.android.ConnectOptions(
        rtcConfig = livekit.org.webrtc.PeerConnection.RTCConfiguration(emptyList()).apply {
            audioJitterBufferMaxPackets = 25 // 25 x 20 ms = at most half a second held back
            audioJitterBufferFastAccelerate = true
        },
    )

    private val sockets = CallSockets()
    private var wifiLock: android.net.wifi.WifiManager.WifiLock? = null

    /** Keeps Wi-Fi out of power-save while a call is up, so voice packets arrive as they are sent instead of in clumps. */
    @Suppress("DEPRECATION")
    private fun holdWifi(on: Boolean) {
        runCatching {
            if (on) {
                if (wifiLock?.isHeld == true) return
                val wm = app.applicationContext.getSystemService(Context.WIFI_SERVICE) as android.net.wifi.WifiManager
                val mode = if (Build.VERSION.SDK_INT >= 29) android.net.wifi.WifiManager.WIFI_MODE_FULL_LOW_LATENCY else android.net.wifi.WifiManager.WIFI_MODE_FULL_HIGH_PERF
                wifiLock = wm.createWifiLock(mode, "hearth:call").apply { setReferenceCounted(false); acquire() }
            } else {
                wifiLock?.let { if (it.isHeld) it.release() }
                wifiLock = null
            }
        }
    }

    private fun startCamera() {
        val r = ensureRoom()
        val lens = _state.value.lens ?: return
        if (cameraTrack != null) return
        heldForBackground = false
        runCatching {
            val c = LensCapturer(app, lens) { app.scope.launch { backgroundFailed() } }
            capturer = c
            val track = r.localParticipant.createVideoTrack(
                name = "camera", capturer = c,
                options = LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)),
            )
            track.startCapture()
            cameraTrack = track
            _state.update { it.copy(camOn = true, preview = track, error = it.error.takeIf { e -> e != BACKGROUND_FAILED }) }
        }.onFailure {
            Log.w("Call", "camera failed", it)
            _state.update { s -> s.copy(camOn = false, error = "The camera could not start.") }
        }
    }

    private fun stopCamera() {
        anewJob?.cancel(); anewJob = null
        dropCopy()
        sentCamera = null
        cameraTrack?.let { t -> runCatching { t.stopCapture() }; runCatching { room?.localParticipant?.unpublishTrack(t) }; runCatching { t.dispose() } }
        cameraTrack = null
        capturer = null
        _state.update { it.copy(camOn = false, preview = null) }
    }

    private fun dropCopy() {
        cameraCopy?.let { t -> runCatching { t.stopCapture() }; runCatching { room?.localParticipant?.unpublishTrack(t) }; runCatching { t.dispose() } }
        cameraCopy = null
    }

    /** The camera went off because the background could not be shown; turning the background off brings it back. */
    private var heldForBackground = false

    /** Someone who hides their room relies on it: rather than show it, the camera goes off and the call goes on. */
    private fun backgroundFailed() {
        // Turned off in the meantime: the pictures go out again by themselves.
        if (cameraTrack == null || app.prefs.callBackground.value == CallBackground.Off) return
        stopCamera()
        heldForBackground = true
        _state.update { it.copy(error = BACKGROUND_FAILED) }
        push()
    }

    fun setBackground(b: CallBackground) {
        app.prefs.setCallBackground(b)
        if (b != CallBackground.Off || !heldForBackground) return
        heldForBackground = false
        startCamera()
        if (_state.value.phase == Phase.Connected) app.scope.launch { publishCamera() }
        push()
    }

    fun toggleMic() {
        val on = !_state.value.micOn
        _state.update { it.copy(micOn = on) }
        if (_state.value.phase == Phase.Connected) app.scope.launch {
            runCatching {
                val participant = room?.localParticipant ?: error("The call has disconnected.")
                check(participant.setMicrophoneEnabled(on)) { "Could not change the microphone. Check the connection and microphone permission." }
            }.onSuccess {
                _state.update { s -> s.copy(error = null) }
            }.onFailure {
                _state.update { s -> s.copy(micOn = !on, error = it.message ?: "Could not change the microphone.") }
            }
            push()
        }
        // The call notification says Mute or Unmute to match.
        if (_state.value.phase == Phase.Connected || _state.value.phase == Phase.Connecting) CallService.start(app)
    }

    fun toggleCamera() {
        // What the person chose is remembered for the next call, even if the camera fails to start this time.
        viewPrefs.edit().putBoolean("cam", !_state.value.camOn).apply()
        if (_state.value.camOn) {
            // Off: stop capturing so the camera light goes out, and stop publishing.
            stopCamera()
        } else {
            startCamera()
            if (_state.value.phase == Phase.Connected) app.scope.launch { publishCamera() }
        }
        push()
    }

    // ------------------------------------------------------------------ screen sharing
    /** True from the moment sharing is asked for until it ends; the call service reads it to declare the right foreground type. */
    @Volatile var projectionWanted = false
        private set
    private var sharingStarting = false

    /** How a shared screen is sent: Gaming keeps the frame rate up, Sharp text keeps the picture sharp. The last choice is remembered. */
    enum class ShareQuality(val label: String, val note: String, val fps: Int, val bitrate: Long) {
        Gaming("Gaming", "60 frames a second", 60, 9_000_000),
        Everyday("Everyday", "30 frames a second", 30, 4_500_000),
        Sharp("Sharp text", "15 frames a second", 15, 3_500_000),
    }

    var shareQuality: ShareQuality
        get() = ShareQuality.entries.firstOrNull { it.name == viewPrefs.getString("shareQuality", null) } ?: ShareQuality.Everyday
        set(v) {
            viewPrefs.edit().putString("shareQuality", v.name).apply()
            if (_state.value.screenOn && !sharingStarting) app.scope.launch { shareInQuality(v) }
        }

    /**
     * Another quality for what is shared now, with the capture going on: the system would ask again otherwise. A track keeps the limits it was
     * published with, so it is published anew.
     */
    private suspend fun shareInQuality(q: ShareQuality) {
        val lp = room?.localParticipant ?: return
        val track = lp.getTrackPublication(Track.Source.SCREEN_SHARE)?.track as? io.livekit.android.room.track.LocalVideoTrack ?: return
        shareFit?.set(q)
        lp.screenShareTrackPublishDefaults = shareLimits(q)
        sharingStarting = true // or the service would give up the capture in between
        val sent = try {
            lp.unpublishTrack(track, stopOnUnpublish = false)
            runCatching { lp.publishVideoTrack(track, VideoTrackPublishOptions(null, lp.screenShareTrackPublishDefaults)) }.getOrDefault(false)
        } finally {
            sharingStarting = false
        }
        if (!sent) { track.stop(); stopScreen() }
        rebuild(); push()
        if (sent && shareQuality != q) shareInQuality(shareQuality) // another one was picked meanwhile
    }

    private fun shareLimits(q: ShareQuality) = io.livekit.android.room.participant.VideoTrackPublishDefaults(
        videoEncoding = io.livekit.android.room.track.VideoEncoding(q.bitrate.toInt(), q.fps), simulcastLayers = listOf(SMALL_SHARE), videoCodec = videoCodec(),
    )

    private fun ShareFit.set(q: ShareQuality) { fps = q.fps; on = q != ShareQuality.Sharp }

    /**
     * [permission] is what the system's "start recording or casting" dialog returned. While sharing, the newly picked app or screen takes the
     * old one's place. The system allows one capture at a time, so the old one ends first and the others see the share go and come back.
     */
    fun startScreen(permission: android.content.Intent) {
        if (_state.value.phase != Phase.Connected) return
        val q = shareQuality
        room?.localParticipant?.let { lp ->
            lp.screenShareTrackCaptureDefaults = LocalVideoTrackOptions(isScreencast = true, captureParams = VideoCaptureParameter(1920, 1080, q.fps))
            lp.screenShareTrackPublishDefaults = shareLimits(q)
        }
        projectionWanted = true
        sharingStarting = true
        CallService.start(app)
        app.scope.launch {
            if (_state.value.screenOn) runCatching { room?.localParticipant?.setScreenShareEnabled(false) }
            kotlinx.coroutines.delay(350) // let the service take its new type before the capture begins
            val ok = runCatching { room?.localParticipant?.let { publishScreen(it, permission, q) } }.isSuccess
            sharingStarting = false
            if (!ok) { projectionWanted = false; CallService.start(app) }
            rebuild(); push()
        }
    }

    /** As LiveKit's setScreenShareEnabled does it, but each picture goes through [ShareFit], which it has no place for. */
    private suspend fun publishScreen(lp: io.livekit.android.room.participant.LocalParticipant, permission: android.content.Intent, q: ShareQuality) {
        val fit = ShareFit().apply { set(q) }
        val track = lp.createScreencastTrack(mediaProjectionPermissionResultData = permission, videoProcessor = fit) { lp.unpublishTrack(it) }
        track.startForegroundService(null, null)
        track.startCapture()
        val sent = runCatching { lp.publishVideoTrack(track, VideoTrackPublishOptions(null, lp.screenShareTrackPublishDefaults)) }
        if (sent.getOrDefault(false)) {
            shareFit = fit
            return
        }
        track.stopCapture(); track.stop(); track.dispose()
        throw sent.exceptionOrNull() ?: IllegalStateException("the screen was not published")
    }

    private var shareFit: ShareFit? = null

    /** Once a second: makes a shared screen that moves smaller while its pictures don't get through. */
    private suspend fun fitShareToLine(r: Room) {
        val fit = shareFit ?: return
        val track = r.localParticipant.getTrackPublication(Track.Source.SCREEN_SHARE)?.track as? io.livekit.android.room.track.LocalVideoTrack
        if (track == null) { shareFit = null; return }
        val report = try { track.getRTCStats() } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { null } ?: return
        val stats = report.statsMap.values
        // "q" is the small size; a share too small for two has only that name, or none
        val whole = stats.filter { it.type == "outbound-rtp" && it.members["kind"] == "video" }.let { all -> all.firstOrNull { it.members["rid"] != "q" } ?: all.firstOrNull() } ?: return
        val sent = whole.members["framesEncoded"] as? Number ?: return
        val line = stats.filter { it.type == "candidate-pair" }.maxOfOrNull { (it.members["availableOutgoingBitrate"] as? Number)?.toDouble() ?: 0.0 } ?: 0.0
        fit.look(android.os.SystemClock.elapsedRealtime(), sent.toLong(), line)
    }

    fun stopScreen() {
        app.scope.launch {
            runCatching { room?.localParticipant?.setScreenShareEnabled(false) }
            projectionWanted = false
            CallService.start(app)
            rebuild(); push()
        }
    }

    /** WebRTC's own echo cancelling, or the phone's. The sound engine takes it only when it starts, so a running call joins itself again. */
    fun setExtraEcho(on: Boolean) {
        app.prefs.setSoftwareEcho(on)
        if (_state.value.phase == Phase.Connected && !_state.value.screenOn) rejoin("echo cancelling changed")
    }

    /** Like [setExtraEcho], it needs the microphone opened anew. */
    fun setLessNoise(on: Boolean) {
        app.prefs.setLessNoise(on)
        if (_state.value.phase == Phase.Connected && !_state.value.screenOn) rejoin("noise cancelling changed")
    }

    fun selectLens(lens: Lens) {
        _state.update { it.copy(lens = lens) }
        val c = capturer
        if (c != null) c.switchTo(lens)
    }

    fun flipCamera() {
        val s = _state.value
        val front = s.lenses.firstOrNull { it.front }
        val main = s.lenses.firstOrNull { it.id == "main" } ?: s.lenses.firstOrNull { !it.front }
        val next = if (s.lens?.front == true) main else front
        if (next != null) selectLens(next)
    }

    // ------------------------------------------------------------------ audio route
    private fun outputsNow(): Pair<List<CallOutput>, CallOutput?> {
        val devices = audio.availableAudioDevices
        fun map(d: AudioDevice) = CallOutput(
            d.name, d.name,
            when (d) {
                is AudioDevice.Earpiece -> CallOutput.Kind.Earpiece
                is AudioDevice.Speakerphone -> CallOutput.Kind.Speaker
                is AudioDevice.BluetoothHeadset -> CallOutput.Kind.Bluetooth
                is AudioDevice.WiredHeadset -> CallOutput.Kind.Wired
                else -> CallOutput.Kind.Other
            },
        )
        return devices.map(::map) to audio.selectedAudioDevice?.let(::map)
    }

    fun selectOutput(output: CallOutput) {
        val device = audio.availableAudioDevices.firstOrNull { it.name == output.id } ?: return
        wantSpeaker = output.kind == CallOutput.Kind.Speaker
        viewPrefs.edit().putBoolean("speaker", wantSpeaker).apply()
        telecomRoute(device)
        audio.selectDevice(device)
        refreshOutputs()
    }

    fun toggleSpeaker() {
        val speaker = audio.availableAudioDevices.firstOrNull { it is AudioDevice.Speakerphone }
        val quiet = audio.availableAudioDevices.firstOrNull { it is AudioDevice.BluetoothHeadset }
            ?: audio.availableAudioDevices.firstOrNull { it is AudioDevice.WiredHeadset }
            ?: audio.availableAudioDevices.firstOrNull { it is AudioDevice.Earpiece }
        val now = audio.selectedAudioDevice
        val target = if (now is AudioDevice.Speakerphone) quiet else speaker
        if (target != null) { wantSpeaker = target is AudioDevice.Speakerphone; viewPrefs.edit().putBoolean("speaker", wantSpeaker).apply(); telecomRoute(target); audio.selectDevice(target) }
        refreshOutputs()
    }

    /** The system call owns the route while it holds the call, so a move is requested from it as well as from the audio manager. */
    private fun telecomRoute(device: AudioDevice) {
        telecom.route(
            when (device) {
                is AudioDevice.Speakerphone -> TelecomBridge.SPEAKER
                is AudioDevice.BluetoothHeadset -> TelecomBridge.BLUETOOTH
                is AudioDevice.WiredHeadset -> TelecomBridge.WIRED
                else -> TelecomBridge.EARPIECE
            },
        )
    }

    private fun refreshOutputs() {
        val (list, selected) = outputsNow()
        _state.update { it.copy(outputs = list, output = selected) }
    }

    // ------------------------------------------------------------------ going live
    /** The lobby's button: place the call (or join the one in progress). [answer] is true when picking up a ring. */
    fun go(answer: Boolean = false) {
        val s = _state.value
        val roomId = s.roomId ?: return
        if (s.phase != Phase.Lobby) return
        wakeLobby()
        _state.update { it.copy(phase = Phase.Connecting, error = null) }
        CallService.start(app)
        val live = app.repo.calls.value[roomId]
        when {
            answer -> app.realtime.acceptCall(roomId)
            live == null -> app.realtime.startCall(roomId)
        }
        app.callNotifier.stop(roomId)
        connectJob = app.scope.launch {
            try {
                // Whoever starts the call makes its key: who it is for is asked while the token is on its way.
                val devices = if (live == null) async { runCatching { app.api.callDevices(roomId) }.getOrNull() } else null
                val token = app.api.callToken(roomId, app.store.deviceId, app.e2ee.devicePublicKey)
                val key = callKeys.mediaKey(roomId, token.encryption, chatEncrypted(roomId), devices)
                val r = ensureRoom()
                seal(r, key)
                r.connect(token.url, token.token, fastAudio())
                val roomAudio = audio
                roomAudio.registerAudioDeviceChangeListener { _, _ -> if (room === r && audio === roomAudio) { refreshOutputs(); applyDefaultRoute() } }
                if (_state.value.micOn && !r.localParticipant.setMicrophoneEnabled(true)) {
                    _state.update { it.copy(micOn = false, error = "The microphone could not start. Check its permission or rejoin the call.") }
                }
                if (_state.value.camOn) publishCamera()
                app.realtime.joinCall(roomId)
                _state.update { it.copy(phase = Phase.Connected, startedAt = live?.startedAt ?: System.currentTimeMillis(), ringing = live == null) }
                watchConnection()
                startBattery()
                app.scope.launch { for (wait in listOf(2000L, 4000L, 8000L)) { delay(wait); if (room === r) checkRemoteAudio("after ${wait / 1000} s") } }
                // Register with the system so headsets, watches and cars can mute and end it. The first mute report is just the starting
                // state, so only a change after it counts.
                var systemMuted: Boolean? = null
                telecom.begin(
                    roomId, s.title, video, incoming = answer,
                    onEndedBySystem = { hangup() },
                    onSystemMute = { muted ->
                        val before = systemMuted
                        systemMuted = muted
                        if (before != null && before != muted && muted == _state.value.micOn) toggleMic()
                    },
                )
                CallService.start(app)
                refreshOutputs()
                applyDefaultRoute()
                // The audio layer is still starting up when the first route is asked for and can put the sound back on its own choice, which
                // left the button saying speaker (or earpiece) while the sound came from the other one until it was pressed twice. The
                // remembered route is asked for again as the call settles.
                app.scope.launch { for (wait in listOf(700L, 1500L, 3500L)) { delay(wait); if (room === r && _state.value.phase == Phase.Connected) enforceRoute() } }
                push()
                startHeartbeat(roomId)
                watchReceivers(r)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                Log.w("Call", "connect failed", e)
                // A failed room must not be reused by the next attempt.
                hangup()
                _state.update { it.copy(phase = Phase.Failed, error = e.message ?: "Could not connect the call.") }
                runCatching { app.realtime.leaveCall(roomId) }
            }
        }
    }

    /** A voice that is talking but not arriving is subscribed to again. */
    private fun watchReceivers(r: Room) {
        receiveJob?.cancel()
        receiveJob = app.scope.launch {
            while (isActive && room === r) {
                delay(3_000)
                for (p in r.remoteParticipants.values.toList()) {
                    val pub = p.getTrackPublication(Track.Source.MICROPHONE) as? io.livekit.android.room.track.RemoteTrackPublication ?: continue
                    val track = pub.track as? io.livekit.android.room.track.RemoteAudioTrack ?: continue
                    val report = try { track.getRTCStats() } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (_: Exception) { null } ?: continue
                    if (room !== r) return@launch
                    val now = android.os.SystemClock.elapsedRealtime()
                    val recentSpeech = p.isSpeaking || lastSpeech[p.identity?.value]?.let { now - it < 1_500 } == true
                    val bytes = report.statsMap.values.filter { it.type == "inbound-rtp" }.sumOf { (it.members["bytesReceived"] as? Number)?.toLong() ?: 0L }
                    val eligible = recentSpeech && !pub.muted && p.identity?.value !in mutedForMe.value
                    if (receiveHealth.stalled(pub.sid, bytes, eligible, now)) {
                        repairing.add(pub.sid)
                        try {
                            Log.w("Call", "repair stalled receiver ${pub.sid}: remote speech with no received-byte progress")
                            pub.setSubscribed(false)
                            delay(250)
                            if (room === r && p.getTrackPublication(Track.Source.MICROPHONE) === pub) pub.setSubscribed(true)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            Log.w("Call", "receiver repair failed for ${pub.sid}", e)
                        } finally { repairing.remove(pub.sid) }
                    }
                }
            }
        }
    }

    /** Put the sound where the person last had it (a headset wins), if it is somewhere else. */
    private fun enforceRoute() {
        val list = audio.availableAudioDevices
        if (list.isEmpty()) return
        val headset = list.firstOrNull { it is AudioDevice.BluetoothHeadset } ?: list.firstOrNull { it is AudioDevice.WiredHeadset }
        val target = headset ?: if (wantSpeaker) list.firstOrNull { it is AudioDevice.Speakerphone } else list.firstOrNull { it is AudioDevice.Earpiece }
        if (target != null && audio.selectedAudioDevice?.name != target.name) {
            telecomRoute(target)
            audio.selectDevice(target)
            refreshOutputs()
        }
    }

    private var routeApplied = false
    /** First time devices are known: speaker for a video call, earpiece for a voice call, headsets always win. */
    private fun applyDefaultRoute() {
        val list = audio.availableAudioDevices
        if (list.isEmpty()) return
        val headset = list.firstOrNull { it is AudioDevice.BluetoothHeadset } ?: list.firstOrNull { it is AudioDevice.WiredHeadset }
        if (!routeApplied) {
            routeApplied = true
            val target = headset ?: if (wantSpeaker) list.firstOrNull { it is AudioDevice.Speakerphone } else list.firstOrNull { it is AudioDevice.Earpiece }
            // The system call owns the route (Samsung's above all), so the start is requested from it as well, as a tap on the button is.
            if (target != null) { telecomRoute(target); audio.selectDevice(target) }
            refreshOutputs()
        } else if (headset != null && audio.selectedAudioDevice !== headset && !_state.value.outputs.any { it.kind == CallOutput.Kind.Speaker && it.id == audio.selectedAudioDevice?.name && wantSpeaker }) {
            // A headset appeared in the middle of the call: use it unless the person picked the speaker on purpose.
        }
    }

    private suspend fun publishCamera() {
        val track = cameraTrack ?: return
        val lp = room?.localParticipant ?: return
        uplink = Uplink(CAMERA_BITRATES)
        sentCamera = track
        lp.publishVideoTrack(track, VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = videoCodec()))
    }

    private var uplink = Uplink(CAMERA_BITRATES)

    /** Looks at the line of my camera and sends it the way the line can take, without stopping the camera. */
    private suspend fun fitCameraToLine(r: Room) {
        val track = sentCamera ?: return
        if (anewJob?.isActive == true) return // two are being sent
        if (r.state != Room.State.CONNECTED || r.localParticipant.getTrackPublication(Track.Source.CAMERA)?.track !== track) return
        val report = try { track.getRTCStats() } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { null } ?: return
        val stats = report.statsMap.values
        val available = stats.filter { it.type == "candidate-pair" }.mapNotNull { (it.members["availableOutgoingBitrate"] as? Number)?.toLong() }.maxOrNull()
        val sizes = stats.filter { it.type == "outbound-rtp" && it.members["kind"] == "video" && it.members["active"] != false }
            .map { Uplink.Size(it.members["rid"] == "f", (it.members["framesPerSecond"] as? Number)?.toDouble() ?: 0.0, it.members["qualityLimitationReason"] as? String) }
        val before = uplink.sending
        val now = uplink.look(android.os.SystemClock.elapsedRealtime() / 1000, available, Uplink.heldBack(sizes), r.remoteParticipants.size == 1)
        if (now == before || room !== r || sentCamera !== track) return
        Log.i("Call", "upload of about ${(available ?: 0) / 1000} kbit/s, sending ${if (now == Uplink.Sending.One) "one picture that adapts" else "every size"}")
        val options = VideoTrackPublishOptions(name = "camera", source = Track.Source.CAMERA, videoCodec = videoCodec())
        anewJob = app.scope.launch {
            runCatching { sendAnew(r, track, if (now == Uplink.Sending.One) options.copy(simulcast = false, videoEncoding = io.livekit.android.room.track.VideoEncoding(CAMERA_BITRATE, 30)) else options) }
                .onFailure { if (it is kotlinx.coroutines.CancellationException) throw it; Log.w("Call", "the camera could not be sent anew", it) }
        }
    }

    /**
     * A track keeps the sizes it was published with. So another one with the same pictures is published, and [old] goes only once the others can be
     * expected to have the new one: they always have a picture that runs. [stopCamera] ends this at any point.
     */
    private suspend fun sendAnew(r: Room, old: LocalVideoTrack, options: VideoTrackPublishOptions) {
        val lp = r.localParticipant
        val camera = cameraTrack ?: return
        val new = if (old !== camera) camera else lp.createVideoTrack(
            name = "camera", capturer = (capturer ?: return).copy(),
            options = LocalVideoTrackOptions(captureParams = VideoCaptureParameter(1280, 720, 30)),
        ).also { cameraCopy = it; it.startCapture() }
        if (!runCatching { lp.publishVideoTrack(new, options) }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it }.getOrDefault(false)) {
            if (new !== camera) dropCopy() // the old one goes on
            return
        }
        // With nobody looking, no picture ever goes out.
        val flows = kotlinx.coroutines.withTimeoutOrNull(6_000) { while (!flows(new)) delay(200); true }
        if (flows == true) delay(3_000) // the others need a moment to get it
        sentCamera = new
        lp.unpublishTrack(old, stopOnUnpublish = false)
        if (old !== camera) dropCopy()
    }

    private suspend fun flows(track: LocalVideoTrack): Boolean {
        val report = try { track.getRTCStats() } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { null } ?: return false
        return report.statsMap.values.any { it.type == "outbound-rtp" && ((it.members["framesSent"] as? Number)?.toLong() ?: 0L) > 0 }
    }

    private fun startHeartbeat(roomId: String) {
        heartbeat?.cancel()
        heartbeat = app.scope.launch {
            while (isActive) {
                sendState(roomId)
                checkRemoteAudio("heartbeat")
                delay(10_000)
            }
        }
    }

    private fun sendState(roomId: String) {
        val s = _state.value
        app.realtime.send(buildJsonObject {
            put("t", "call.state"); put("roomId", roomId); put("mic", s.micOn); put("cam", s.camOn); put("screen", s.screenOn)
        })
    }

    private fun push() {
        val id = _state.value.roomId ?: return
        if (_state.value.phase == Phase.Connected) sendState(id)
    }

    fun hangup() {
        watchJob?.cancel(); watchJob = null
        rejoinJob?.cancel(); rejoinJob = null; rejoining = false
        network?.stop(); network = null
        lostAt = 0L
        stopMicrophoneMeter()
        tileFit.clear()
        mutedForMe.value = emptySet()
        frameRatios.clear()
        sizes.forget()
        heldPeople.clear(); heldCameras.keepOnly(emptySet())
        val s = _state.value
        val wasInCall = s.phase == Phase.Connected || s.phase == Phase.Connecting
        val roomId = s.roomId
        connectJob?.cancel()
        connectJob = null
        receiveJob?.cancel(); receiveJob = null
        receiveHealth.clear(); repairing.clear(); lastSpeech.clear()
        heartbeat?.cancel()
        stopBattery()
        telecom.end()
        val leaving = roomId != null && (s.phase == Phase.Connected || s.phase == Phase.Connecting)
        stopCamera()
        heldForBackground = false
        resting = false
        refusedNow = false; cameraRead.forget(); shareRead.forget()
        job?.cancel()
        runCatching { room?.disconnect() }
        runCatching { room?.release() }
        room = null
        holdWifi(false)
        letGoOfSound()
        // Tell the chat server only once the media room is left: it ends the call for everyone as soon as that room is empty, but if it still
        // sees me there it waits 20 s before looking again. A second word 1.5 s later covers LiveKit finishing the leave in the background.
        if (leaving && roomId != null) {
            app.realtime.leaveCall(roomId); app.repo.forgetMeInCall(roomId)
            app.scope.launch { delay(1500); if (_state.value.roomId != roomId) app.realtime.leaveCall(roomId) }
        }
        keyProvider = null
        callKeys.drop()
        routeApplied = false
        projectionWanted = false
        CallService.stop(app)
        _state.value = CallState()
        // Ended from the floating window (its own end button): there is nothing left to float, so bring the app back to full size.
        if (pipMode.value) {
            runCatching {
                app.startActivity(
                    android.content.Intent(app, org.hearth.messenger.MainActivity::class.java)
                        .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK or android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP or android.content.Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
                )
            }
        }
        pipMode.value = false
        if (wasInCall) app.sounds.play(org.hearth.messenger.notify.SoundPlayer.Kind.End)
    }

    /**
     * The call engine puts the sound back the way it found it, on its own thread. It remembers the speaker as on if an earlier call left it on, asks for
     * it again and never lets go; and after a rejoin it leaves the phone in call mode. So what this app still asks for is taken back once it is done.
     */
    private fun letGoOfSound() {
        app.scope.launch {
            delay(700)
            if (_state.value.phase == Phase.Connecting || _state.value.phase == Phase.Connected) return@launch
            val sound = app.getSystemService(android.media.AudioManager::class.java)
            runCatching {
                @Suppress("DEPRECATION")
                if (Build.VERSION.SDK_INT >= 31) sound.clearCommunicationDevice() else sound.isSpeakerphoneOn = false
                sound.mode = android.media.AudioManager.MODE_NORMAL
            }
        }
    }

    init {
        // Ended for everyone, or the server found nobody left in it. Without this the phone took the closed room for a lost connection, joined it again
        // and sat there alone. While the connection is gone the server may miss me and end the call: then I join again as before.
        app.scope.launch {
            app.realtime.frames.collect { f ->
                val s = _state.value
                fun of(key: String) = (f[key] as? kotlinx.serialization.json.JsonPrimitive)?.content
                if (of("t") == "call.end" && of("roomId") == s.roomId && s.phase == Phase.Connected && !rejoining && lostAt == 0L) {
                    Log.i("Call", "the call was ended")
                    hangup()
                }
                if (of("t") == "call.key.want" && of("roomId") == s.roomId) {
                    val to = org.hearth.messenger.data.CallDevice(of("device") ?: return@collect, of("publicKey") ?: return@collect)
                    app.scope.launch { callKeys.handOver(of("roomId") ?: return@launch, of("keyId") ?: return@launch, to) }
                }
            }
        }
    }

    // ------------------------------------------------------------------ room events
    /**
     * Everyone's voice must actually be arriving. After leaving and rejoining, a person's microphone sometimes stayed silent until they muted and
     * unmuted themselves: so what the room says about each microphone is logged (to see it in `adb logcat -s Call`), and a microphone that is not
     * subscribed is subscribed again.
     */
    /**
     * Someone's camera should show as soon as it arrives. Asking for the top layer straight away means waiting for the sender to wake that
     * layer and for the network estimate to allow it, which could take seconds. The smallest layer comes first (quick, small key frame), and
     * the full picture is asked for once the first frame is in. The time to that first frame goes to the log (`adb logcat -s Call`).
     */
    private fun quickFirstPicture(event: RoomEvent.TrackSubscribed) {
        val pub = event.publication as? io.livekit.android.room.track.RemoteTrackPublication ?: return
        val track = event.track as? io.livekit.android.room.track.RemoteVideoTrack ?: return
        val who = event.participant.identity?.value
        if (pub.source != Track.Source.CAMERA) { Log.i("Call", "screen of $who subscribed"); return }
        val r = room ?: return
        val since = android.os.SystemClock.elapsedRealtime()
        Log.i("Call", "camera of $who subscribed")
        // Sent anew while the old one still runs: no hurry then, and it shall not take its place with a small picture.
        val another = event.participant.trackPublications.values.any { it !== pub && it.source == Track.Source.CAMERA && !it.muted && it.track in pictured }
        if (!another) runCatching { pub.setVideoQuality(io.livekit.android.room.track.VideoQuality.LOW) } else fitted.add(pub)
        var raised = another
        fun raise(why: String) {
            if (raised) return
            raised = true
            fitted.add(pub)
            if (room === r) fitPictures()
            Log.i("Call", "camera of $who: full picture asked ($why) after ${android.os.SystemClock.elapsedRealtime() - since} ms")
        }
        val first = java.util.concurrent.atomic.AtomicBoolean(false)
        lateinit var sink: livekit.org.webrtc.VideoSink
        sink = livekit.org.webrtc.VideoSink { _ ->
            if (!first.compareAndSet(false, true)) return@VideoSink
            app.scope.launch {
                pictured.add(track)
                rebuild()
                if (raised) { runCatching { track.removeRenderer(sink) }; return@launch }
                Log.i("Call", "camera of $who: first frame after ${android.os.SystemClock.elapsedRealtime() - since} ms")
                runCatching { track.removeRenderer(sink) }
                delay(300)
                raise("first frame")
            }
        }
        runCatching { track.addRenderer(sink) }
        // Never stay small: if no frame comes soon, ask for the full picture anyway.
        app.scope.launch { delay(2_500); raise("timeout"); delay(10_000); runCatching { track.removeRenderer(sink) } }
    }

    private val sizes = PictureSizes()
    /** Others' cameras past their first picture, which is always asked for small. */
    private val fitted = java.util.Collections.newSetFromMap(java.util.WeakHashMap<io.livekit.android.room.track.RemoteTrackPublication, Boolean>())

    /** A tile on screen shows [identity]'s camera with this many lines (see [PictureSizes.lines]); null when it is gone. */
    fun noteTile(tile: Any, identity: String, lines: Int?) {
        if (lines == null) sizes.gone(tile) else sizes.shown(tile, identity, lines)
        fitPictures()
    }

    /** Asks for everyone's camera in the size it is shown in. */
    private fun fitPictures() {
        val r = room ?: return
        val visible = app.repo.appVisible || pipMode.value
        val now = android.os.SystemClock.elapsedRealtime()
        for (p in r.remoteParticipants.values) {
            val id = p.identity?.value ?: continue
            val pubs = p.trackPublications.values.filter { it.source == Track.Source.CAMERA && it in fitted }
            if (pubs.isEmpty()) continue
            val quality = when (sizes.look(id, visible, now)) {
                PictureSizes.Size.Small -> io.livekit.android.room.track.VideoQuality.LOW
                PictureSizes.Size.Middle -> io.livekit.android.room.track.VideoQuality.MEDIUM
                PictureSizes.Size.Full -> io.livekit.android.room.track.VideoQuality.HIGH
            }
            for (pub in pubs) runCatching { (pub as io.livekit.android.room.track.RemoteTrackPublication).setVideoQuality(quality) }
        }
    }

    private fun checkRemoteAudio(reason: String) {
        val r = room ?: return
        for (p in r.remoteParticipants.values) {
            val pub = p.getTrackPublication(Track.Source.MICROPHONE) as? io.livekit.android.room.track.RemoteTrackPublication ?: continue
            android.util.Log.i("Call", "voice of ${p.identity?.value}: $reason, subscribed=${pub.subscribed}, track=${pub.track != null}, muted=${pub.muted}")
            if (!pub.subscribed && pub.sid !in repairing) runCatching { pub.setSubscribed(true) }
            (pub.track as? io.livekit.android.room.track.RemoteAudioTrack)?.let { runCatching { it.setVolume(if (p.identity?.value in mutedForMe.value) 0.0 else 1.0) } }
        }
    }

    private fun onEvent(event: RoomEvent) {
        if (event.room !== room) return
        if (event is RoomEvent.ActiveSpeakersChanged) {
            val now = android.os.SystemClock.elapsedRealtime()
            for (p in event.speakers) p.identity?.value?.let { lastSpeech[it] = now }
        }
        if (event is RoomEvent.Reconnected) {
            receiveHealth.clear(); checkRemoteAudio("reconnected")
            pulse.reset(android.os.SystemClock.elapsedRealtime())
            uplink.newLine(android.os.SystemClock.elapsedRealtime() / 1000)
            event.room.setReconnectionType(io.livekit.android.room.ReconnectType.DEFAULT)
            _state.update { it.copy(reconnecting = false) }
        }
        if (event is RoomEvent.Reconnecting) _state.update { it.copy(reconnecting = true) }
        if (event is RoomEvent.TrackE2EEStateEvent) android.util.Log.d("HearthE2EE", "track ${event.publication.sid} ${event.participant.identity} -> ${event.state}")
        when (event) {
            is RoomEvent.Disconnected -> if (_state.value.phase == Phase.Connected) {
                if (event.reason in FINAL) { hangup(); return }
                // LiveKit ran out of its own retries: not the end of the call. The watchdog joins again once the network is back.
                if (lostAt == 0L) lostAt = android.os.SystemClock.elapsedRealtime()
                _state.update { it.copy(reconnecting = true) }
                Log.w("Call", "room disconnected (${event.reason}); waiting to rejoin")
                if (watchJob?.isActive != true) watchConnection()
                return
            }
            is RoomEvent.TrackSubscribed -> {
                checkRemoteAudio(event.javaClass.simpleName)
                quickFirstPicture(event)
            }
            is RoomEvent.TrackPublished, is RoomEvent.TrackSubscriptionFailed, is RoomEvent.TrackUnsubscribed -> checkRemoteAudio(event.javaClass.simpleName)
            is RoomEvent.ParticipantConnected -> {
                checkRemoteAudio(event.javaClass.simpleName)
                // Someone who joins late still hears that my battery is low.
                if (told) lastBattery?.let { (level, charging) -> if (!charging) tellBattery(level, false) }
            }
            is RoomEvent.DataReceived -> if (event.topic == LowBattery.TOPIC || event.topic == org.hearth.messenger.data.StoredNames.OLD_BATTERY_TOPIC) onPeerBattery(event.participant?.identity?.value, event.data)
            is RoomEvent.ParticipantDisconnected -> {
                val gone = event.participant.identity?.value
                if (gone != null) _state.update { it.copy(peerBattery = it.peerBattery - gone) }
                // A one-to-one call ends when the other person leaves, as a phone call does. LiveKit only reports a
                // disconnect after its own reconnect window, and the short wait covers them rejoining on another device.
                // che's rule: a call stays open while anyone is still in it, so the other person can come back. It ends only when you leave.
            }
            else -> {}
        }
        rebuild()
    }

    private var watchJob: kotlinx.coroutines.Job? = null
    private var rejoinJob: Job? = null
    private var rejoining = false
    private var network: CallNetwork? = null
    private var pulse = Pulse()
    private var movedAt = 0L
    /** When the call last lost its connection; kept across a rejoin so the give-up time counts the whole outage. 0 while fine. */
    private var lostAt = 0L
    private var rejoinedAt = 0L

    private fun networkUp(): Boolean = runCatching {
        val cm = app.getSystemService(android.net.ConnectivityManager::class.java)
        cm.getNetworkCapabilities(cm.activeNetwork)?.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    }.getOrDefault(true)

    /** What went over the call's connections so far, or null when it can't be read. */
    private suspend fun traffic(r: Room): Traffic? {
        var total: Traffic? = null
        for (ask in listOf(r::getPublisherRTCStats, r::getSubscriberRTCStats)) {
            val report = kotlinx.coroutines.withTimeoutOrNull(2_000) {
                kotlinx.coroutines.suspendCancellableCoroutine<livekit.org.webrtc.RTCStatsReport?> { c ->
                    runCatching { ask { if (c.isActive) c.resumeWith(Result.success(it)) } }.onFailure { if (c.isActive) c.resumeWith(Result.success(null)) }
                }
            } ?: continue
            for (s in report.statsMap.values) if (s.type == "candidate-pair") {
                fun count(name: String) = (s.members[name] as? Number)?.toLong() ?: 0L
                val t = total ?: Traffic(0, 0, 0)
                total = Traffic(t.received + count("bytesReceived"), t.answers + count("responsesReceived"), t.sent + count("bytesSent"))
            }
        }
        return total
    }

    /**
     * Moves the call over to the network the phone has now. The old socket is closed, which makes LiveKit repair the call at once instead of when it
     * notices. It is a new connection, not a repair of the old one: after a repair the server goes on believing the line to be as slow as in the
     * old network's last moments, and pictures stay tiny for minutes.
     */
    private fun moveOver(why: String, silent: Long) {
        val r = room ?: return
        val now = android.os.SystemClock.elapsedRealtime()
        if (rejoining || _state.value.phase != Phase.Connected || r.state != Room.State.CONNECTED || now - movedAt < 10_000) return
        movedAt = now
        Log.w("Call", "$why, moving the call over (silent for $silent ms)")
        r.setReconnectionType(io.livekit.android.room.ReconnectType.FORCE_FULL_RECONNECT)
        app.scope.launch(kotlinx.coroutines.Dispatchers.IO) { sockets.closeAll() }
    }

    /**
     * Watches the call for the whole time it is up. LiveKit's own state alone is not enough: a repair can stall while the room still says
     * CONNECTED, so a call also counts as lost when the phone has no network, or when nothing arrives any more (see [Pulse]). While lost
     * the screen says "Reconnecting…"; if it is still lost 15 s on with the network up, the room is left and joined again with a new token; after
     * [GIVE_UP_MS] the call ends.
     */
    private fun watchConnection() {
        val r = room ?: return
        watchJob?.cancel()
        pulse = Pulse()
        if (network == null) network = CallNetwork(app) { app.scope.launch { moveOver("the network changed", 0) } }.also { it.start() }
        watchJob = app.scope.launch {
            while (isActive && room === r && _state.value.phase == Phase.Connected) {
                val silent = pulse.look(android.os.SystemClock.elapsedRealtime(), traffic(r))
                val now = android.os.SystemClock.elapsedRealtime()
                val net = networkUp()
                fitPictures()
                // CONNECTING is the first moment of a join (or a rejoin), not a loss.
                val ok = (r.state == Room.State.CONNECTED || r.state == Room.State.CONNECTING) && net && silent < SILENT_MS
                if (ok) {
                    if (lostAt != 0L) { lostAt = 0L; _state.update { it.copy(reconnecting = false) } }
                    runCatching { fitCameraToLine(r) }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it; Log.w("Call", "the camera could not be sent anew", it) }
                    runCatching { watchReadable(r) }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it }
                    runCatching { fitShareToLine(r) }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it }
                } else {
                    if (lostAt == 0L) { lostAt = now; _state.update { it.copy(reconnecting = true) }; Log.w("Call", "connection lost: state=${r.state} net=$net silent=$silent") }
                    if (net && silent >= SILENT_MS) moveOver("nothing arrives", silent)
                    when {
                        now - lostAt > GIVE_UP_MS -> { Log.w("Call", "giving up after ${GIVE_UP_MS / 1000} s"); hangup(); return@launch }
                        net && now - rejoinedAt > 15_000 && (now - lostAt > 15_000 || r.state == Room.State.DISCONNECTED) -> { rejoin("lost for ${(now - lostAt) / 1000} s with the network up"); return@launch }
                    }
                }
                delay(1000)
            }
        }
    }

    /**
     * Leaves the stuck room and joins the same call again with a fresh token, keeping the microphone and camera as they were. A try that fails is
     * followed by another: the call goes on for the others, so it only ends here when I leave, am no longer in the chat, or after [GIVE_UP_MS].
     */
    private fun rejoin(reason: String) {
        if (rejoining) return
        val roomId = _state.value.roomId ?: return
        val wasCam = _state.value.camOn
        rejoining = true
        val since = if (lostAt != 0L) lostAt else android.os.SystemClock.elapsedRealtime()
        Log.w("Call", "rejoin: $reason")
        rejoinJob = app.scope.launch {
            var tries = 0
            while (isActive) {
                try {
                    joinAgain(roomId, wasCam)
                    rejoining = false
                    lostAt = 0L
                    _state.update { it.copy(reconnecting = false) }
                    rebuild()
                    watchConnection()
                    return@launch
                } catch (e: Exception) {
                    if (e is kotlinx.coroutines.CancellationException) throw e
                    Log.w("Call", "rejoin failed (try ${++tries})", e)
                    val refused = e is org.hearth.messenger.data.ApiException && (e.status == 403 || e.status == 404)
                    if (refused || android.os.SystemClock.elapsedRealtime() - since > GIVE_UP_MS) { hangup(); return@launch }
                }
                delay(minOf(1_000L shl minOf(tries - 1, 4), 10_000L))
                while (!networkUp()) {
                    if (android.os.SystemClock.elapsedRealtime() - since > GIVE_UP_MS) { hangup(); return@launch }
                    delay(500)
                }
            }
        }
    }

    private suspend fun joinAgain(roomId: String, wasCam: Boolean) {
        rejoinedAt = android.os.SystemClock.elapsedRealtime()
        receiveJob?.cancel(); receiveJob = null
        stopMicrophoneMeter(); receiveHealth.clear(); repairing.clear()
        stopCamera()
        job?.cancel()
        val old = room
        room = null
        runCatching { old?.disconnect() }; runCatching { old?.release() }
        heldPeople.clear(); heldCameras.keepOnly(emptySet())
        // The pictures belonged to the old room.
        _state.update { s -> s.copy(reconnecting = true, camOn = wasCam, people = s.people.map { if (it.isLocal) it else it.copy(camera = null, screen = null, speaking = false) }) }
        // The chat connection from before the outage is probably dead too: the call join below must not be lost on it.
        app.realtime.renew()
        val token = app.api.callToken(roomId, app.store.deviceId, app.e2ee.devicePublicKey)
        val key = callKeys.mediaKey(roomId, token.encryption, chatEncrypted(roomId))
        val r = ensureRoom()
        seal(r, key)
        r.connect(token.url, token.token, fastAudio())
        if (_state.value.micOn) r.localParticipant.setMicrophoneEnabled(true)
        if (wasCam) { startCamera(); publishCamera() }
        app.realtime.joinCall(roomId)
        watchReceivers(r)
        routeApplied = false
        refreshOutputs(); applyDefaultRoute()
    }

    private fun stopMicrophoneMeter() {
        meterGeneration++
        meterJob?.cancel(); meterJob = null
        val sink = meterSink
        if (sink != null) runCatching { meterTrack?.removeSink(sink) }
        meterTrack = null; meterSink = null
        microphoneActivity = MicrophoneActivity(); localSpeaking = false
    }

    private fun updateMicrophoneMeter(r: Room) {
        val track = r.localParticipant.getTrackPublication(Track.Source.MICROPHONE)?.track as? io.livekit.android.room.track.LocalAudioTrack
        if (track === meterTrack) return
        stopMicrophoneMeter()
        if (track == null) return
        val generation = meterGeneration
        val activity = microphoneActivity
        val sink = livekit.org.webrtc.AudioTrackSink { data, bits, _, _, _, _ ->
            if (meterGeneration == generation) activity.accept(data, bits, android.os.SystemClock.elapsedRealtime())
        }
        meterTrack = track; meterSink = sink
        runCatching { track.addSink(sink) }.onFailure { stopMicrophoneMeter(); return }
        meterJob = app.scope.launch {
            var hadSamples = false
            while (isActive && room === r) {
                delay(50)
                val speaking = activity.active(android.os.SystemClock.elapsedRealtime(), _state.value.micOn && r.localParticipant.isMicrophoneEnabled)
                if (speaking != localSpeaking || hadSamples != activity.hasSamples) {
                    hadSamples = activity.hasSamples; localSpeaking = speaking; rebuild()
                }
            }
        }
    }

    private val heldCameras = HeldCameras<VideoTrack>()
    private val heldPeople = HeldPeople<CallPerson> { it.identity }
    /** Others' cameras that have shown a picture. */
    private val pictured = java.util.Collections.newSetFromMap(java.util.WeakHashMap<Track, Boolean>())
    private var heldJob: Job? = null

    /** The camera to show for someone else: the last one for a moment longer when it is sent anew. */
    private fun shownCamera(id: String, now: CameraNow<VideoTrack>): VideoTrack? {
        val shown = heldCameras.look(id, android.os.SystemClock.elapsedRealtime(), now)
        shown.again?.let(::rebuildIn)
        return shown.track
    }

    private fun rebuildIn(ms: Long) {
        heldJob?.cancel()
        heldJob = app.scope.launch { delay(minOf(ms, HeldCameras.GONE_MS) + 20); rebuild() }
    }

    private fun rebuild() {
        val r = room ?: return
        // LiveKit empties its lists while it repairs the call: who was here stays, with their last picture, until it is back.
        val reconnecting = _state.value.reconnecting
        if (reconnecting) { heldCameras.renew(); heldPeople.renew() }
        updateMicrophoneMeter(r)
        val me = app.repo.me.value
        fun person(p: Participant, local: Boolean): CallPerson {
            val identity = p.identity?.value ?: ""
            val userId = identity.substringBefore(':')
            val user = app.repo.users.value[userId]
            // While a camera is sent anew there are two for a moment: the new one counts once it has a picture.
            val cams = p.trackPublications.values.filter { it.source == Track.Source.CAMERA }
            val working = cams.filter { it.track != null && !it.muted }
            val cam = working.lastOrNull { it.track in pictured } ?: working.lastOrNull() ?: cams.lastOrNull()
            val on = cam?.track != null && !cam.muted
            val live = cam?.track as? VideoTrack
            val camera = if (local) cameraTrack ?: live else shownCamera(
                identity,
                when {
                    on && live != null -> CameraNow.On(live)
                    cam == null -> CameraNow.None
                    cam.muted -> CameraNow.Muted
                    else -> CameraNow.Coming
                },
            )
            val screen = p.getTrackPublication(Track.Source.SCREEN_SHARE)
            return CallPerson(
                identity = identity, userId = userId,
                name = if (local) (me?.displayName ?: "You") else user?.displayName?.ifBlank { null } ?: p.name ?: "Someone",
                isLocal = local,
                micOn = p.isMicrophoneEnabled,
                camOn = if (local) on else camera != null,
                speaking = if (local && microphoneActivity.hasSamples) localSpeaking else p.isSpeaking,
                camera = camera,
                screen = screen?.track as? VideoTrack,
                mutedByMe = !local && identity in mutedForMe.value,
                screenRatio = screen?.dimensions?.let { if (it.width > 0 && it.height > 0) it.width.toFloat() / it.height else null } ?: (16f / 9f),
            )
        }
        // Volume is applied on track events and user choices, not every speaker-level update.
        val others = heldPeople.look(android.os.SystemClock.elapsedRealtime(), r.remoteParticipants.values.map { person(it, false) })
        others.again?.let(::rebuildIn)
        heldCameras.keepOnly(others.people.mapTo(HashSet()) { it.identity })
        val live = listOf(person(r.localParticipant, true)) + others.people
        // Microphone and camera are kept as they were too: during an outage nothing is known, so nothing is claimed muted or off.
        val before = _state.value.people
        val people = if (!reconnecting) live else live.map { p -> before.firstOrNull { it.identity == p.identity }?.let { b -> p.copy(micOn = b.micOn, camOn = b.camOn, camera = p.camera ?: b.camera) } ?: p }
        // The floating window shows the speaker's (or first) camera: take that picture's shape.
        val shown = r.remoteParticipants.values.firstOrNull { it.isSpeaking && it.getTrackPublication(Track.Source.CAMERA)?.track != null }
            ?: r.remoteParticipants.values.firstOrNull { it.getTrackPublication(Track.Source.CAMERA)?.track != null }
        if (r.remoteParticipants.size >= 2) {
            // A group's window keeps one shape whoever is shown (it follows the speaker, and a window that changes shape with every speaker jumps about).
            pipIdentity = null
            setPipRatio(4f / 3f)
        } else {
            pipIdentity = shown?.identity?.value
            val dim = shown?.getTrackPublication(Track.Source.CAMERA)?.dimensions
            val seen = pipIdentity?.let { frameRatios[it] }
            if (seen != null) setPipRatio(seen)
            else if (dim != null && dim.width > 0 && dim.height > 0) setPipRatio(dim.width.toFloat() / dim.height)
        }
        val sharing = r.localParticipant.getTrackPublication(Track.Source.SCREEN_SHARE) != null
        if (!sharing && projectionWanted && !sharingStarting) { projectionWanted = false; CallService.start(app) } // the system's own stop chip ended it
        val changed = sharing != _state.value.screenOn
        _state.update { it.copy(people = people, screenOn = sharing) }
        if (changed) push()
    }

    // ------------------------------------------------------------------ picture in picture
    fun onLeaveHint(activity: Activity) {
        Log.i("Call", "leave hint, phase=" + _state.value.phase)
        if (_state.value.phase != Phase.Connected || Build.VERSION.SDK_INT < 26) return
        fun attempt(n: Int) {
            runCatching { activity.enterPictureInPictureMode(pipParams(activity)) }
                .onSuccess {
                    Log.i("Call", "entered pip: $it (try $n)")
                    // The system sometimes says no while the screen is still changing over; ask again a moment later, a few times.
                    if (!it && n < 3 && !pipMode.value) android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ if (!pipMode.value && !activity.isFinishing) attempt(n + 1) }, 150)
                }
                .onFailure { Log.w("Call", "pip failed", it) }
        }
        attempt(1)
    }

    fun pipParams(context: Context): PictureInPictureParams {
        val builder = PictureInPictureParams.Builder().setAspectRatio(Rational(Math.round(pipRatio.value * 1000), 1000))
        val actions = ArrayList<RemoteAction>()
        fun action(code: Int, name: String, label: String, icon: Int): RemoteAction {
            val intent = Intent(context, NotificationActionReceiver::class.java).setAction(name)
            val pending = PendingIntent.getBroadcast(context, code, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
            return RemoteAction(Icon.createWithResource(context, icon), label, label, pending)
        }
        val micOn = _state.value.micOn
        actions += action(1, ACTION_MUTE, if (micOn) "Mute" else "Unmute", if (micOn) R.drawable.pip_mic else R.drawable.pip_mic_off)
        actions += action(2, ACTION_HANGUP, "End call", R.drawable.pip_call_end)
        builder.setActions(actions)
        if (Build.VERSION.SDK_INT >= 31) builder.setAutoEnterEnabled(_state.value.phase == Phase.Connected)
        return builder.build()
    }

    companion object {
        private const val BACKGROUND_FAILED = "Your background isn't working, so your camera is off. Turn the background off to get the camera back."
        private const val GIVE_UP_MS = 600_000L
        /** Nothing heard for this long is a dead line. */
        private const val SILENT_MS = 5_000L
        /** What LiveKit sends 720p with, and all its sizes together (1700 + 450 + 160 kbit/s). */
        private const val CAMERA_BITRATE = 1_700_000
        private const val CAMERA_BITRATES = 2_310_000L
        /** The call was ended on purpose: it was closed, I was taken out of it, or I joined it somewhere else. */
        private val FINAL = setOf(
            io.livekit.android.events.DisconnectReason.CLIENT_INITIATED, io.livekit.android.events.DisconnectReason.DUPLICATE_IDENTITY,
            io.livekit.android.events.DisconnectReason.PARTICIPANT_REMOVED, io.livekit.android.events.DisconnectReason.ROOM_DELETED,
            io.livekit.android.events.DisconnectReason.ROOM_CLOSED,
        )
        const val ACTION_MUTE = "org.hearth.messenger.CALL_MUTE"
        const val ACTION_HANGUP = "org.hearth.messenger.CALL_HANGUP"
    }
}
