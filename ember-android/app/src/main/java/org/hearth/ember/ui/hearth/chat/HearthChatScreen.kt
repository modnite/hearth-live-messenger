package org.hearth.ember.ui.hearth.chat

import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.togetherWith
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.AnimatedContent
import org.hearth.ember.ui.back
import org.hearth.ember.ui.hearth.sky
import org.hearth.ember.ui.hearth.drawerBed
import org.hearth.ember.ui.hearth.hearthClick
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import org.hearth.ember.ui.hearth.rememberSheetDrag
import org.hearth.ember.ui.hearth.sheetOffset
import org.hearth.ember.ui.hearth.sheetHandle
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import androidx.navigation.NavHostController
import coil.compose.AsyncImage
import coil.request.ImageRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.ember.data.Attachment
import org.hearth.ember.data.MediaKind
import org.hearth.ember.data.Message
import org.hearth.ember.data.NudgeNote
import org.hearth.ember.data.Quality
import org.hearth.ember.data.Room
import org.hearth.ember.data.User
import org.hearth.ember.data.mentionsMe
import org.hearth.ember.data.reachesMe
import org.hearth.ember.ember
import org.hearth.ember.notify.SoundPlayer
import org.hearth.ember.ui.ProgressRelay
import org.hearth.ember.ui.chat.EncryptedImage
import org.hearth.ember.ui.chat.MediaViewer
import org.hearth.ember.ui.chat.shared
import org.hearth.ember.ui.chat.MediaPicker
import org.hearth.ember.ui.chat.Mentions
import org.hearth.ember.ui.chat.SpellChecker
import org.hearth.ember.ui.chat.SpellError
import org.hearth.ember.ui.chat.VideoThumbs
import org.hearth.ember.ui.chat.VoiceBubble
import org.hearth.ember.ui.chat.VoiceRecorder
import org.hearth.ember.ui.chat.Wallpapers
import org.hearth.ember.ui.chat.drawSpellErrors
import org.hearth.ember.ui.chat.fetchForSending
import org.hearth.ember.ui.chat.openFile
import org.hearth.ember.ui.chat.paintWallpaper
import org.hearth.ember.ui.clockTime
import org.hearth.ember.ui.dayLabel
import org.hearth.ember.ui.fileSize
import org.hearth.ember.ui.hearth.ButtonKind
import org.hearth.ember.ui.hearth.Fit
import org.hearth.ember.ui.hearth.H
import org.hearth.ember.ui.hearth.HearthCard
import org.hearth.ember.ui.hearth.HearthDialog
import org.hearth.ember.ui.hearth.HearthField
import org.hearth.ember.ui.hearth.HearthMenu
import org.hearth.ember.ui.hearth.MenuItem
import org.hearth.ember.ui.hearth.NoticeStrip
import org.hearth.ember.ui.hearth.PillButton
import org.hearth.ember.ui.hearth.ShortChatHeader
import org.hearth.ember.ui.hearth.ShortComposer
import org.hearth.ember.ui.hearth.fitFor
import org.hearth.ember.ui.hearth.pictureOf
import org.hearth.ember.ui.hearth.sideEdges
import org.hearth.ember.ui.hearth.statusWord
import org.hearth.ember.ui.sameDay
import java.io.File

/*
 * The Hearth chat: everything the old ChatScreen did (follow-the-bottom list, older history, read marking, typing, sounds, nudges,
 * read-aloud, reply, edit, delete, react, pin, forward, copy, message info, uploads with HD or standard, every kind of attachment,
 * voice notes, camera, stickers, GIFs, emoji, @mentions, spell check, encrypted chats, the call bar and one Call), drawn with the
 * Hearth views only.
 */

private val UrlPattern = Regex("""https?://[^\s<>"']+[^\s<>"'.,;:!?)]""")
private val MediaWidth = 220.dp

