package org.hearth.messenger.ui.hearth.call

import android.Manifest
import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.VideocamOff
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.DisposableEffect
import androidx.core.content.ContextCompat
import android.content.pm.PackageManager
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.composable
import androidx.navigation.navArgument
import kotlinx.coroutines.delay
import org.hearth.messenger.call.CallController
import org.hearth.messenger.call.CallPerson
import org.hearth.messenger.call.CallState
import org.hearth.messenger.call.Phase
import org.hearth.messenger.call.VideoView
import org.hearth.messenger.call.leaveCall
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.CALL_ROUTE
import org.hearth.messenger.ui.LeaveWhenCallOver
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.hearth.pictureOf

/*
 * The call screens drawn with the Hearth views (CallViews.kt). Only the look changed: the logic is call/CallScreen.kt's and IncomingCall.kt's,
 * and every action goes to the same CallController calls. One kind of call: a video call where the camera can be off.
 */

/** The same route as call/CallScreen.kt's callRoutes, drawing the Hearth call screen. */
fun hearthCallRoutes(builder: NavGraphBuilder, nav: NavHostController) {
    builder.composable(
        CALL_ROUTE,
        arguments = listOf(
            navArgument("roomId") { type = NavType.StringType },
            navArgument("video") { type = NavType.BoolType; defaultValue = true },
            navArgument("answer") { type = NavType.BoolType; defaultValue = false },
        ),
    ) { entry ->
        HearthTheme {
            HearthCallScreen(
                nav, entry.arguments?.getString("roomId") ?: "",
                entry.arguments?.getBoolean("video") ?: true, entry.arguments?.getBoolean("answer") ?: false,
            )
        }
    }
}

@Composable
fun HearthCallScreen(nav: NavHostController, roomId: String, video: Boolean, answer: Boolean) {
    val context = LocalContext.current
    // A keyboard left open in the chat the call started from would sit over the answer and hang-up buttons.
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    LaunchedEffect(Unit) { focus.clearFocus(); keyboard?.hide() }
    val app = context.hearth
    val controller = app.callController ?: CallController(app).also { app.callController = it }
    val state by controller.state.collectAsState()
    val pip by controller.pipMode.collectAsState()

    // Permissions, one prompt at a time: the microphone first (a call needs it), then the camera only when the call wants it. The camera is
    // optional: saying no to it opens the call with the camera off. Until both prompts are answered nothing here may leave the screen.
    fun granted(p: String) = ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED
    var asking by rememberSaveable(roomId) { mutableStateOf(false) }
    var settled by rememberSaveable(roomId) { mutableStateOf(false) }
    fun open(cameraOk: Boolean) {
        asking = false
        settled = true
        controller.openLobby(roomId, video && cameraOk)
        // The camera may still be wanted from last time's choice; without the permission it cannot start, so the lobby opens with it off.
        if (!cameraOk && controller.state.value.camOn) controller.toggleCamera()
        if (answer) controller.go(answer = true)
    }
    val cameraPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok -> open(ok) }
    val micPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        when {
            !ok -> { asking = false; settled = true; nav.leaveCall() }
            video && !granted(Manifest.permission.CAMERA) -> cameraPerm.launch(Manifest.permission.CAMERA)
            else -> open(granted(Manifest.permission.CAMERA))
        }
    }
    LaunchedEffect(roomId) {
        if (state.roomId == roomId && state.phase != Phase.Idle) { settled = true; return@LaunchedEffect } // already in it: come back to it
        if (asking || settled) return@LaunchedEffect
        asking = true
        micPerm.launch(Manifest.permission.RECORD_AUDIO)
    }
    // The call ended (hung up, dropped, declined), or this screen came back after it had: leave, never sit here empty.
    LeaveWhenCallOver(roomId, idle = state.phase == Phase.Idle, settled = settled) { nav.leaveCall() }
    // The call screens are dark: the status and navigation bar icons go light while one shows.
    LightBarIcons()
    // Back from a call goes back to the chats with the call still running (a bar across the top returns to it).
    BackHandler(enabled = state.phase == Phase.Connected) { nav.leaveCall() }
    BackHandler(enabled = state.phase == Phase.Lobby) { controller.hangup(); nav.leaveCall() }

    Box(Modifier.fillMaxSize().background(H.Dark)) {
        when (state.phase) {
            Phase.Lobby, Phase.Failed -> HearthLobby(controller, state, answer) { nav.leaveCall() }
            Phase.Connecting, Phase.Connected -> HearthInCall(controller, state, pip) { nav.leaveCall() }
            Phase.Idle -> {}
        }
    }
}

