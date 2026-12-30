package org.hearth.messenger.ui.hearth.call

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.ui.text.style.TextAlign
import org.hearth.messenger.ui.hearth.hearthClick
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBackIos
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material.icons.filled.Videocam
import androidx.compose.material.icons.filled.VideocamOff
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.width
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.NoticeStrip
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.home.PictureFill

/* MobileC panel 4 (incoming call) and MobileB panels 7 and 8 (pre-call, in-call). Stateless. */

private val GreenAnswer = Color(0xFF2E9E4F)
private val NamePill = Color(0xCC0B1620)
private val MutedMic = Color(0xFFE8A0A0)
private val SpeakRing = Color(0xFF4CC04C)
private val MicGreen = Color(0xFF3FB53F)
private val PanelDark = Color(0xFF1A2736)
private val PanelEdge = Color(0xFF2A3A48)
private val TileDark = Color(0xFF243240)

/** The ringing screen. */
@Composable
fun IncomingCallView(state: IncomingCallState, onDecline: () -> Unit, onAnswer: () -> Unit, modifier: Modifier = Modifier) {
    BoxWithConstraints(modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF1F6F98), H.Dark)))) {
    // A phone on its side has little height: the picture and the gaps shrink so Answer and Decline stay on screen.
    val short = maxHeight < 480.dp
    Column(
        Modifier.fillMaxSize().statusBarsPadding().windowInsetsPadding(BottomBar).padding(sideInsets()),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(if (short) 16.dp else 120.dp))
        Text(state.kindLabel, style = H.body.copy(fontSize = 13.sp, color = Color.White.copy(alpha = 0.8f)))
        FramedTile(if (short) 90.dp else 130.dp, online = true) { PictureFill(state.picture) }
        Text(state.title, style = H.body.copy(fontSize = 24.sp, lineHeight = 32.sp, color = Color.White), modifier = Modifier.padding(top = if (short) 8.dp else 16.dp))
        val who = buildString {
            append(state.caller).append(" is calling")
            if (state.others.isNotEmpty()) append(" · ").append(state.others.joinToString(", ")).append(" in the call")
        }
        Text(who, style = H.body.copy(color = Color.White.copy(alpha = 0.85f)), modifier = Modifier.padding(top = 4.dp))
        Spacer(Modifier.weight(1f))
        Row(Modifier.padding(bottom = if (short) 20.dp else 90.dp), horizontalArrangement = Arrangement.spacedBy(70.dp)) {
            RoundCallButton("Decline", Icons.Filled.CallEnd, H.Leave, 70.dp, onDecline)
            RoundCallButton("Answer", Icons.Filled.Call, GreenAnswer, 70.dp, onAnswer)
        }
    }
    }
}

/** A round call button: Material icon with its word under it, inside the circle. */
@Composable
fun RoundCallButton(label: String, icon: ImageVector, fill: Color, size: androidx.compose.ui.unit.Dp, onClick: () -> Unit, modifier: Modifier = Modifier, ink: Color = H.DarkText) {
    Column(
        modifier.size(size).clip(CircleShape).background(fill).clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Icon(icon, null, tint = ink, modifier = Modifier.size(if (size >= 66.dp) 26.dp else 20.dp))
        Text(label, style = H.body.copy(fontSize = 11.sp, lineHeight = 14.sp, color = ink), maxLines = 1)
    }
}