@Composable
fun HearthChatScreen(nav: NavHostController, roomId: String, embedded: Boolean = false, onDetails: (() -> Unit)? = null) {
    val context = LocalContext.current
    val app = context.ember
    val scope = rememberCoroutineScope()
    val server = app.store.server
    val rooms by app.repo.rooms.collectAsState()
    val room = rooms.firstOrNull { it.id == roomId }
    val me by app.repo.me.collectAsState()
    val messages by app.repo.messagesFlow(roomId).collectAsState()
    val typing by app.repo.typing.collectAsState()
    val calls by app.repo.calls.collectAsState()
    val users by app.repo.users.collectAsState()
    val enterSends by app.prefs.enterSends.collectAsState()
    val e2eeStatus by app.e2ee.status.collectAsState()
    val revision by app.e2ee.revision.collectAsState()
    val nudgeInBar by app.prefs.nudgeButton.collectAsState()
    val quick by app.prefs.quickReactions.collectAsState()
    val readAloud by app.prefs.readAloud.collectAsState()
    val hdByDefault by app.prefs.sendHd.collectAsState()
    val meId = me?.id ?: ""
    val listState = rememberLazyListState()

    // Small sounds in the open chat: something from someone else arriving (not the history filling in), and someone starting to type.
    var heardUpTo by remember(roomId) { mutableStateOf<String?>(null) }
    LaunchedEffect(roomId, messages.lastOrNull()?.id) {
        val last = messages.lastOrNull()
        val opening = heardUpTo == null
        heardUpTo = last?.id ?: ""
        if (!opening && last != null && last.userId != (app.repo.me.value?.id ?: "") && System.currentTimeMillis() - last.createdAt < 15_000) {
            val roomNow = app.repo.rooms.value.firstOrNull { it.id == roomId }
            val named = mentionsMe(last.body, app.repo.me.value)
            if (roomNow == null || roomNow.reachesMe(named)) app.sounds.play(SoundPlayer.Kind.In)
        }
    }
    val typers = typing[roomId].orEmpty().filter { it != meId }
    val someoneTyping = typers.isNotEmpty()
    LaunchedEffect(roomId, someoneTyping) { if (someoneTyping) app.sounds.play(SoundPlayer.Kind.Typing) }

    var draft by remember(roomId) { mutableStateOf("") }
    var replyTo by remember(roomId) { mutableStateOf<Message?>(null) }
    var editing by remember(roomId) { mutableStateOf<Message?>(null) }
    var picked by remember(roomId) { mutableStateOf(listOf<String>()) }
    var confirmDelete by remember { mutableStateOf<List<Message>?>(null) }
    var forwardingAll by remember { mutableStateOf<List<Message>?>(null) }
    var viewer by remember { mutableStateOf<org.hearth.ember.data.RoomMediaItem?>(null) }
    var stickerFor by remember { mutableStateOf<Attachment?>(null) }
    var infoFor by remember { mutableStateOf<Message?>(null) }
    var reactFor by remember { mutableStateOf<Message?>(null) }
    var panel by remember { mutableStateOf(false) }
    var panelTab by remember { mutableStateOf(0) }
    var attachOpen by remember { mutableStateOf(false) }
    val drawerKind = if (attachOpen) 2 else if (panel) 1 else 0
    val drawerOpen = drawerKind != 0
    val dim by androidx.compose.animation.core.animateFloatAsState(if (drawerOpen) 1f else 0f, tween(220), label = "dim")
    var attachHd by remember(hdByDefault) { mutableStateOf(hdByDefault) }
    var attachCaption by remember(roomId) { mutableStateOf("") }
    var moreMenu by remember { mutableStateOf(false) }
    var pinsOpen by remember(roomId) { mutableStateOf(false) }
    var searching by remember { mutableStateOf(false) }
    var searchQuery by remember { mutableStateOf("") }
    var highlight by remember { mutableStateOf<String?>(null) }
    var sending by remember { mutableStateOf(false) }
    var notice by remember { mutableStateOf<String?>(null) }
    val keyboard = LocalSoftwareKeyboardController.current
    val focusManager = LocalFocusManager.current
    val fieldFocus = remember { FocusRequester() }
    // The drawer is as tall as the keyboard was, so switching between them does not move the message box.
    val density = LocalDensity.current
    val imeBottom = WindowInsets.ime.getBottom(density)
    var keyboardDp by rememberSaveable { mutableStateOf(300f) }
    // Only the settled height counts: while the keyboard slides in, the in-between heights would make the drawer
    // briefly short enough for its sideways layout, which drops the search box that was just tapped.
    LaunchedEffect(imeBottom) { kotlinx.coroutines.delay(150); val dp = with(density) { imeBottom.toDp().value }; if (dp > 150f) keyboardDp = dp }

    BackHandler(enabled = picked.isNotEmpty()) { picked = emptyList() }
    BackHandler(enabled = panel || reactFor != null) { panel = false; reactFor = null }
    BackHandler(enabled = attachOpen) { attachOpen = false }
    BackHandler(enabled = searching) { searching = false; searchQuery = "" }

    // Upload progress, counted from bytes handed to the socket and only ever moved forwards.
    var uploading by remember { mutableStateOf(false) }
    var uploadDone by remember { mutableStateOf(0L) }
    var uploadTotal by remember { mutableStateOf(0L) }
    val uploadRelay = remember {
        ProgressRelay { done, total ->
            uploadDone = maxOf(uploadDone, done)
            if (total > 0L) uploadTotal = total
        }
    }
    fun beginUpload() { uploadDone = 0L; uploadTotal = 0L; uploading = true }
    fun endUpload() { uploadRelay.close(); uploading = false; uploadDone = 0L; uploadTotal = 0L }
    val onUpload: (Long, Long) -> Unit = { done, total -> uploadRelay.report(done, total) }

    // Nudges: the whole chat shakes and the phone buzzes.
    val shake = remember { Animatable(0f) }
    LaunchedEffect(roomId) {
        app.repo.nudges.collect { (r, _) ->
            if (r != roomId) return@collect
            buzz(context)
            app.sounds.nudge()
            for (step in listOf(14f, -14f, 11f, -11f, 7f, -7f, 3f, 0f)) shake.animateTo(step, tween(55))
        }
    }
    val sendNudge: () -> Unit = {
        app.realtime.nudge(roomId)
        app.repo.noteNudge(roomId, app.repo.me.value?.id ?: "")
        buzz(context)
        app.sounds.nudge()
        scope.launch { for (step in listOf(10f, -10f, 6f, -6f, 0f)) shake.animateTo(step, tween(50)) }
    }

    // Read incoming messages aloud, in order.
    val reader = remember { org.hearth.ember.ui.Reader(context) }
    DisposableEffect(Unit) { onDispose { reader.close() } }
    val spokenTo = remember(roomId) { arrayOfNulls<String>(1) }
    LaunchedEffect(messages, readAloud, roomId) {
        if (!readAloud) { reader.hush(); spokenTo[0] = null; return@LaunchedEffect }
        val current = room
        if (current == null || messages.isEmpty()) return@LaunchedEffect
        val newest = messages.last().id
        val mark = spokenTo[0]
        if (mark == null) { spokenTo[0] = newest; return@LaunchedEffect }
        val at = messages.indexOfFirst { it.id == mark }
        val fresh = if (at < 0) emptyList() else messages.subList(at + 1, messages.size)
        spokenTo[0] = newest
        for (m in fresh) {
            if (m.userId == meId || m.deletedAt != null || m.body.isBlank()) continue
            val plain = if (current.encrypted) app.repo.textOf(current.id, m.body) else m.body
            if (plain.isNullOrBlank()) continue
            val who = current.members.firstOrNull { it.id == m.userId }?.displayName ?: m.user?.displayName ?: "Someone"
            reader.say("$who says: $plain")
        }
    }
    val reactWith: suspend (Message, String) -> Unit = { m, e -> app.prefs.useEmoji(e); app.repo.react(m, e) }

    DisposableEffect(roomId) {
        app.repo.enterRoom(roomId)
        app.notifier.cancelRoom(roomId)
        onDispose { app.repo.leaveRoomView(roomId) }
    }

    // Tell the others while typing, and stop a few seconds after the last key.
    LaunchedEffect(draft) {
        if (draft.isNotEmpty()) {
            app.repo.typing(roomId, true)
            delay(3000)
            app.repo.typing(roomId, false)
        }
    }

    // The transcript, oldest first: messages, nudge lines among them by time, and a note where the day changes.
    val nudgeNotes by app.repo.nudgeNotes.collectAsState()
    val roomNotes = nudgeNotes[roomId].orEmpty()
    val byId = remember(messages) { messages.associateBy { it.id } }
    val pinnedIds = room?.pinned.orEmpty().map { it.id }.toSet()
    val lines: List<Line> = remember(messages, roomNotes, room, meId, picked, highlight, revision, users) {
        val r = room ?: return@remember emptyList()
        val notes = roomNotes.sortedBy { it.at }
        val out = ArrayList<Line>(messages.size + notes.size + 8)
        var n = 0
        var prev: Message? = null
        for (m in messages) {
            while (n < notes.size && notes[n].at < m.createdAt) { out.add(Line.System("n-" + notes[n].id, notes[n].text)); n++ }
            if (prev == null || !sameDay(prev.createdAt, m.createdAt)) out.add(Line.Note("d-" + m.id, dayLabel(m.createdAt)))
            val first = prev == null || prev.userId != m.userId || !sameDay(prev.createdAt, m.createdAt) || m.createdAt - prev.createdAt > 3 * 60_000
            out.add(lineOf(app, m, r, meId, first, m.id in picked || m.id == highlight, m.id in pinnedIds, users))
            prev = m
        }
        while (n < notes.size) { out.add(Line.System("n-" + notes[n].id, notes[n].text)); n++ }
        out
    }

    // Follow the newest message only while the reader is at the bottom; scrolling up pauses it, coming back resumes it.
    // The transcript list is drawn newest first from the bottom (Transcript uses reverseLayout, as the old ChatScreen did): item 0 is the newest
    // line, so the bottom stays anchored when the keyboard opens, the screen turns, or the chat comes back from its details.
    var following by remember(roomId) { mutableStateOf(true) }
    val atBottom by remember { derivedStateOf { listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset == 0 } }
    LaunchedEffect(listState.isScrollInProgress) { if (!listState.isScrollInProgress) following = atBottom }
    val newestKey = lines.lastOrNull()?.key
    LaunchedEffect(newestKey, uploading, following) {
        if (following && !listState.isScrollInProgress && lines.isNotEmpty()) listState.scrollToItem(0)
    }
    LaunchedEffect(listState, lines.size) {
        snapshotFlow { listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0 }.collect { oldestShown ->
            if (messages.isNotEmpty() && oldestShown >= lines.size - 5) app.repo.loadOlder(roomId)
        }
    }
    val currentLines by rememberUpdatedState(lines)
    // Scroll to a message and light it up: a pinned one, a quoted original, a search hit. One that is further back than what is loaded
    // is fetched first, page by page (che, Dec 20: Show on a pinned message did nothing when it was older than the loaded history).
    fun jumpTo(id: String) {
        scope.launch {
            fun index() = currentLines.indexOfFirst { it is Line.Msg && it.key == id }
            var pages = 0
            while (index() < 0 && pages < 60) {
                if (messages.none { it.id == id } && !app.repo.loadOlder(roomId)) break
                pages++
                // let the transcript take in what arrived
                var waited = 0
                while (index() < 0 && waited < 20) { delay(25); waited++ }
            }
            val target = index()
            if (target < 0) return@launch
            following = false
            listState.animateScrollToItem(currentLines.lastIndex - target)
            highlight = id; delay(1200); highlight = null
        }
    }

    // "Show in chat" in the shared media browser comes back here with the message to go to.
    val asked by org.hearth.ember.ui.chat.ShowInChat.asked.collectAsState()
    LaunchedEffect(asked, lines.isEmpty()) {
        val ask = asked
        if (ask != null && ask.roomId == roomId && lines.isNotEmpty()) {
            org.hearth.ember.ui.chat.ShowInChat.asked.value = null
            jumpTo(ask.messageId)
        }
    }

    // Pictures, videos and files wait for a look before they go: from the gallery, the camera or the file picker.
    var outgoing by remember(roomId) { mutableStateOf<List<Uri>?>(null) }
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { uris -> if (uris.isNotEmpty()) outgoing = uris }
    val pickFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> if (uris.isNotEmpty()) outgoing = uris }
    var captureTarget by remember { mutableStateOf<Uri?>(null) }
    var wantVideo by remember { mutableStateOf(false) }
    val takePhoto = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { ok -> val t = captureTarget; if (ok && t != null) outgoing = listOf(t) }
    val takeVideo = rememberLauncherForActivityResult(ActivityResultContracts.CaptureVideo()) { ok -> val t = captureTarget; if (ok && t != null) outgoing = listOf(t) }
    fun launchCapture(video: Boolean) {
        val dir = File(context.cacheDir, "shared").also { it.mkdirs() }
        val file = File(dir, "capture-" + System.currentTimeMillis() + if (video) ".mp4" else ".jpg")
        val uri = FileProvider.getUriForFile(context, context.packageName + ".files", file)
        captureTarget = uri
        if (video) takeVideo.launch(uri) else takePhoto.launch(uri)
    }
    val cameraPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) launchCapture(wantVideo) else notice = "Allow the camera to take photos and videos."
    }
    fun capture(video: Boolean) {
        wantVideo = video
        if (androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.CAMERA) == android.content.pm.PackageManager.PERMISSION_GRANTED) launchCapture(video)
        else cameraPermission.launch(android.Manifest.permission.CAMERA)
    }
    fun sendWith(block: suspend () -> Unit) {
        panel = false
        scope.launch {
            sending = true
            beginUpload()
            runCatching { block() }.onSuccess { app.sounds.play(SoundPlayer.Kind.Out) }.onFailure { notice = it.message }
            endUpload()
            sending = false
        }
    }
    fun sendFavourite(file: File, mime: String) = sendWith { app.repo.sendBytes(roomId, file.readBytes(), file.name, mime, onProgress = onUpload) }
    fun sendServerSticker(sticker: org.hearth.ember.data.Sticker) = sendWith { app.serverStickers.send(roomId, sticker) }
    fun sendReady(bytes: ByteArray, name: String, mime: String) = sendWith { app.repo.sendBytes(roomId, bytes, name, mime, onProgress = onUpload) }
    fun sendOnline(item: org.hearth.ember.data.OnlineItem, kind: MediaKind) = sendWith {
        val (bytes, name, mime) = app.online.fetchForSending(item, kind)
        app.repo.sendBytes(roomId, bytes, name, mime, onProgress = onUpload)
    }

    // Voice notes: Mic starts, Send or Discard ends.
    val recorder = remember { VoiceRecorder(context) }
    var recording by remember { mutableStateOf(false) }
    fun startRecording() { if (recorder.start()) recording = true else notice = "The microphone could not start." }
    val micPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) startRecording() else notice = "Allow the microphone to record voice messages."
    }
    DisposableEffect(Unit) { onDispose { if (recording) recorder.cancel() } }
    fun record() {
        if (androidx.core.content.ContextCompat.checkSelfPermission(context, android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED) startRecording()
        else micPermission.launch(android.Manifest.permission.RECORD_AUDIO)
    }
    fun sendRecording() {
        val file = recorder.finish()
        recording = false
        if (file == null) return
        scope.launch {
            sending = true
            beginUpload()
            runCatching { app.repo.sendBytes(roomId, file.readBytes(), "voice-" + System.currentTimeMillis() + ".aac", "audio/aac", onProgress = onUpload) }
                .onSuccess { app.sounds.play(SoundPlayer.Kind.Out) }.onFailure { notice = it.message }
            endUpload()
            file.delete()
            sending = false
        }
    }

    fun send() {
        val text = draft.trim()
        if (text.isEmpty() || sending) return
        val edit = editing
        val reply = replyTo
        draft = ""; editing = null; replyTo = null
        scope.launch {
            sending = true
            runCatching { if (edit != null) app.repo.edit(edit, text) else app.repo.send(roomId, text, reply?.id) }
                .onSuccess { if (edit == null) app.sounds.play(SoundPlayer.Kind.Out) }
                .onFailure { notice = it.message; draft = text }
            sending = false
        }
    }
    fun copy(list: List<Message>) {
        val text = list.mapNotNull { m -> app.repo.textOf(roomId, m.body)?.takeIf { it.isNotBlank() } }.joinToString("\n")
        (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText("messages", text))
    }
    fun toggleEmoji() {
        if (panel) { panel = false; fieldFocus.requestFocus(); keyboard?.show() }
        else { attachOpen = false; focusManager.clearFocus(); keyboard?.hide(); reactFor = null; panelTab = 0; panel = true }
    }
    fun openPanelOn(tab: Int) { attachOpen = false; focusManager.clearFocus(); keyboard?.hide(); reactFor = null; panelTab = tab; panel = true }

    val pickedMessages = remember(messages, picked) { picked.mapNotNull { byId[it] } }

    // Calls are a server feature: /api/server/info lists it under features (the sign-in screen reads the same list). Hide Call only when the
    // server says calls are off; a server that cannot be reached, or does not list it, keeps Call as before.
    val callsOff by produceState(CallsFeature.offFor(server), server) {
        value = runCatching { app.api.serverInfo() }.getOrNull()?.let { CallsFeature.remember(server, it.features["calls"] == false) } ?: CallsFeature.offFor(server)
    }

    // The header's facts.
    val other = room?.other(meId)?.let { users[it.id] ?: it }
    val head = if (room == null) null else ChatHead(
        title = room.title(meId),
        statusWord = if (room.isDm && other != null) (if (other.status in listOf("online", "busy", "away")) statusWord(other.status) else "Offline") else null,
        online = if (room.isDm) other?.isOnline == true else room.members.any { it.id != meId && (users[it.id] ?: it).isOnline },
        picture = pictureOf(room.copy(members = room.members.map { users[it.id] ?: it }), meId, server),
        encrypted = room.encrypted,
        line = if (room.isDm) other?.statusMessage?.ifBlank { null } else "${room.members.size} members",
        canCall = !callsOff, showNudge = false,
    )
    val typingLine = when {
        typers.isEmpty() -> null
        room?.isDm == true -> (other?.displayName?.ifBlank { null } ?: "Someone") + " is typing…"
        else -> app.repo.userName(typers.first()) + " is typing…"
    }
    // A call in this chat, unless this phone is already in it.
    val callState = app.callController?.state?.collectAsState()?.value
    val inCallHere = callState?.let { it.roomId == roomId && (it.phase == org.hearth.ember.call.Phase.Connected || it.phase == org.hearth.ember.call.Phase.Connecting) } == true
    fun call() = nav.navigate("call/$roomId")

    val wallChoice by app.prefs.wallpaper.collectAsState()
    val wallDim by app.prefs.wallpaperDim.collectAsState()
    val wallVersion by app.prefs.wallpaperVersion.collectAsState()
    val wallPhoto = remember(wallChoice, wallVersion) {
        if (wallChoice == Wallpapers.PHOTO) android.graphics.BitmapFactory.decodeFile(Wallpapers.photoFile(context).path)?.asImageBitmap() else null
    }
    val wallDoodles by app.prefs.doodles.collectAsState()
    val accentArgb by app.prefs.accent.collectAsState()
    val wallInk = accentArgb?.let { Color(it) } ?: H.Accent
    val wallModifier = Modifier.drawBehind { hearthWallpaper(wallChoice, wallDoodles, wallPhoto, wallDim, wallInk) }

    // Keyboard (DeX, desktop windows): Ctrl+F searches this chat, Esc leaves the search.
    BoxWithConstraints(Modifier.fillMaxSize().background(H.Wall).onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown) false
        else if (e.isCtrlPressed && e.key == Key.F) { searching = true; true }
        else if (e.key == Key.Escape && searching) { searching = false; searchQuery = ""; true }
        else false
    }) {
        val fit = fitFor(maxWidth, maxHeight)
        val short = fit == Fit.PhoneLandscape
        val viewportHeight = maxHeight

        @Composable
        fun TranscriptArea(modifier: Modifier) {
            Box(modifier.fillMaxWidth()) {
                if (room == null) Box(Modifier.fillMaxSize().then(wallModifier))
                else Transcript(
                    lines = lines, typing = typingLine, state = listState, wall = wallModifier, busyWall = wallChoice == Wallpapers.PHOTO || wallDim > 0,
                    modifier = Modifier.pointerInput(picked.isNotEmpty()) { if (picked.isNotEmpty()) detectTapGestures(onTap = { picked = emptyList() }) },
                    onTap = { l -> picked = if (l.key in picked) picked - l.key else picked + l.key },
                    onHold = { l -> if (l.key !in picked) picked = picked + l.key },
                    onChip = { l, c -> byId[l.key]?.let { m -> scope.launch { runCatching { reactWith(m, c.emoji) } } } },
                    attachmentFor = { l ->
                        val m = byId[l.key]
                        if (m == null || m.deletedAt != null || (m.attachments.isEmpty() && linkOf(app, m, room) == null)) null
                        else ({
                            Attachments(
                                m, room, l.mine,
                                onImage = { viewer = m.shared(it) }, onVideo = { viewer = m.shared(it) }, onSticker = { stickerFor = it },
                                // A long press on a picture, sticker or file opens the message menu, as it does on the bubble around it.
                                onHold = { if (l.key !in picked) picked = picked + l.key },
                                onFile = { a -> if (org.hearth.ember.ui.chat.kindOf(app, a).document) viewer = m.shared(a) else scope.launch { openFile(context, a, roomId) { notice = it } } },
                            )
                        })
                    },
                )
                if (uploading) UploadStrip(uploadDone, uploadTotal, Modifier.align(Alignment.TopCenter))
                if (!atBottom && lines.isNotEmpty()) Box(
                    Modifier.align(Alignment.BottomEnd).padding(end = 14.dp + sideEdges().second, bottom = 12.dp).size(38.dp).clip(CircleShape)
                        .background(H.Surface).border(1.dp, H.InLine, CircleShape)
                        .clickable { following = true; scope.launch { listState.animateScrollToItem(0) } },
                    contentAlignment = Alignment.Center,
                ) { Text("↓", style = H.bold.copy(color = H.Section, fontSize = 18.sp)) }
            }
        }

        if (searching) {
            val q = searchQuery.trim()
            val hits = remember(q, messages, revision) {
                if (q.isEmpty()) emptyList() else messages.asReversed().mapNotNull { m ->
                    if (m.deletedAt != null) return@mapNotNull null
                    val text = app.repo.textOf(roomId, m.body) ?: return@mapNotNull null
                    if (!text.contains(q, ignoreCase = true)) null
                    else MessageHit(m.id, if (m.userId == meId) "You" else m.user?.displayName ?: app.repo.userName(m.userId), text.replace('\n', ' '), dayLabel(m.createdAt))
                }.take(100)
            }
            SearchResultsView(
                searchQuery, { searchQuery = it }, emptyList(), hits,
                onBack = { searching = false; searchQuery = "" }, onChat = {},
                onMessage = { h -> searching = false; searchQuery = ""; jumpTo(h.id) },
                modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            )
            return@BoxWithConstraints
        }

        Column(Modifier.fillMaxSize().offset(x = shake.value.dp).imePadding()) {
            if (pickedMessages.isNotEmpty()) {
                val single = pickedMessages.singleOrNull()
                val canDelete = pickedMessages.any { it.userId == meId && it.deletedAt == null }
                val actions = if (single != null && single.deletedAt == null) actionsFor(app, single, roomId, meId, pinnedIds) else emptyList()
                // The menu sits next to the picked bubble (under it, or over it when there is no room below). The transcript is drawn from the
                // bottom (reverseLayout), so an item's offset counts up from the bottom edge of the list; turn it into a distance from the top.
                val info = listState.layoutInfo
                val item = info.visibleItemsInfo.firstOrNull { it.key == single?.id }
                val anchor = item?.let {
                    val listH = info.viewportSize.height
                    val fromBottom = it.offset - info.viewportStartOffset
                    val topPx = (listH - fromBottom - it.size).coerceIn(0, listH)
                    val bottomPx = (listH - fromBottom).coerceIn(0, listH)
                    with(density) { BubbleAnchor(topPx.toDp(), bottomPx.toDp(), single?.userId == meId) }
                }
                MessageActionsView(
                    selectedCount = pickedMessages.size,
                    reactions = if (single != null && single.deletedAt == null) quick else emptyList(),
                    actions = actions.map { MessageAction(it, danger = it == "Delete") },
                    barWords = buildList {
                        if (single != null && single.deletedAt == null) add("Reply") else add("Copy")
                        add("Forward")
                        if (canDelete) add("Delete")
                    },
                    onClose = { picked = emptyList() },
                    onBarWord = { w ->
                        when (w) {
                            "Reply" -> { replyTo = pickedMessages.first(); editing = null; picked = emptyList() }
                            "Copy" -> { copy(pickedMessages); picked = emptyList() }
                            "Forward" -> forwardingAll = pickedMessages
                            "Delete" -> confirmDelete = pickedMessages
                        }
                    },
                    onReact = { e -> val m = single ?: return@MessageActionsView; picked = emptyList(); scope.launch { runCatching { reactWith(m, e) } } },
                    onMore = { val m = single ?: return@MessageActionsView; picked = emptyList(); reactFor = m; focusManager.clearFocus(); keyboard?.hide(); panelTab = 0; panel = true },
                    onAction = { a ->
                        val m = single ?: return@MessageActionsView
                        val label = a.label
                        when (label) {
                            "Reply" -> { replyTo = m; editing = null; picked = emptyList() }
                            "Forward" -> forwardingAll = listOf(m)
                            "Copy" -> { copy(listOf(m)); picked = emptyList() }
                            "Edit" -> { picked = emptyList(); editing = m; replyTo = null; draft = app.repo.textOf(roomId, m.body) ?: m.body }
                            "Pin", "Unpin" -> { picked = emptyList(); scope.launch { runCatching { app.repo.pin(m) }.onFailure { notice = it.message } } }
                            "Read aloud" -> { reader.say(app.repo.textOf(roomId, m.body).orEmpty()); picked = emptyList() }
                            "Show original" -> { picked = emptyList(); m.replyTo?.id?.let { jumpTo(it) } }
                            "Message info" -> { infoFor = m; picked = emptyList() }
                            "Delete" -> confirmDelete = listOf(m)
                        }
                    },
                    modifier = Modifier.weight(1f), menuTop = 59.dp, anchor = anchor,
                    behind = { TranscriptArea(Modifier.fillMaxSize()) },
                )
            } else {
                // Everything above the message box dims while a drawer is open (che, Dec 20); a tap on it closes the drawer.
                Box(Modifier.weight(1f).fillMaxWidth()) {
                Column(Modifier.fillMaxSize()) {
                    if (head != null) {
                        val onBack: (() -> Unit)? = if (embedded) null else ({ nav.back(); Unit })
                        if (short) ShortChatHeader(head, onBack, onDetails = onDetails ?: { nav.navigate("room/$roomId") }, onNudge = sendNudge, onCall = { call() }, onMore = { moreMenu = true })
                        else ConversationHeader(head, onBack, onDetails = onDetails ?: { nav.navigate("room/$roomId") }, onNudge = sendNudge, onCall = { call() }, onMore = { moreMenu = true })
                    } else Box(Modifier.fillMaxWidth().height(if (short) 44.dp else if (org.hearth.ember.ui.hearth.HearthLook.compact) 76.dp else 118.dp).then(Modifier.sky()))

                    calls[roomId]?.takeIf { !inCallHere }?.let { c ->
                        val mineElsewhere = meId.isNotEmpty() && meId in c.participants
                        val names = c.participants.map { id -> if (id == meId) "You" else users[id]?.displayName ?: "Someone" }
                        val text = when {
                            c.ringing && c.startedBy.substringBefore(':') == meId -> "Ringing…"
                            c.ringing -> "${c.startedByName} is calling"
                            c.participants.isEmpty() -> "Call ended"
                            else -> "In a call: " + names.take(3).joinToString(", ") + (if (names.size > 3) " +${names.size - 3}" else "")
                        }
                        Box(Modifier.padding(top = 6.dp, start = sideEdges().first, end = sideEdges().second)) { NoticeStrip(text, if (mineElsewhere) "Switch" else "Join", onAction = { call() }) }
                    }
                    // In landscape an open drawer needs every line it can get: the pinned strip steps aside.
                    room?.pinBanner?.takeIf { !(short && drawerOpen) }?.let { p ->
                        val text = if (p.body.isBlank()) "Attachment" else app.repo.textOf(roomId, p.body)?.replace('\n', ' ') ?: "Encrypted message"
                        Box(Modifier.padding(top = 6.dp, start = sideEdges().first, end = sideEdges().second)) { NoticeStrip("📌 $text", "Show", onAction = { jumpTo(p.id) }, onClose = { scope.launch { runCatching { app.repo.closePin(roomId, p.id) } } }) }
                    }
                    TranscriptArea(Modifier.weight(1f))
                }
                if (dim > 0f) Box(
                    Modifier.matchParentSize().graphicsLayer { alpha = dim }.background(H.Scrim)
                        .pointerInput(Unit) { detectTapGestures { panel = false; reactFor = null; attachOpen = false } },
                )
                }
            }

            notice?.let { Box(Modifier.padding(start = sideEdges().first, end = sideEdges().second)) { NoticeStrip(it, onClose = { notice = null }) } }

            // Both drawers share one height, tall enough to show the whole attach drawer without scrolling (che, Dec 20).
            // Only a window too short for that (a phone on its side) caps it and lets the drawer scroll.
            val navBottom = with(LocalDensity.current) { androidx.compose.foundation.layout.WindowInsets.navigationBars.getBottom(this).toDp() }
            val panelHeight = maxOf(keyboardDp, (AttachDrawerHeight + navBottom).value)
                .coerceAtMost(viewportHeight.value * (if (short) 0.55f else 0.7f)).coerceAtLeast(if (short) 190f else 260f).dp
            when {
                reactFor != null && panel -> Unit
                room?.encrypted == true && e2eeStatus != org.hearth.ember.data.E2eeStatus.Ready -> EncryptionGate(e2eeStatus) { create ->
                    scope.launch { runCatching { app.e2ee.init(createIfMissing = create) }.onFailure { notice = it.message } }
                }
                recording -> RecordingRow(recorder, onDiscard = { recorder.cancel(); recording = false }, onSend = { sendRecording() })
                else -> {
                    val members = if (room?.isDm == false) room.members else emptyList()
                    var tfv by remember(roomId) { mutableStateOf(TextFieldValue(draft)) }
                    if (tfv.text != draft) tfv = TextFieldValue(draft, TextRange(draft.length))
                    val spell = rememberSpell(draft)
                    androidx.compose.runtime.CompositionLocalProvider(LocalSpell provides spell) {
                    ComposerExtras(tfv, members, meId, server, onValue = { tfv = it; draft = it.text })
                    val field: @Composable (Modifier) -> Unit = { box ->
                        MessageField(
                            tfv, { tfv = it; if (it.text != draft) draft = it.text }, box, enterSends, onSend = { send() }, focus = fieldFocus,
                            onFocused = { panel = false; attachOpen = false }, hint = if (editing != null) "Edit message" else "Message", short = short,
                        )
                    }
                    val context2 = replyTo ?: editing
                    val replying = context2?.let { m ->
                        val words = if (m.body.isBlank()) "Attachment" else app.repo.textOf(roomId, m.body)?.replace('\n', ' ') ?: "Encrypted message"
                        if (editing != null) words else (if (m.userId == meId) "yourself" else m.user?.displayName ?: app.repo.userName(m.userId)) + ": " + words
                    }
                    val cancelContext = { if (editing != null) draft = ""; replyTo = null; editing = null }
                    if (short) {
                        if (replying != null) ShortContextRow(if (editing != null) "Editing" else "Replying to", replying, cancelContext)
                        Box(Modifier.then(if (panel || attachOpen) Modifier else Modifier.navigationBarsPadding())) {
                            ShortComposer(
                                draft, { draft = it }, onSend = { send() }, onEmoji = { toggleEmoji() }, onSticker = { openPanelOn(2) },
                                onAttach = { focusManager.clearFocus(); keyboard?.hide(); panel = false; reactFor = null; attachOpen = true }, onMic = { record() }, field = field, drawerOpen = panel,
                                onNudge = if (nudgeInBar) sendNudge else null,
                            )
                        }
                    } else Composer(
                        draft, { draft = it }, onSend = { send() }, onEmoji = { toggleEmoji() }, onSticker = { openPanelOn(2) },
                        onAttach = { focusManager.clearFocus(); keyboard?.hide(); panel = false; reactFor = null; attachOpen = true }, onMic = { record() },
                        replying = replying, onCancelReply = cancelContext, enabled = !sending, field = field,
                        replyLabel = if (editing != null) "Editing" else "Replying to", bottomInset = !panel && !attachOpen, drawerOpen = panel,
                        onNudge = if (nudgeInBar) sendNudge else null,
                    )
                    }
                }
            }
            // One drawer place: opening grows it up from the message box, switching cross-fades while the height eases to the new
            // drawer's, closing shrinks it away. Nothing jumps (che, Dec 20).
            AnimatedContent(
                targetState = drawerKind, label = "drawer",
                transitionSpec = {
                    val size = SizeTransform(clip = true) { _, _ -> spring(dampingRatio = 0.86f, stiffness = Spring.StiffnessMediumLow) }
                    when {
                        initialState == 0 -> (fadeIn(tween(160)) + slideInVertically(spring(dampingRatio = 0.86f, stiffness = Spring.StiffnessMediumLow)) { it / 3 }) togetherWith fadeOut(tween(1))
                        targetState == 0 -> fadeIn(tween(1)) togetherWith (fadeOut(tween(160)) + slideOutVertically(tween(220)) { it / 3 })
                        else -> (fadeIn(tween(200)) togetherWith fadeOut(tween(120, delayMillis = 180))).apply { targetContentZIndex = 1f }
                    } using size
                },
            ) { kind ->
              when (kind) {
                1 -> DrawerPanel(
                    height = panelHeight - navBottom, tab = panelTab, onTab = { panelTab = it }, reacting = reactFor != null,
                    onEmoji = { e ->
                        val target = reactFor
                        if (target != null) { reactFor = null; panel = false; scope.launch { runCatching { reactWith(target, e) } } }
                        else draft += e
                    },
                    onSticker = { sendFavourite(it, "image/webp") }, onGif = { sendFavourite(it, "image/gif") },
                    onServerSticker = { sendServerSticker(it) },
                    onOnline = { item, kind -> sendOnline(item, kind) }, onBytes = { b, n, m -> sendReady(b, n, m) },
                    onSettings = { panel = false; nav.navigate("settings/online") },
                    onClose = { panel = false; reactFor = null },
                )
                2 -> AttachDrawer(
                    SendPreview(attachHd, attachCaption),
                    onPick = { k ->
                        attachOpen = false
                        when (k) {
                            AttachKind.Photos -> pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
                            AttachKind.Camera -> capture(false)
                            AttachKind.Video -> capture(true)
                            AttachKind.File -> pickFile.launch(arrayOf("*/*"))
                            AttachKind.Voice -> record()
                            AttachKind.Nudge -> sendNudge()
                            AttachKind.Gifs -> openPanelOn(1)
                            AttachKind.Stickers -> openPanelOn(2)
                        }
                    },
                    onQuality = { attachHd = it }, onCaption = { attachCaption = it }, onDismiss = { attachOpen = false }, maxHeight = panelHeight,
                    )
                else -> Box(Modifier.fillMaxWidth())
              }
            }
        }

    }

    // Before pictures, videos or files go: a look, HD or standard, and a caption (it goes with the first).
    outgoing?.let { list ->
        val first = list.first()
        val mime = remember(first) { context.contentResolver.getType(first).orEmpty() }
        val visual = (mime.startsWith("image/") && mime != "image/gif") || mime.startsWith("video/")
        var caption by remember(list) { mutableStateOf(attachCaption) }
        var hd by remember(list) { mutableStateOf(attachHd) }
        HearthDialog(
            title = if (list.size == 1) "Send" else "Send ${list.size}", confirm = "Send",
            onConfirm = {
                val quality = if (!visual) null else if (hd) Quality.HD else Quality.Standard
                val words = caption.trim()
                attachCaption = ""
                scope.launch {
                    sending = true
                    for ((i, uri) in list.withIndex()) {
                        beginUpload()
                        runCatching { app.repo.sendUri(roomId, uri, if (i == 0) words else "", quality, onProgress = onUpload) }
                            .onSuccess { app.sounds.play(SoundPlayer.Kind.Out) }.onFailure { notice = it.message }
                        endUpload()
                    }
                    sending = false
                }
            },
            onDismiss = { outgoing = null },
        ) {
            if (mime.startsWith("image/")) AsyncImage(model = first, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxWidth().height(180.dp).clip(RoundedCornerShape(10.dp)))
            else if (mime.startsWith("video/")) {
                val still by produceState<android.graphics.Bitmap?>(null, first) {
                    value = withContext(Dispatchers.IO) {
                        runCatching {
                            val r = android.media.MediaMetadataRetriever()
                            try { r.setDataSource(context, first); r.getFrameAtTime(500_000, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC) } finally { r.release() }
                        }.getOrNull()
                    }
                }
                still?.let { Image(it.asImageBitmap(), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxWidth().height(180.dp).clip(RoundedCornerShape(10.dp))) }
            } else {
                val name = remember(first) {
                    runCatching {
                        context.contentResolver.query(first, null, null, null, null)?.use { c ->
                            if (c.moveToFirst()) c.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { c.getString(it) } else null
                        }
                    }.getOrNull() ?: "File"
                }
                Text(name, style = H.bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (visual) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton("HD", if (hd) ButtonKind.Primary else ButtonKind.Plain) { hd = true }
                PillButton("Standard", if (hd) ButtonKind.Plain else ButtonKind.Primary) { hd = false }
            }
            HearthField(caption, { caption = it }, "Add a caption…")
        }
    }

    if (moreMenu) HearthMenu(head?.title, listOfNotNull(
        MenuItem("Search") { searching = true },
        MenuItem("Pins") { pinsOpen = true },
        MenuItem("Details") { nav.navigate("room/$roomId") },
        MenuItem("Shared media") { nav.navigate("media/$roomId") },
        MenuItem("Mark as read") { app.repo.markReadIfViewing(roomId) },
        if (room?.isDm == false) MenuItem("Leave group", danger = true) {
            scope.launch { runCatching { app.api.leaveRoom(roomId) }.onSuccess { if (embedded) app.selectedRoom.value = null else nav.back() }.onFailure { notice = it.message } }
        } else null,
    ), onDismiss = { moreMenu = false })

    if (pinsOpen) PinsPanel(roomId, onShow = { id -> pinsOpen = false; jumpTo(id) }, onDismiss = { pinsOpen = false })

    confirmDelete?.let { list ->
        val mineOnly = list.filter { it.userId == meId && it.deletedAt == null }
        HearthDialog(
            title = if (mineOnly.size == 1) "Delete this message?" else "Delete ${mineOnly.size} messages?", confirm = "Delete", danger = true,
            onConfirm = { picked = emptyList(); scope.launch { for (m in mineOnly) runCatching { app.repo.delete(m) }.onFailure { notice = it.message } } },
            onDismiss = { confirmDelete = null },
        )
    }

    forwardingAll?.let { list ->
        val targets = sortedForward(rooms)
        HearthMenu("Forward to", targets.map { r ->
            MenuItem(r.title(meId)) {
                picked = emptyList()
                scope.launch { for (m in list) runCatching { app.repo.forward(m, r.id) }.onFailure { notice = it.message } }
            }
        }, onDismiss = { forwardingAll = null })
    }

    infoFor?.let { m ->
        val readNames = room?.reads.orEmpty().filter { it.userId != meId && it.lastReadAt >= m.createdAt }.joinToString(", ") { app.repo.userName(it.userId) }
        HearthMenu("Message info", listOfNotNull(
            MenuItem("Sent ${dayLabel(m.createdAt)}, ${clockTime(m.createdAt)}") {},
            m.editedAt?.let { MenuItem("Edited ${dayLabel(it)}, ${clockTime(it)}") {} },
            MenuItem(if (readNames.isNotBlank()) "Read by $readNames" else "Not read yet") {},
        ), onDismiss = { infoFor = null })
    }

    stickerFor?.let { a ->
        val bytes by produceState<ByteArray?>(null, a.id) {
            value = withContext(Dispatchers.IO) {
                runCatching { val raw = app.api.downloadAttachment(a.id); if (a.encrypted != 0) app.e2ee.openFile(roomId, a.envelope, raw) else raw }.getOrNull()
            }
        }
        val favourites by app.stickers.items.collectAsState()
        val server by app.serverStickers.state.collectAsState()
        val onServer by app.serverStickers.supported.collectAsState()
        val b = bytes
        // A sticker from the server's packs is favourited by its id; any other picture becomes one of the account's own stickers.
        val known = remember(a.filename, server) { if (onServer) app.serverStickers.stickerFor(a.filename) else null }
        val saved = remember(b, favourites, server) {
            if (onServer) known != null && app.serverStickers.isFavourite(known.id) else b != null && app.stickers.has(b)
        }
        HearthMenu("Sticker", if (b == null && known == null) listOf(MenuItem("…") {}) else listOf(
            MenuItem(if (saved) "Remove from favourites" else "Add to favourites") {
                when {
                    onServer && known != null -> app.serverStickers.favourite(known, !saved)
                    onServer && b != null -> scope.launch { runCatching { app.serverStickers.keep(b, a.mime.ifBlank { "image/webp" }) }.onFailure { notice = it.message } }
                    b != null -> if (saved) app.stickers.remove(b) else app.stickers.add(b)
                }
            },
        ), onDismiss = { stickerFor = null })
    }

    viewer?.let { MediaViewer(roomId, it, onShowInChat = { id -> viewer = null; jumpTo(id) }) { viewer = null } }
}