/** The sound outputs, when there are more than the two a tap can switch between. */
@Composable
private fun OutputMenu(controller: CallController, state: CallState, onDismiss: () -> Unit) {
    HearthMenu("Audio output", state.outputs.map { o -> MenuItem(o.label, checked = state.output?.id == o.id) { controller.selectOutput(o) } }, onDismiss)
}

private fun lensWord(l: org.hearth.messenger.call.Lens) = if (l.front) "Front" else l.label.substringAfterLast(' ')

// ----------------------------------------------------------------------------------------------- before joining

@Composable
private fun HearthLobby(controller: CallController, state: CallState, answering: Boolean, onClose: () -> Unit) {
    val context = LocalContext.current
    val mirrorSelf by context.hearth.prefs.mirrorSelfPicture.collectAsState()
    val askCamera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok -> if (ok && !controller.state.value.camOn) controller.toggleCamera() }
    var outputs by remember { mutableStateOf(false) }
    fun audio() { if (state.outputs.size > 2) outputs = true else controller.toggleSpeaker() }
    // The level bar: the lobby has no call audio yet, so it listens on its own while the mic is on, and lets go before joining.
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val meter = remember { org.hearth.messenger.call.LobbyMicMeter(scope) }
    val listen = state.micOn && state.phase == Phase.Lobby &&
        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    androidx.compose.runtime.DisposableEffect(listen) {
        if (listen) meter.start() else meter.stop()
        onDispose { meter.stop() }
    }
    // Out of sight: the camera and the microphone rest. Done here and not by a composition, because nothing is composed while the screen is hidden.
    val listening by androidx.compose.runtime.rememberUpdatedState(listen)
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    androidx.compose.runtime.DisposableEffect(lifecycle) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) { meter.stop(); controller.restLobby() }
            if (event == androidx.lifecycle.Lifecycle.Event.ON_START) { controller.wakeLobby(); if (listening) meter.start() }
        }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
    val micLevel by meter.level.collectAsState()
    PreCallView(
        state = PreCallState(
            title = state.title,
            lenses = state.lenses.map { CameraLens(it.id, lensWord(it), it.front) },
            selectedLensId = state.lens?.id,
            audioRoute = state.output?.label ?: "Speaker",
            cameraAllowed = state.lenses.isNotEmpty(),
            micOn = state.micOn,
            micLevel = micLevel,
            cameraOn = state.camOn,
            error = state.error,
            joinLabel = if (answering) "Answer" else if (controller.liveCallExists(state.roomId)) "Join call" else "Start call",
            joinEnabled = state.phase == Phase.Lobby,
        ),
        onBack = { controller.hangup(); onClose() },
        onLens = { id -> state.lenses.firstOrNull { it.id == id }?.let(controller::selectLens) },
        onAudioOutput = { audio() },
        // One kind of call: joining with the camera off is the same call with the camera switched off first.
        onJoinCameraOff = { meter.stop(); if (state.camOn) controller.toggleCamera(); controller.go(answer = answering) },
        onJoin = { meter.stop(); controller.go(answer = answering) },
        preview = {
            if (state.camOn && state.preview != null) {
                VideoView(controller.room, state.preview, Modifier.fillMaxSize(), mirror = mirrorSelf && state.lens?.front == true)
            } else {
                Icon(Icons.Filled.VideocamOff, null, tint = Color.White.copy(alpha = 0.5f), modifier = Modifier.size(56.dp).align(Alignment.Center))
            }
        },
        onMic = { controller.toggleMic() },
        onCamera = if (state.lenses.isNotEmpty()) ({
            // Turning the camera on after saying no to it at the start asks for it then.
            if (!state.camOn && ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) askCamera.launch(Manifest.permission.CAMERA)
            else controller.toggleCamera()
        }) else null,
    )
    if (outputs) OutputMenu(controller, state) { outputs = false }
}