/** Pre-call screen: camera preview, lens pills, microphone meter, audio output, then Join with camera off / Join call. One kind of call: a video call where anyone can keep the camera off. */
@Composable
fun PreCallView(
    state: PreCallState,
    onBack: () -> Unit,
    onLens: (String) -> Unit,
    onAudioOutput: () -> Unit,
    onJoinCameraOff: () -> Unit,
    onJoin: () -> Unit,
    modifier: Modifier = Modifier,
    preview: @Composable BoxScope.() -> Unit = {},
    /** Mute or unmute before joining; null hides the switch. */
    onMic: (() -> Unit)? = null,
    /** Camera on or off before joining; null hides the switch. */
    onCamera: (() -> Unit)? = null,
) {
    BoxWithConstraints(modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF27303F), H.Dark)))) {
        // A phone on its side: preview on the left, everything else on the right, so Join never falls off the screen.
        val side = maxWidth > maxHeight && maxHeight < 480.dp
        val previewHeight = (maxHeight - 300.dp).coerceIn(110.dp, 330.dp)
        val header: @Composable () -> Unit = {
            Row(Modifier.padding(16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(32.dp).clickable(onClick = onBack), contentAlignment = Alignment.Center) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBackIos, "Back", tint = H.DarkText, modifier = Modifier.size(12.dp))
                }
                Text(state.title, style = H.bold.copy(color = H.DarkText), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        val previewBox: @Composable (Modifier) -> Unit = { m ->
            Box(m.clip(RoundedCornerShape(20.dp)).background(PanelDark).border(2.dp, H.Accent, RoundedCornerShape(20.dp))) { preview() }
        }
        val lensRow: @Composable () -> Unit = {
            if (state.lenses.size > 1 && state.cameraOn) Row(
                Modifier.fillMaxWidth().padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                state.lenses.forEach { l -> PillButton(l.label, if (l.id == state.selectedLensId) ButtonKind.Primary else ButtonKind.Plain, onClick = { onLens(l.id) }) }
            } else Spacer(Modifier.height(12.dp))
        }
        val panel: @Composable () -> Unit = {
            Column(
                Modifier.padding(horizontal = 20.dp).fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(PanelDark)
                    .border(1.dp, PanelEdge, RoundedCornerShape(10.dp)).padding(horizontal = 13.dp, vertical = 11.dp),
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Row(Modifier.fillMaxWidth().then(if (onMic != null) Modifier.clickable(onClick = onMic) else Modifier), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Microphone", style = H.body.copy(color = H.DarkText))
                    Box(Modifier.weight(1f).height(8.dp).clip(RoundedCornerShape(4.dp)).background(PanelEdge)) {
                        Box(Modifier.fillMaxHeight().fillMaxWidth(if (state.micOn) state.micLevel.coerceIn(0f, 1f) else 0f).clip(RoundedCornerShape(4.dp)).background(MicGreen))
                    }
                    if (onMic != null) Text(if (state.micOn) "On" else "Muted", style = H.bold.copy(color = H.DarkText))
                }
                if (onCamera != null) Row(Modifier.fillMaxWidth().clickable(onClick = onCamera), verticalAlignment = Alignment.CenterVertically) {
                    Text("Camera", style = H.body.copy(color = H.DarkText))
                    Spacer(Modifier.weight(1f))
                    Text(if (state.cameraOn) "On" else "Off", style = H.bold.copy(color = H.DarkText))
                }
                Row(Modifier.fillMaxWidth().clickable(onClick = onAudioOutput), verticalAlignment = Alignment.CenterVertically) {
                    Text("Audio output", style = H.body.copy(color = H.DarkText))
                    Spacer(Modifier.weight(1f))
                    Text("${state.audioRoute} ▾", style = H.bold.copy(color = H.DarkText))
                }
            }
        }
        val buttons: @Composable () -> Unit = {
            if (state.error != null) Text(
                state.error, style = H.body.copy(color = Color(0xFFFF8A80)), textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
            )
            Row(Modifier.fillMaxWidth().padding(18.dp), horizontalArrangement = Arrangement.spacedBy(if (side) 12.dp else 22.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) {
                if (state.cameraAllowed && state.lenses.isNotEmpty()) PillButton("Join with camera off", ButtonKind.Plain, Modifier.height(44.dp), enabled = state.joinEnabled, onClick = onJoinCameraOff)
                PillButton(state.joinLabel, ButtonKind.Primary, Modifier.height(44.dp), enabled = state.joinEnabled, onClick = onJoin)
            }
        }
        if (side) Row(Modifier.fillMaxSize().statusBarsPadding().windowInsetsPadding(BottomBar).padding(sideInsets())) {
            Column(Modifier.weight(1f).fillMaxHeight()) {
                header()
                previewBox(Modifier.padding(start = 20.dp, end = 8.dp, bottom = 16.dp).fillMaxWidth().weight(1f))
            }
            Column(Modifier.width(380.dp).fillMaxHeight().verticalScroll(rememberScrollState()).padding(top = 16.dp)) {
                panel()
                lensRow()
                buttons()
            }
        } else Column(Modifier.fillMaxSize().statusBarsPadding().windowInsetsPadding(BottomBar).padding(sideInsets())) {
            header()
            previewBox(Modifier.padding(horizontal = 20.dp, vertical = 6.dp).fillMaxWidth().height(previewHeight))
            lensRow()
            panel()
            Spacer(Modifier.weight(1f))
            buttons()
        }
    }
}

/** The navigation bar when it runs along the bottom; at the sides it is already in [sideInsets], so it is not counted twice. */
private val BottomBar: androidx.compose.foundation.layout.WindowInsets
    @Composable get() = androidx.compose.foundation.layout.WindowInsets.navigationBars.only(androidx.compose.foundation.layout.WindowInsetsSides.Bottom)

/** Room at the sides for the camera cutout and side bars (a phone on its side), on both sides. */
@Composable
private fun sideInsets(): PaddingValues {
    val (start, end) = org.hearth.messenger.ui.hearth.sideEdges()
    return PaddingValues(start = start, end = end)
}

@Composable
private fun CallClock(state: InCallState) {
    val now = androidx.compose.runtime.produceState(System.currentTimeMillis(), state.startedAt) {
        if (state.startedAt > 0) while (true) { value = System.currentTimeMillis(); kotlinx.coroutines.delay(1000) }
    }.value
    val seconds = if (state.startedAt > 0) (now - state.startedAt) / 1000 else state.elapsedSeconds
    Text("${state.connected} connected · ${state.elapsedText(seconds)}", style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp, color = H.DarkText.copy(alpha = 0.8f)), maxLines = 1)
}