/** Chats a message can be forwarded to: not encrypted ones, newest first. */
private fun sortedForward(rooms: List<Room>): List<Room> = org.hearth.ember.ui.hearth.sortedChats(rooms.filter { !it.encrypted })

/** What can be done with one message, in menu order. */
private fun actionsFor(app: org.hearth.ember.EmberApp, m: Message, roomId: String, meId: String, pinned: Set<String>): List<String> {
    val text = if (m.body.isBlank()) null else app.repo.textOf(roomId, m.body)?.takeIf { it.isNotBlank() }
    val mine = m.userId == meId
    return buildList {
        add("Reply")
        add("Forward")
        if (text != null) add("Copy")
        if (mine && text != null) add("Edit")
        add(if (m.id in pinned) "Unpin" else "Pin")
        if (text != null) add("Read aloud")
        if (m.replyTo != null) add("Show original")
        add("Message info")
        if (mine) add("Delete")
    }
}

/** One message as a transcript line. */
private fun lineOf(
    app: org.hearth.ember.EmberApp, m: Message, room: Room, meId: String, first: Boolean, selected: Boolean, pinned: Boolean, users: Map<String, User>,
): Line.Msg {
    val mine = m.userId == meId
    val plain = if (m.body.isBlank()) "" else app.repo.textOf(room.id, m.body)
    val encrypted = room.encrypted && m.body.isNotBlank() && plain == null
    val name = room.members.firstOrNull { it.id == m.userId }?.displayName?.ifBlank { null } ?: m.user?.displayName?.ifBlank { null } ?: app.repo.userName(m.userId)
    val quote = m.replyTo?.let { q ->
        val who = if (q.userId == meId) "You" else room.members.firstOrNull { it.id == q.userId }?.displayName ?: app.repo.userName(q.userId)
        val body = if (q.deleted) "Message deleted" else (if (q.body.isBlank()) "" else app.repo.textOf(room.id, q.body) ?: "Encrypted message").ifBlank { "Attachment" }
        "$who: $body"
    }
    val others = room.members.filter { it.id != meId }
    val readBy = room.reads.filter { r -> r.userId != meId && r.lastReadAt >= m.createdAt }
    val ticks = if (!mine || m.deletedAt != null) "" else if (readBy.isNotEmpty() || (others.isNotEmpty() && readBy.size >= others.size)) "✓✓" else "✓"
    val chips = m.reactions.groupBy { it.emoji }.map { (e, list) -> Chip(e, list.size, list.any { it.userId == meId }) }
    val text = when {
        encrypted -> if (app.e2ee.ready) "Encrypted message (older format)" else "Encrypted message"
        else -> plain.orEmpty()
    }
    return Line.Msg(
        key = m.id, mine = mine, who = if (!first) null else if (org.hearth.ember.ui.hearth.HearthLook.says) (if (mine) "You say:" else "$name says:") else if (!mine && !room.isDm) name else null,
        text = text, time = clockTime(m.createdAt), ticks = ticks, edited = m.editedAt != null && m.deletedAt == null,
        forwarded = m.forwarded, pinned = pinned, quote = quote, chips = chips, selected = selected, deleted = m.deletedAt != null,
        rich = if (!encrypted && text.isNotEmpty()) richText(text, if (room.isDm) emptyList() else room.members.map { users[it.id] ?: it }, meId, mine) else null,
        bare = m.deletedAt == null && text.isBlank() && quote == null && !m.forwarded && m.attachments.isNotEmpty() && m.attachments.all { it.isSticker },
    )
}