// ----------------------------------------------------------------------------------------------- in a call

private const val SCREEN = "screen:"

@Composable
private fun HearthInCall(controller: CallController, state: CallState, pip: Boolean, onMinimize: () -> Unit) {
    val context = LocalContext.current
    val app = context.hearth
    val others = state.people.filter { !it.isLocal }
    val me = state.people.firstOrNull { it.isLocal }

    val users by app.repo.users.collectAsState()
    val server = app.store.server
    // The floating window (picture in picture) shows only video: no controls, nothing to tap.
    if (pip) {
        val speaker = rememberFocus(others, needCamera = false) ?: others.firstOrNull { it.camOn } ?: others.firstOrNull() ?: me
        if (speaker != null) PersonVideo(controller, speaker, pictureOf(users[speaker.userId], server, speaker.name), big = false, forceFit = true)
        return
    }

    val shownFit by controller.shownFit.collectAsState()
    var outputs by remember { mutableStateOf(false) }
    var settings by remember { mutableStateOf(false) }
    var shareQuality by remember { mutableStateOf(controller.shareQuality) }
    var menuFor by remember { mutableStateOf<String?>(null) }
    var pinned by remember { mutableStateOf<String?>(null) }
    val gridChosen by controller.gridLayout.collectAsState()
    val shareLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val data = r.data
        if (r.resultCode == Activity.RESULT_OK && data != null) controller.startScreen(data)
    }

    // Notices: the call's own error, your low battery (until dismissed), other people's low battery (fading by themselves after a while).
    var errorHidden by remember(state.error) { mutableStateOf(false) }
    var ownBatteryHidden by remember(state.lowBattery) { mutableStateOf(false) }
    var hiddenPeers by remember { mutableStateOf(setOf<String>()) }
    val notices = buildList {
        state.error?.takeIf { !errorHidden }?.let { add(it to "error") }
        state.lowBattery?.takeIf { !ownBatteryHidden }?.let { add("Your battery is at $it%. Plug in now and use a fast charger." to "own") }
        state.peerBattery.forEach { (id, p) -> val k = "$id@${p.level}"; if (k !in hiddenPeers) add("${p.name}'s battery is at ${p.level}%." to k) }
    }
    state.peerBattery.forEach { (id, p) ->
        val k = "$id@${p.level}"
        key(k) { LaunchedEffect(k) { delay(12_000); hiddenPeers = hiddenPeers + k } }
    }
    val notice = notices.firstOrNull()

    // Someone sharing a screen: it gets its own tile, shown large unless a tile was picked. My own share has a tile too, but it only gets
    // large when it is tapped: with the whole phone shared, it mostly shows this call again.
    val theirs = others.filter { it.screen != null }
    val sharers = theirs + state.people.filter { it.isLocal && it.screen != null }
    val group = others.size >= 2
    val focus = rememberFocus(others, needCamera = false)
    val featured = pinned?.takeIf { id -> id == me?.identity || state.people.any { it.identity == id } || sharers.any { SCREEN + it.identity == id } }
        ?: theirs.firstOrNull()?.let { SCREEN + it.identity }
        ?: focus?.identity ?: me?.identity
    // A new share takes the large place again, also after the last one was left for the grid.
    var shareLeft by remember(theirs.firstOrNull()?.identity) { mutableStateOf(false) }
    val grid = showsGrid(gridChosen, pinned = pinned != null && featured == pinned, sharing = theirs.isNotEmpty(), shareLeft = shareLeft)
    // In a group the pictures are fitted or filled together; in a one-to-one call the large picture says what the button does.
    if (group || theirs.isNotEmpty()) SideEffect { controller.shownFit.value = controller.gridFit() }

    val people = buildList {
        for (s in sharers) add(CallParticipant(SCREEN + s.identity, if (s.isLocal) "Your screen" else "${s.name}'s screen"))
        for (p in state.people) {
            val micOn = if (p.isLocal) state.micOn else p.micOn
            add(
                CallParticipant(
                    id = p.identity, name = if (p.isLocal) "You" else p.name,
                    speaking = p.speaking && micOn, muted = !micOn, cameraOff = !p.camOn, isLocal = p.isLocal,
                    picture = pictureOf(users[p.userId], server, p.name), mutedForMe = p.mutedByMe, canMuteForMe = !p.isLocal,
                ),
            )
        }
    }

    InCallView(
        state = InCallState(
            title = state.title,
            participants = people,
            startedAt = state.startedAt,
            securityTag = if (app.repo.room(state.roomId ?: "")?.encrypted == true) "Encrypted" else null,
            notice = notice?.first,
            micMuted = !state.micOn,
            cameraOn = state.camOn,
            audioRoute = state.output?.label ?: "Speaker",
            sharingScreen = state.screenOn,
            status = when {
                state.reconnecting -> "Reconnecting\u2026"
                state.phase == Phase.Connecting -> "Connecting\u2026"
                others.isEmpty() -> if (state.ringing) "Ringing\u2026" else "Waiting for others"
                else -> null
            },
            featuredId = featured,
            grid = grid,
        ),
        onBack = onMinimize,
        onDismissNotice = {
            when (val k = notice?.second) {
                null -> {}
                "error" -> errorHidden = true
                "own" -> ownBatteryHidden = true
                else -> hiddenPeers = hiddenPeers + k
            }
        },
        onStopSharing = { controller.stopScreen() },
        onMute = { controller.toggleMic() },
        onCamera = { controller.toggleCamera() },
        onAudio = { if (state.outputs.size > 2) outputs = true else controller.toggleSpeaker() },
        onSettings = { settings = true },
        onLeave = { controller.hangup(); onMinimize() },
        video = { tile ->
            val big = !grid && tile.id == featured
            if (tile.id.startsWith(SCREEN)) {
                val sharer = sharers.firstOrNull { SCREEN + it.identity == tile.id }
                if (sharer != null) ScreenVideo(controller, sharer)
            } else {
                val person = state.people.firstOrNull { it.identity == tile.id }
                if (person != null) {
                    PersonVideo(controller, person, tile.picture, big = big && !group && theirs.isEmpty())
                    // Flipping the camera lives on your own picture, so the button row stays uncrowded.
                    if (person.isLocal && person.camOn && state.lenses.size > 1) Box(
                        Modifier.align(Alignment.TopEnd).padding(6.dp).size(if (big) 40.dp else 32.dp).clip(CircleShape)
                            .background(Color.Black.copy(alpha = 0.45f)).clickable { controller.flipCamera() },
                        contentAlignment = Alignment.Center,
                    ) { Icon(Icons.Filled.Cameraswitch, "Flip camera", tint = Color.White, modifier = Modifier.size(if (big) 22.dp else 18.dp)) }
                }
            }
        },
        onTileClick = { t ->
            if (grid || featured != t.id) pinned = t.id
            else { pinned = null; shareLeft = true } // with Grid chosen, back to it
        },
        onMuteForMe = { t -> controller.toggleMuteFor(t.id) },
        onTileLongClick = { t -> menuFor = t.id },
    )

    if (outputs) OutputMenu(controller, state) { outputs = false }
    if (settings) {
        val mirrorSelf by app.prefs.mirrorSelfPicture.collectAsState()
        val background by app.prefs.callBackground.collectAsState()
        val colour by app.prefs.callColour.collectAsState()
        val echo by app.prefs.softwareEcho.collectAsState()
        val lessNoise by app.prefs.lessNoise.collectAsState()
        val qualities = CallController.ShareQuality.entries
        CallSettings(
            CallSettingsState(
                sharingScreen = state.screenOn, qualities = qualities.map { "${it.label} \u00B7 ${it.note}" }, quality = shareQuality.ordinal, qualityLabel = shareQuality.label,
                lenses = state.lenses.map { CameraLens(it.id, lensWord(it), it.front) }, lensId = state.lens?.id,
                background = background, colour = colour, mirror = mirrorSelf, fitVideo = shownFit, extraEcho = echo, lessNoise = lessNoise, grid = grid,
            ),
            onShareScreen = {
                settings = false
                // Also while sharing: it asks again, and closing it changes nothing. "Stop sharing" is on the call itself.
                shareLauncher.launch(context.getSystemService(android.media.projection.MediaProjectionManager::class.java).createScreenCaptureIntent())
            },
            onQuality = { controller.shareQuality = qualities[it]; shareQuality = qualities[it] },
            onLens = { id -> state.lenses.firstOrNull { it.id == id }?.let(controller::selectLens) },
            onBackground = controller::setBackground,
            onColour = app.prefs::setCallColour,
            onMirror = app.prefs::setMirrorSelfPicture,
            onFit = { controller.setFit(it) },
            onExtraEcho = controller::setExtraEcho,
            onLessNoise = controller::setLessNoise,
            onGrid = { on -> controller.setGrid(on); if (on) { pinned = null; shareLeft = true } },
            onDismiss = { settings = false },
        )
    }
    menuFor?.let { id ->
        val person = state.people.firstOrNull { it.identity == id }
        val items = buildList {
            if (grid || featured != id) add(MenuItem("Show large") { pinned = id })
            if (person != null && !person.isLocal) add(MenuItem(if (person.mutedByMe) "Unmute for me" else "Mute for me") { controller.toggleMuteFor(person.identity) })
            if (person != null && person.isLocal && state.camOn && state.lenses.size > 1) state.lenses.forEach { l ->
                add(MenuItem(lensWord(l), checked = state.lens?.id == l.id) { controller.selectLens(l) })
            }
        }
        if (items.isEmpty()) SideEffect { menuFor = null } else HearthMenu(person?.name?.takeIf { !person.isLocal } ?: if (person != null) "You" else null, items) { menuFor = null }
    }
}