/** In-call screen: title with count and time, a dismissable notice, the tiles and the round buttons. The rest is behind Settings ([CallSettingsCard]). */
@Composable
fun InCallView(
    state: InCallState,
    onBack: () -> Unit,
    onDismissNotice: () -> Unit,
    /** Only asked for while sharing: starting is in the settings. */
    onStopSharing: () -> Unit,
    onMute: () -> Unit,
    onCamera: () -> Unit,
    onAudio: () -> Unit,
    onSettings: () -> Unit,
    onLeave: () -> Unit,
    modifier: Modifier = Modifier,
    /** Draws a participant's video over the tile; leave empty for the plain tile. */
    video: @Composable BoxScope.(CallParticipant) -> Unit = {},
    /** A tap on a tile (puts it on the big tile, or back). */
    onTileClick: ((CallParticipant) -> Unit)? = null,
    /** A long press on a tile (that person's own menu). */
    onTileLongClick: ((CallParticipant) -> Unit)? = null,
    /** Silences somebody on this phone only, or lets them be heard again: the button on their tile. */
    onMuteForMe: ((CallParticipant) -> Unit)? = null,
) {
    BoxWithConstraints(modifier.fillMaxSize().background(H.Dark)) {
        val short = maxHeight < 480.dp && maxWidth > maxHeight
        val tight = maxHeight < 330.dp
        val header: @Composable (Modifier) -> Unit = { m ->
            Row(m, horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(32.dp).clickable(onClick = onBack), contentAlignment = Alignment.Center) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBackIos, "Back", tint = H.DarkText, modifier = Modifier.size(12.dp))
                }
                Column(Modifier.weight(1f)) {
                    Text(state.title, style = H.bold.copy(color = H.DarkText), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    // The clock redraws these words each second, not the call with everyone's picture.
                    if (state.status == null) CallClock(state) else Text(state.status, style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp, color = H.DarkText.copy(alpha = 0.8f)), maxLines = 1)
                }
                if (state.securityTag != null) Text(
                    state.securityTag, style = H.body.copy(fontSize = 11.sp, lineHeight = 15.sp, color = H.DarkText),
                    modifier = Modifier.clip(RoundedCornerShape(9.dp)).background(PanelEdge).padding(horizontal = 8.dp, vertical = 2.dp),
                )
            }
        }
        val pills: @Composable () -> Unit = {
            if (state.sharingScreen) PillButton("Stop sharing", ButtonKind.Primary, onClick = onStopSharing)
        }
        val buttons: @Composable (androidx.compose.ui.unit.Dp) -> Unit = { size ->
            val off = Color(0xFFE8F1F7)
            if (state.micMuted) RoundCallButton("Unmute", Icons.Filled.MicOff, off, size, onMute, ink = H.Dark)
            else RoundCallButton("Mute", Icons.Filled.Mic, PanelEdge, size, onMute)
            if (state.cameraOn) RoundCallButton("Camera", Icons.Filled.Videocam, PanelEdge, size, onCamera)
            else RoundCallButton("Camera", Icons.Filled.VideocamOff, PanelEdge, size, onCamera)
            RoundCallButton("Audio", Icons.AutoMirrored.Filled.VolumeUp, PanelEdge, size, onAudio)
            RoundCallButton("Settings", Icons.Filled.Tune, PanelEdge, size, onSettings)
            RoundCallButton("Leave", Icons.Filled.CallEnd, H.Leave, size, onLeave)
        }
        if (!short) Column(Modifier.fillMaxSize().statusBarsPadding().windowInsetsPadding(BottomBar).padding(sideInsets())) {
            header(Modifier.padding(horizontal = 12.dp, vertical = 10.dp))
            if (state.notice != null) NoticeStrip(state.notice, onClose = onDismissNotice)
            Tiles(state.participants, state.featuredId, state.grid, video, onTileClick, onTileLongClick, onMuteForMe, false, Modifier.weight(1f).padding(horizontal = 12.dp, vertical = 10.dp))
            if (state.sharingScreen) Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 10.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) { pills() }
            Row(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 14.dp, bottom = 26.dp), horizontalArrangement = Arrangement.SpaceAround) { buttons(56.dp) }
        } else Row(Modifier.fillMaxSize().padding(org.hearth.messenger.ui.hearth.safeEdges()).windowInsetsPadding(BottomBar)) {
            // A phone on its side: one row across the top, the tiles under it, the round buttons standing at the right edge.
            Column(Modifier.weight(1f).fillMaxHeight()) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    header(Modifier.weight(1f))
                    pills()
                }
                if (state.notice != null) NoticeStrip(state.notice, onClose = onDismissNotice)
                Tiles(state.participants, state.featuredId, state.grid, video, onTileClick, onTileLongClick, onMuteForMe, true, Modifier.weight(1f).padding(start = 8.dp, end = 4.dp, bottom = 8.dp))
            }
            Column(Modifier.fillMaxHeight().padding(horizontal = 10.dp, vertical = 4.dp), verticalArrangement = Arrangement.SpaceEvenly, horizontalAlignment = Alignment.CenterHorizontally) { buttons(if (tight) 48.dp else 52.dp) }
        }
    }
}