/** The words with links that open and @names that stand out (yours more). */
private fun richText(text: String, members: List<User>, meId: String, mine: Boolean = false): AnnotatedString = buildAnnotatedString {
    // In my own bubble the accent-tinted link colour would sit on the same tint, so links and names there take the bubble's ink.
    val linkInk = if (mine) H.OutText else H.Link
    fun plain(part: String) {
        for (piece in Mentions.split(part, members)) {
            val person = piece.person
            if (person == null) append(piece.text)
            else withStyle(SpanStyle(color = linkInk, fontWeight = FontWeight.SemiBold, background = if (person.id == meId) H.SelBottom else Color.Unspecified)) { append(piece.text) }
        }
    }
    var last = 0
    for (match in UrlPattern.findAll(text)) {
        plain(text.substring(last, match.range.first))
        withLink(LinkAnnotation.Url(match.value, TextLinkStyles(SpanStyle(color = linkInk, textDecoration = TextDecoration.Underline)))) { append(match.value) }
        last = match.range.last + 1
    }
    plain(text.substring(last))
}

private fun linkOf(app: org.hearth.ember.EmberApp, m: Message, room: Room): String? {
    if (room.encrypted || m.body.isBlank()) return null
    val text = app.repo.textOf(room.id, m.body) ?: return null
    return UrlPattern.find(text)?.value
}