/** A shared screen, fitted whole with bars around it. */
@Composable
private fun ScreenVideo(controller: CallController, sharer: CallPerson) {
    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
        // The announced size is what was asked for; an upright phone's pictures have another shape.
        var ratio by remember(sharer.screen) { mutableStateOf(sharer.screenRatio) }
        val wide = maxWidth.value / maxHeight.value < ratio
        val shape = if (wide) Modifier.fillMaxWidth().aspectRatio(ratio) else Modifier.fillMaxHeight().aspectRatio(ratio)
        key(sharer.screen) { VideoView(controller.room, sharer.screen, shape, fill = false, onRatio = { if (it > 0f) ratio = it }) }
    }
}

/**
 * A person's camera picture, or their own picture when the camera is off. A picture whose shape does not match its tile is fitted whole
 * (bars around it) unless Fill was chosen; the shapes are told to the controller, which decides what the Fit/Fill button does.
 */
@Composable
private fun PersonVideo(controller: CallController, p: CallPerson, picture: Picture, big: Boolean, forceFit: Boolean = false) {
    val app = LocalContext.current.hearth
    val mirrorSelf by app.prefs.mirrorSelfPicture.collectAsState()
    var ratio by remember(p.identity) { mutableStateOf(controller.knownRatio(p.identity)) }
    val manualFit by controller.fitMode.collectAsState()
    val fit = forceFit || manualFit == true
    if (big) SideEffect { controller.shownFit.value = fit }
    else if (!p.isLocal && !forceFit) SideEffect { if (p.camOn && ratio > 0f) controller.tileFit[p.identity] = fit else controller.tileFit.remove(p.identity) }
    val track = p.camera
    if (p.camOn && track != null) {
        BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            val showFit = fit && ratio > 0f
            val shape = if (showFit) {
                if (maxWidth.value / maxHeight.value < ratio) Modifier.fillMaxWidth().aspectRatio(ratio) else Modifier.fillMaxHeight().aspectRatio(ratio)
            } else Modifier.fillMaxSize()
            // Not a new view for a new track: the last picture stays until the new one's first (a camera that is sent anew).
            key(p.identity, controller.room) {
                val tile = remember { Any() }
                VideoView(
                    controller.room, track, shape,
                    mirror = mirrorSelf && p.isLocal && controller.state.value.lens?.front == true, fill = !showFit,
                    onRatio = { ratio = it; controller.noteFrame(p.identity, it) },
                    onLines = if (p.isLocal) null else ({ controller.noteTile(tile, p.identity, it) }),
                )
            }
        }
    } else {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            FramedTile(if (big) 96.dp else 56.dp, online = false) { PictureFill(picture) }
        }
    }
}