/** The featured tile ([featuredId], else whoever speaks, else the first remote person) large, the rest two to a row below (or in a column beside it, [side]). */
@Composable
private fun Tiles(
    people: List<CallParticipant>,
    featuredId: String?,
    grid: Boolean,
    video: @Composable BoxScope.(CallParticipant) -> Unit,
    onClick: ((CallParticipant) -> Unit)?,
    onLongClick: ((CallParticipant) -> Unit)?,
    onMuteForMe: ((CallParticipant) -> Unit)?,
    side: Boolean,
    modifier: Modifier,
) {
    if (people.isEmpty()) { Box(modifier); return }
    if (grid) { TileGrid(people, video, onClick, onLongClick, onMuteForMe, modifier); return }
    val featured = people.firstOrNull { it.id == featuredId } ?: people.firstOrNull { it.speaking && !it.isLocal } ?: people.firstOrNull { !it.isLocal } ?: people.first()
    val rest = people.filter { it !== featured }
    if (side) {
        Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Tile(featured, video, onClick, onLongClick, onMuteForMe, Modifier.weight(if (rest.isEmpty()) 1f else 2.2f).fillMaxHeight(), featuredTile = true)
            if (rest.isNotEmpty()) Column(Modifier.weight(1f).fillMaxHeight().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                rest.forEach { Tile(it, video, onClick, onLongClick, onMuteForMe, Modifier.fillMaxWidth().height(if (rest.size <= 2) 130.dp else 96.dp)) }
            }
        }
        return
    }
    val many = rest.size > 4
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Tile(featured, video, onClick, onLongClick, onMuteForMe, (if (rest.isEmpty()) Modifier.weight(1f) else if (many) Modifier.height(260.dp) else Modifier.weight(1.4f)).fillMaxWidth(), featuredTile = true)
        if (rest.isNotEmpty()) {
            val grid = Modifier.then(if (many) Modifier.height(150.dp * ((rest.size + 1) / 2)) else Modifier.weight(1f))
            Column(
                (if (many) Modifier.weight(1f).verticalScroll(rememberScrollState()) else grid),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                rest.chunked(2).forEach { pair ->
                    Row(if (many) Modifier.height(150.dp) else Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        pair.forEach { Tile(it, video, onClick, onLongClick, onMuteForMe, Modifier.weight(1f).fillMaxHeight()) }
                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

/** Everyone the same size, a last row that isn't full in the middle. A big call scrolls instead of shrinking the pictures to nothing. */
@Composable
private fun TileGrid(
    people: List<CallParticipant>,
    video: @Composable BoxScope.(CallParticipant) -> Unit,
    onClick: ((CallParticipant) -> Unit)?,
    onLongClick: ((CallParticipant) -> Unit)?,
    onMuteForMe: ((CallParticipant) -> Unit)?,
    modifier: Modifier,
) = BoxWithConstraints(modifier) {
    val gap = 8.dp
    val columns = gridColumns(people.size, maxWidth.value, maxHeight.value, gap.value)
    val rows = (people.size + columns - 1) / columns
    val width = (maxWidth - gap * (columns - 1)) / columns
    val height = ((maxHeight - gap * (rows - 1)) / rows).coerceAtLeast(96.dp)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(gap)) {
        people.chunked(columns).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(gap, Alignment.CenterHorizontally)) {
                row.forEach { p -> androidx.compose.runtime.key(p.id) { Tile(p, video, onClick, onLongClick, onMuteForMe, Modifier.width(width).height(height)) } }
            }
        }
    }
}

@Composable
private fun Tile(
    p: CallParticipant,
    video: @Composable BoxScope.(CallParticipant) -> Unit,
    onClick: ((CallParticipant) -> Unit)?,
    onLongClick: ((CallParticipant) -> Unit)?,
    onMuteForMe: ((CallParticipant) -> Unit)?,
    modifier: Modifier,
    featuredTile: Boolean = false,
) {
    val shape = RoundedCornerShape(16.dp)
    val fill = if (featuredTile) Brush.linearGradient(listOf(Color(0xFF3B4A63), Color(0xFF27303F))) else Brush.linearGradient(listOf(TileDark, TileDark))
    val touch = if (onClick == null && onLongClick == null) Modifier
    else Modifier.hearthClick(onClick = { onClick?.invoke(p) }, onLongClick = onLongClick?.let { { it(p) } })
    Box(modifier.clip(shape).background(fill).then(touch).then(if (p.speaking) Modifier.border(BorderStroke(3.dp, SpeakRing), shape) else Modifier)) {
        video(p)
        // The name, with a crossed microphone when they can't be heard, as on the desktop app and the web: the green frame says who speaks and the
        // picture tile says that the camera is off. A screen reader still gets it in words.
        val spoken = buildList {
            add(p.name)
            if (p.speaking) add("speaking")
            if (p.muted) add("muted")
            if (p.mutedForMe) add("muted for you")
            if (p.cameraOff) add("camera off")
        }.joinToString(", ")
        Row(
            Modifier.align(Alignment.BottomStart).padding(8.dp).clip(RoundedCornerShape(13.dp)).background(NamePill).padding(horizontal = 10.dp, vertical = 3.dp)
                .clearAndSetSemantics { contentDescription = spoken },
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            if (p.muted || p.mutedForMe) Icon(Icons.Filled.MicOff, null, tint = MutedMic, modifier = Modifier.size(14.dp))
            Text(p.name, style = H.body.copy(fontSize = 13.sp, color = H.DarkText), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        // The circle is 32 dp, what answers a touch is 48.
        if (p.canMuteForMe && onMuteForMe != null) Box(
            Modifier.align(Alignment.TopEnd).size(48.dp).clip(CircleShape).clickable { onMuteForMe(p) }, contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.size(32.dp).clip(CircleShape).background(if (p.mutedForMe) Color(0xFFE8F1F7) else Color.Black.copy(alpha = 0.45f)), contentAlignment = Alignment.Center) {
                Icon(
                    if (p.mutedForMe) Icons.AutoMirrored.Filled.VolumeOff else Icons.AutoMirrored.Filled.VolumeUp,
                    if (p.mutedForMe) "Unmute ${p.name} for me" else "Mute ${p.name} for me",
                    tint = if (p.mutedForMe) H.Dark else Color.White, modifier = Modifier.size(18.dp),
                )
            }
        }
    }
}