/** Everything in a bubble besides its words: pictures, videos, stickers, voice notes, files, and a link's preview. */
@Composable
private fun Attachments(
    m: Message, room: Room, mine: Boolean,
    onImage: (Attachment) -> Unit, onVideo: (Attachment) -> Unit, onSticker: (Attachment) -> Unit, onFile: (Attachment) -> Unit,
    onHold: () -> Unit = {},
) {
    val context = LocalContext.current
    val app = context.ember
    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
        for (a in m.attachments) {
            val sealed = if (a.encrypted != 0 && a.envelope.isNotBlank()) app.e2ee.mimeOf(a.envelope) else null
            val shape = RoundedCornerShape(11.dp)
            when {
                a.isAudio || sealed?.startsWith("audio/") == true -> VoiceBubble(a, room.id, mine)
                a.isSticker -> StickerPicture(a, room.id, onHold) { onSticker(a) }
                a.isVideo || sealed?.startsWith("video/") == true -> VideoTile(a, onHold) { onVideo(a) }
                sealed?.startsWith("image/") == true -> EncryptedImage(a, room.id, onImage, null)
                a.isImage -> {
                    val request = remember(a.id) { ImageRequest.Builder(context).data(app.store.server + "/api/attachments/" + a.id).crossfade(true).build() }
                    Box(Modifier.width(MediaWidth).aspectRatio(ratioOf(a)).clip(shape).background(H.Wall).hearthClick({ onImage(a) }, onHold)) {
                        AsyncImage(model = request, contentDescription = a.filename, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        if (a.mime == "image/gif") Text("GIF", style = H.tiny.copy(color = Color.White), modifier = Modifier.padding(6.dp).clip(RoundedCornerShape(6.dp)).background(Color.Black.copy(alpha = 0.5f)).padding(horizontal = 5.dp))
                    }
                }
                else -> FileTile(a, mine, onHold) { onFile(a) }
            }
        }
        linkOf(app, m, room)?.let { LinkCard(it, mine) }
    }
}