/**
 * Who a small window shows in a group: whoever speaks, and they stay shown until somebody else speaks, but not changing more often than every
 * two seconds. With [needCamera] only people whose camera is on are candidates. (The same rule as call/CallScreen.kt's.)
 */
@Composable
private fun rememberFocus(others: List<CallPerson>, needCamera: Boolean): CallPerson? {
    fun eligible(p: CallPerson) = !needCamera || (p.camOn && p.camera != null)
    var focusId by remember { mutableStateOf<String?>(null) }
    var switchedAt by remember { mutableStateOf(0L) }
    val speakerId = others.firstOrNull { it.speaking && it.micOn && eligible(it) }?.identity
    LaunchedEffect(speakerId) {
        if (speakerId != null && speakerId != focusId) {
            val wait = switchedAt + 2000 - System.currentTimeMillis()
            if (wait > 0) delay(wait)
            focusId = speakerId
            switchedAt = System.currentTimeMillis()
        }
    }
    return others.firstOrNull { it.identity == focusId && eligible(it) } ?: others.firstOrNull { eligible(it) && it.camOn } ?: others.firstOrNull { eligible(it) }
}

// ----------------------------------------------------------------------------------------------- ringing

/** Someone is calling while the app is open: full screen over everything, Answer takes you straight into the call. */
@Composable
fun HearthIncomingCall(onAnswer: (String) -> Unit) {
    val app = LocalContext.current.hearth
    val ring by app.repo.ring.collectAsState()
    val users by app.repo.users.collectAsState()
    val calls by app.repo.calls.collectAsState()
    val call = ring ?: return
    LightBarIcons()
    // A call nobody picks up stops ringing by itself.
    LaunchedEffect(call.startedAt) {
        delay(45_000)
        if (app.repo.ring.value?.startedAt == call.startedAt) app.repo.dismissRing()
    }
    val meId = app.repo.me.value?.id ?: ""
    val server = app.store.server
    val room = app.repo.room(call.roomId)
    val others = calls[call.roomId]?.participants.orEmpty()
        .filter { it != call.fromUserId && it != meId }
        .mapNotNull { id -> users[id]?.let { u -> (u.displayName ?: "").ifBlank { u.username } } }
    IncomingCallView(
        IncomingCallState(
            title = room?.title(meId) ?: call.fromName,
            caller = call.fromName,
            others = others,
            picture = room?.let { pictureOf(it, meId, server) } ?: pictureOf(users[call.fromUserId], server, call.fromName),
        ),
        onDecline = {
            app.realtime.declineCall(call.roomId)
            app.repo.dismissRing()
            app.callNotifier.stop(call.roomId)
        },
        onAnswer = {
            app.repo.dismissRing()
            onAnswer(call.roomId)
        },
    )
}

/**
 * How many dark call screens are showing. MainActivity reads it when it sets the bar icons for the theme, so the status and navigation bar
 * icons stay light (white) over the dark call screens and go back to the theme's when the last one closes.
 */
object CallBars {
    var screens by mutableIntStateOf(0)
}

@Composable
private fun LightBarIcons() {
    DisposableEffect(Unit) {
        CallBars.screens++
        onDispose { CallBars.screens-- }
    }
}