private fun ratioOf(a: Attachment): Float =
    if ((a.width ?: 0) > 0 && (a.height ?: 0) > 0) (a.width!!.toFloat() / a.height!!).coerceIn(0.6f, 1.8f) else 1.33f

@Composable
private fun StickerPicture(a: Attachment, roomId: String, onHold: () -> Unit, onOpen: () -> Unit) {
    val context = LocalContext.current
    val app = context.ember
    val model: Any? = if (a.encrypted == 0) remember(a.id) { ImageRequest.Builder(context).data(app.store.server + "/api/attachments/" + a.id).build() }
    else {
        val revision by app.e2ee.revision.collectAsState()
        val bytes by produceState<ByteArray?>(null, a.id, revision) {
            value = withContext(Dispatchers.IO) { runCatching { app.e2ee.openFile(roomId, a.envelope, app.api.downloadAttachment(a.id)) }.getOrNull() }
        }
        bytes
    }
    Box(Modifier.size(140.dp).hearthClick(onOpen, onHold), contentAlignment = Alignment.Center) {
        if (model != null) AsyncImage(model = model, contentDescription = "Sticker", contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
        else Text("🔒", style = H.body)
    }
}

@Composable
private fun VideoTile(a: Attachment, onHold: () -> Unit, onOpen: () -> Unit) {
    val app = LocalContext.current.ember
    val thumb by produceState<VideoThumbs.Thumb?>(null, a.id) { if (a.encrypted == 0) value = VideoThumbs.of(app, a) }
    val bitmap = thumb?.bitmap
    val ratio = if (bitmap != null) (bitmap.width.toFloat() / bitmap.height).coerceIn(0.6f, 1.8f) else 1.78f
    Box(Modifier.width(MediaWidth).aspectRatio(ratio).clip(RoundedCornerShape(11.dp)).background(H.Dark).hearthClick(onOpen, onHold), contentAlignment = Alignment.Center) {
        if (bitmap != null) Image(bitmap.asImageBitmap(), a.filename, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        Box(Modifier.size(46.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.5f)), contentAlignment = Alignment.Center) {
            Text("▶", style = H.body.copy(color = Color.White, fontSize = 20.sp))
        }
        val progress = org.hearth.ember.ui.Transfers.downloads[a.id]
        val ms = thumb?.durationMs ?: 0L
        val label = if (progress != null) {
            if (progress.total > 0L) "${fileSize(progress.done)} of ${fileSize(progress.total)}" else fileSize(progress.done)
        } else if (ms > 0) org.hearth.ember.ui.callTimer(ms) else fileSize(a.size)
        Text(label, style = H.tiny.copy(color = Color.White), modifier = Modifier.align(Alignment.BottomStart).padding(6.dp).clip(RoundedCornerShape(6.dp)).background(Color.Black.copy(alpha = 0.5f)).padding(horizontal = 5.dp))
    }
}

@Composable
private fun FileTile(a: Attachment, mine: Boolean, onHold: () -> Unit, onOpen: () -> Unit) {
    val ink = if (mine) H.OutText else H.Text
    val progress = org.hearth.ember.ui.Transfers.downloads[a.id]
    Column(Modifier.widthIn(max = MediaWidth).clip(RoundedCornerShape(10.dp)).background(H.Text.copy(alpha = 0.06f)).hearthClick(onOpen, onHold).padding(10.dp)) {
        Text(a.filename.ifBlank { "File" }, style = H.bold.copy(color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(if (a.encrypted != 0) "Encrypted file" else fileSize(a.size), style = H.small.copy(color = ink.copy(alpha = 0.7f)))
        if (progress != null) {
            val f = if (progress.total > 0L) (progress.done.toFloat() / progress.total).coerceIn(0f, 1f) else 0f
            Bar(f, Modifier.padding(top = 6.dp).fillMaxWidth())
        }
    }
}

@Composable
private fun LinkCard(url: String, mine: Boolean) {
    val context = LocalContext.current
    val app = context.ember
    val preview by produceState<org.hearth.ember.data.LinkPreview?>(null, url) { value = runCatching { app.api.preview(url) }.getOrNull() }
    val p = preview ?: return
    if (p.title == null && p.description == null) return
    val ink = if (mine) H.OutText else H.Text
    Column(
        Modifier.widthIn(max = MediaWidth).clip(RoundedCornerShape(10.dp)).background(H.Text.copy(alpha = 0.06f))
            .clickable { runCatching { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, Uri.parse(url)).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) } },
    ) {
        if (p.image != null) AsyncImage(model = p.image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxWidth().height(110.dp))
        Column(Modifier.padding(8.dp)) {
            p.siteName?.let { Text(it, style = H.tiny.copy(color = if (mine) ink.copy(alpha = 0.8f) else H.Link)) }
            p.title?.let { Text(it, style = H.bold.copy(color = ink), maxLines = 2, overflow = TextOverflow.Ellipsis) }
            p.description?.let { Text(it, style = H.small.copy(color = ink.copy(alpha = 0.75f)), maxLines = 2, overflow = TextOverflow.Ellipsis) }
        }
    }
}

@Composable
private fun Bar(fraction: Float, modifier: Modifier) {
    Box(modifier.height(4.dp).clip(RoundedCornerShape(2.dp)).background(H.LineSoft)) {
        Box(Modifier.fillMaxWidth(fraction).height(4.dp).background(H.Accent))
    }
}

/** What is being sent, above the conversation so it never pushes the newest message away. */
@Composable
private fun UploadStrip(done: Long, total: Long, modifier: Modifier) {
    val known = total > 0L
    val (s0, s1) = sideEdges()
    Row(
        modifier.fillMaxWidth().background(H.Surface.copy(alpha = 0.95f)).drawBehind {
            drawLine(H.Line, androidx.compose.ui.geometry.Offset(0f, size.height), androidx.compose.ui.geometry.Offset(size.width, size.height), 1.dp.toPx())
        }.padding(start = 12.dp + s0, end = 12.dp + s1, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("Sending", style = H.tiny)
        Bar(if (known) (done.toFloat() / total).coerceIn(0f, 1f) else 0f, Modifier.weight(1f))
        Text(
            when { known && done >= total -> "Finishing…"; known -> fileSize(done) + " of " + fileSize(total); else -> "…" },
            style = H.tiny,
        )
    }
}

/** In place of the message box while recording a voice note (che's pick, Dec 20): the same box, with a bin, the time, the voice bars and Send. */
@Composable
private fun RecordingRow(recorder: VoiceRecorder, onDiscard: () -> Unit, onSend: () -> Unit) {
    var elapsed by remember { mutableStateOf(0L) }
    val levels = remember { androidx.compose.runtime.mutableStateListOf<Float>() }
    LaunchedEffect(Unit) {
        while (true) {
            elapsed = System.currentTimeMillis() - recorder.startedAt
            levels.add((recorder.maxAmplitude / 12000f).coerceIn(0f, 1f))
            if (levels.size > 200) levels.removeAt(0)
            delay(100)
        }
    }
    val (s0, s1) = sideEdges()
    Box(
        Modifier.fillMaxWidth().background(H.composer).drawBehind { drawLine(H.Line, androidx.compose.ui.geometry.Offset(0f, 0f), androidx.compose.ui.geometry.Offset(size.width, 0f), 1.dp.toPx()) }
            .navigationBarsPadding().padding(start = 10.dp + s0, end = 10.dp + s1, top = 8.dp, bottom = 10.dp),
    ) {
        RecordingBox(org.hearth.ember.ui.callTimer(elapsed), levels, onDiscard, onSend)
    }
}

/** The message box while recording: bin, red dot and time, the voice bars (newest on the right), and the round Send button. */
@Composable
internal fun RecordingBox(time: String, levels: List<Float>, onDiscard: () -> Unit, onSend: () -> Unit) {
    val shape = RoundedCornerShape(27.dp, 27.dp, 27.dp, 8.dp)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 54.dp).clip(shape).background(H.InputFill).border(1.dp, H.InputLine, shape).padding(horizontal = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(42.dp, 52.dp).clickable(onClick = onDiscard), contentAlignment = Alignment.Center) {
            androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Outlined.Delete, "Discard", tint = H.Danger, modifier = Modifier.size(22.dp))
        }
        Box(Modifier.padding(start = 2.dp).size(10.dp).clip(CircleShape).background(H.Danger))
        Text(time, style = H.bold, modifier = Modifier.padding(start = 8.dp, end = 10.dp))
        val ink = H.Accent
        androidx.compose.foundation.Canvas(Modifier.weight(1f).height(26.dp)) {
            val bar = 3.dp.toPx(); val gap = 2.dp.toPx(); val step = bar + gap
            val fit = (size.width / step).toInt()
            val shown = levels.takeLast(fit)
            shown.forEachIndexed { i, l ->
                val h = size.height * (0.15f + 0.85f * l)
                drawRoundRect(ink, androidx.compose.ui.geometry.Offset(i * step, (size.height - h) / 2), androidx.compose.ui.geometry.Size(bar, h), androidx.compose.ui.geometry.CornerRadius(bar / 2))
            }
        }
        Box(Modifier.size(50.dp, 52.dp).clickable(onClick = onSend), contentAlignment = Alignment.Center) {
            Box(Modifier.size(46.dp).clip(CircleShape).background(H.glossy).border(1.dp, H.OutLine, CircleShape), contentAlignment = Alignment.Center) {
                androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.AutoMirrored.Filled.Send, "Send voice note", tint = H.NavOnText, modifier = Modifier.size(22.dp))
            }
        }
    }
}

/** Shown in place of the message box in an encrypted chat this phone cannot read yet. */
@Composable
private fun EncryptionGate(status: org.hearth.ember.data.E2eeStatus, onTry: (createKey: Boolean) -> Unit) {
    val (s0, s1) = sideEdges()
    Box(Modifier.fillMaxWidth().background(H.composer).navigationBarsPadding().padding(start = 12.dp + s0, end = 12.dp + s1, top = 12.dp, bottom = 12.dp)) {
        HearthCard {
            Text(
                when (status) {
                    org.hearth.ember.data.E2eeStatus.None -> "End-to-end encryption isn't set up yet."
                    org.hearth.ember.data.E2eeStatus.Waiting -> "Waiting to be let in from a device that can read this chat."
                    else -> "Checking encryption…"
                },
                style = H.body,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton("Check again", ButtonKind.Plain) { onTry(false) }
                if (status == org.hearth.ember.data.E2eeStatus.None) PillButton("Set up on this phone", ButtonKind.Primary) { onTry(true) }
            }
        }
    }
}

@Composable
private fun ShortContextRow(label: String, text: String, onCancel: () -> Unit) {
    val (s0, s1) = sideEdges()
    Row(
        Modifier.fillMaxWidth().background(H.composer).padding(start = 12.dp + s0, end = 12.dp + s1, top = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("$label $text", style = H.body.copy(fontSize = 12.sp, color = H.ReplyText), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Text("×", style = H.body.copy(fontSize = 16.sp, color = H.TextSoft), modifier = Modifier.clickable(onClick = onCancel).padding(horizontal = 6.dp))
    }
}

/** Above the message box: the @name list in a group, and the spelling strip for the word the cursor is on. */
@Composable
private fun ComposerExtras(tfv: TextFieldValue, members: List<User>, meId: String, server: String, onValue: (TextFieldValue) -> Unit) {
    val context = LocalContext.current
    val (s0, s1) = sideEdges()
    val mention = if (members.isNotEmpty() && tfv.selection.collapsed) Mentions.trigger(tfv.text, tfv.selection.start) else null
    val options = if (mention != null) Mentions.matches(members, mention.query, meId) else emptyList()
    if (mention != null && options.isNotEmpty()) Column(
        Modifier.fillMaxWidth().background(H.Surface).drawBehind {
            drawLine(H.Line, androidx.compose.ui.geometry.Offset(0f, 0f), androidx.compose.ui.geometry.Offset(size.width, 0f), 1.dp.toPx())
        }.heightIn(max = 220.dp).verticalScroll(rememberScrollState()).padding(start = s0, end = s1),
    ) {
        for (person in options) PersonRow(
            person.displayName.ifBlank { person.username }, "@" + person.username, pictureOf(person, server), person.isOnline, tileSize = 32.dp,
            onClick = {
                val (t, cursor) = Mentions.insert(tfv.text, mention, tfv.selection.start, person)
                onValue(TextFieldValue(t, TextRange(cursor)))
            },
        )
    }
    // Spelling: the word the cursor is in, else the one last shown, else the last mistake; it stays until dealt with.
    val spellOn by context.ember.prefs.spellCheck.collectAsState()
    val state = LocalSpell.current ?: return
    val text = tfv.text
    fun wordOf(e: SpellError) = text.substring(e.start.coerceIn(0, text.length), e.end.coerceIn(0, text.length))
    val errors = state.errors.filter { it.end <= text.length && wordOf(it).lowercase() !in state.ignored }
    val here = if (spellOn && tfv.selection.collapsed) SpellChecker.at(errors, tfv.selection.start) else null
    LaunchedEffect(here?.start, here?.end, text) { here?.let { state.lastWord = wordOf(it) } }
    val target = if (!spellOn) null else here ?: errors.firstOrNull { wordOf(it) == state.lastWord } ?: errors.lastOrNull()
    if (target != null) {
        val word = wordOf(target)
        val position = errors.indexOf(target) + 1
        Row(
            Modifier.fillMaxWidth().background(H.composer).horizontalScroll(rememberScrollState()).padding(start = 12.dp + s0, end = 12.dp + s1, top = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (errors.size > 1) "$word  $position/${errors.size}" else word, style = H.bold.copy(color = H.Danger),
                modifier = Modifier.clickable {
                    val next = errors[position % errors.size]
                    state.lastWord = wordOf(next)
                    onValue(tfv.copy(selection = TextRange(next.end)))
                }.padding(vertical = 4.dp),
            )
            for (s in target.suggestions.take(5)) SmallPill(s) {
                val (t, cursor) = SpellChecker.apply(text, target, s)
                onValue(TextFieldValue(t, TextRange(cursor)))
            }
            Text("Ignore", style = H.body.copy(fontSize = 12.5.sp, color = H.Link), modifier = Modifier.clickable { state.ignored = state.ignored + word.lowercase() }.padding(4.dp))
        }
    }
}

/** The spelling state shared by the field (which draws the squiggles) and the strip above it. */
private class SpellState {
    var errors by mutableStateOf<List<SpellError>>(emptyList())
    var ignored by mutableStateOf<Set<String>>(emptySet())
    var lastWord by mutableStateOf<String?>(null)
}

private val LocalSpell = androidx.compose.runtime.compositionLocalOf<SpellState?> { null }

@Composable
private fun rememberSpell(text: String): SpellState {
    val context = LocalContext.current
    val spellOn by context.ember.prefs.spellCheck.collectAsState()
    val checker = remember { SpellChecker(context) }
    DisposableEffect(Unit) { onDispose { checker.close() } }
    val state = remember { SpellState() }
    LaunchedEffect(text, spellOn) {
        if (!spellOn) { state.errors = emptyList(); return@LaunchedEffect }
        delay(350)
        state.errors = checker.check(text)
    }
    return state
}

/** The message box itself: keeps its own cursor, underlines mistakes, and a hardware Enter sends (Shift+Enter is a new line). */
@Composable
private fun MessageField(
    tfv: TextFieldValue, onValue: (TextFieldValue) -> Unit, box: Modifier, enterSends: Boolean, onSend: () -> Unit,
    focus: FocusRequester, onFocused: () -> Unit, hint: String, short: Boolean,
) {
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val spell = LocalSpell.current
    val ignored = spell?.ignored.orEmpty()
    val errors = spell?.errors.orEmpty().filter { it.end <= tfv.text.length && tfv.text.substring(it.start, it.end).lowercase() !in ignored }
    BasicTextField(
        value = tfv, onValueChange = onValue, maxLines = if (short) 3 else 6,
        textStyle = H.body, cursorBrush = SolidColor(H.Accent), onTextLayout = { layout = it },
        keyboardOptions = KeyboardOptions(imeAction = if (enterSends) ImeAction.Send else ImeAction.Default, capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
        keyboardActions = KeyboardActions(onSend = { onSend() }),
        modifier = Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { if (it.isFocused) onFocused() }.onPreviewKeyEvent { e ->
            if (e.type == KeyEventType.KeyDown && (e.key == Key.Enter || e.key == Key.NumPadEnter) && !e.isShiftPressed) { onSend(); true } else false
        },
        decorationBox = { inner ->
            Box(box.padding(horizontal = 4.dp, vertical = if (short) 8.dp else 10.dp)) {
                if (tfv.text.isEmpty()) Text(hint, style = H.body.copy(color = H.Hint))
                Box(Modifier.drawBehind { drawSpellErrors(layout, errors, H.Danger) }) { inner() }
            }
        },
    )
}

/** Emoji, GIFs and stickers where the keyboard was. Reacting shows the emoji only. */
@Composable
private fun DrawerPanel(
    height: Dp, tab: Int, onTab: (Int) -> Unit, reacting: Boolean, onEmoji: (String) -> Unit,
    onSticker: (File) -> Unit, onGif: (File) -> Unit, onOnline: (org.hearth.ember.data.OnlineItem, MediaKind) -> Unit,
    onBytes: (ByteArray, String, String) -> Unit, onSettings: () -> Unit,
    onServerSticker: (org.hearth.ember.data.Sticker) -> Unit = {},
    onClose: () -> Unit = {},
) {
    // Dragging the drawer's top down moves it with the finger and closes it, like the attach sheet.
    val drag = rememberSheetDrag(onClose)
    val context = LocalContext.current
    val recentPrefs = remember { context.getSharedPreferences("ember_emoji", Context.MODE_PRIVATE) }
    val recents = remember { androidx.compose.runtime.mutableStateListOf<String>().apply { addAll((recentPrefs.getString("recent", "") ?: "").split(' ').filter { it.isNotEmpty() }.take(24)) } }
    var query by remember { mutableStateOf("") }
    val catalog = remember { EmojiData.load(context) }
    val items = remember(query, recents.size) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) emptyList() else catalog.flatMap { it.second }.filter { it.second.contains(q) }.map { it.first }.distinct().take(120)
    }
    val sections = remember(recents.size, recents.firstOrNull()) {
        listOf(EmojiSection("Recently used", "🕘", recents.toList())) +
            catalog.map { (group, list) -> EmojiSection(group, EmojiData.iconOf(group, list), list.map { it.first }) }
    }
    val pick: (String) -> Unit = { e ->
        recents.remove(e); recents.add(0, e)
        while (recents.size > 24) recents.removeAt(recents.lastIndex)
        recentPrefs.edit().putString("recent", recents.joinToString(" ")).apply()
        onEmoji(e)
    }
    val tabs = if (reacting) listOf("Emoji") else listOf("Emoji", "GIFs", "Stickers")
    val current = if (reacting) 0 else tab
    Box(Modifier.fillMaxWidth().drawerBed().navigationBarsPadding().clipToBounds()) {
        EmojiPanel(
            tabs, current, onTab, query, { query = it }, items, pick, modifier = Modifier.sheetOffset(drag).height(height), sections = sections,
            handle = Modifier.sheetHandle(drag),
            bodyFor = { t ->
                when (if (reacting) 0 else t) {
                    1 -> ({ MediaPicker(MediaKind.Gif, onGif, { onOnline(it, MediaKind.Gif) }, onBytes, onSettings, height - 60.dp) })
                    2 -> ({ org.hearth.ember.ui.chat.StickerPicker(onServerSticker, { onOnline(it, MediaKind.Sticker) }, onBytes, onSticker, onSettings, height - 60.dp) })
                    else -> null
                }
            },
        )
    }
}

/**
 * Every emoji in its Unicode group (res/raw/emoji_groups.txt, made from Unicode's emoji-test.txt by
 * tools/emoji/make_groups.py), with its Unicode name for search. Emoji the phone's font cannot draw are left out.
 */
private object EmojiData {
    @Volatile private var cache: List<Pair<String, List<Pair<String, String>>>>? = null

    fun load(context: Context): List<Pair<String, List<Pair<String, String>>>> = cache ?: synchronized(this) {
        cache ?: run {
            val paint = android.graphics.Paint()
            val out = ArrayList<Pair<String, MutableList<Pair<String, String>>>>()
            context.resources.openRawResource(org.hearth.ember.R.raw.emoji_groups).bufferedReader().useLines { lines ->
                for (line in lines) when {
                    line.startsWith("#") || line.isBlank() -> {}
                    line.startsWith("@") -> out.add(line.substring(1) to ArrayList())
                    else -> {
                        val tab = line.indexOf('\t')
                        val e = if (tab < 0) line else line.substring(0, tab)
                        if (out.isNotEmpty() && paint.hasGlyph(e)) out.last().second.add(e to (if (tab < 0) "" else line.substring(tab + 1)))
                    }
                }
            }
            out.filter { it.second.isNotEmpty() }.also { cache = it }
        }
    }

    /** The strip button for a group: the usual keyboard picture, or its first emoji. */
    fun iconOf(group: String, list: List<Pair<String, String>>): String = when (group) {
        "Smileys & Emotion" -> "😀"; "People & Body" -> "👋"; "Animals & Nature" -> "🐻"; "Food & Drink" -> "🍔"
        "Travel & Places" -> "🚗"; "Activities" -> "⚽"; "Objects" -> "💡"; "Symbols" -> "🔣"; "Flags" -> "🏁"
        else -> list.firstOrNull()?.first ?: "•"
    }
}

/** A short strong buzz, for a nudge. */
private fun buzz(context: Context) {
    val vibrator = context.getSystemService(Context.VIBRATOR_SERVICE) as? android.os.Vibrator ?: return
    if (android.os.Build.VERSION.SDK_INT >= 26) vibrator.vibrate(android.os.VibrationEffect.createWaveform(longArrayOf(0, 90, 60, 90, 60, 160), -1))
    else @Suppress("DEPRECATION") vibrator.vibrate(longArrayOf(0, 90, 60, 90, 60, 160), -1)
}

/** What each server last said about calls, kept for the life of the process so a chat opens with the right header straight away. */
private object CallsFeature {
    private val off = java.util.concurrent.ConcurrentHashMap<String, Boolean>()
    fun offFor(server: String): Boolean = off[server] == true
    fun remember(server: String, isOff: Boolean): Boolean { off[server] = isOff; return isOff }
}

/**
 * The chat wallpaper in Hearth style, from the same prefs the Appearance page sets: "default" is the board's .wall sky wash, "accent" a light
 * wash of the accent colour, "photo" the saved photo. The old doodles (ui/chat/Wallpaper.kt) go over either wash when switched on, in the
 * accent colour, and the dimming darkens everything. A photo that is missing falls back to the sky wash.
 */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.hearthWallpaper(choice: String, doodles: Boolean, photo: androidx.compose.ui.graphics.ImageBitmap?, dim: Int, ink: Color) {
    if (choice == Wallpapers.PHOTO && photo != null) { paintWallpaper(Wallpapers.PHOTO, false, photo, dim, ink, H.Wall); return }
    if (choice == Wallpapers.ACCENT) drawRect(org.hearth.ember.ui.chat.washColor(Wallpapers.ACCENT, ink, H.Surface))
    else drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(0f to H.Wall, 0.4f to H.Surface))
    // paintWallpaper with a see-through light background draws only the doodles and the dimming over the wash above.
    paintWallpaper(Wallpapers.DEFAULT, doodles, null, dim, ink, Color.White.copy(alpha = 0f))
}
