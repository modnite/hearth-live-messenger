package org.hearth.messenger.ui.send

import android.graphics.Typeface
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.InsertDriveFile
import androidx.compose.material.icons.automirrored.filled.Redo
import androidx.compose.material.icons.automirrored.filled.RotateLeft
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.automirrored.filled.Undo
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.BorderColor
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Crop
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Flip
import androidx.compose.material.icons.filled.NorthEast
import androidx.compose.material.icons.filled.Title
import androidx.compose.material.icons.outlined.Circle
import androidx.compose.material.icons.outlined.Rectangle
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.hearth.messenger.ui.chat.FullScreenDialog
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthSlider
import org.hearth.messenger.ui.hearth.HearthSpinner
import org.hearth.messenger.ui.hearth.ViewerButton

internal val Glass = Color(0xFF1E2226)
internal val GlassLine = Color.White.copy(alpha = 0.19f)

/** The checkered glyph of Hide. */
private val HideIcon: ImageVector by lazy {
    ImageVector.Builder("Hide", 24.dp, 24.dp, 24f, 24f)
        .addPath(addPathNodes("M3 3h6v6H3zM15 3h6v6h-6zM9 9h6v6H9zM3 15h6v6H3zM15 15h6v6h-6z"), fill = SolidColor(Color.White)).build()
}

/** The typeface words on a photo are drawn in: the app's own, with its emoji. */
@Composable
fun wordsFont(): Typeface = LocalFontFamilyResolver.current.resolve(H.Font, FontWeight.SemiBold).value as Typeface

/**
 * What is about to be sent, full screen: photos, videos and files one after another, a caption, and for photos the editor (crop, draw, text,
 * hide). The same on the desktop (send.slint). [onSend] gets everything that is left in the strip.
 */
@Composable
fun SendScreen(start: List<Uri>, words: String, startHd: Boolean, onSend: (List<Outgoing>, String, Boolean) -> Unit, onClose: () -> Unit) {
    val context = LocalContext.current
    val items = remember(start) { mutableStateListOf<Outgoing>().apply { addAll(start.map { Outgoing.of(context, it) }) } }
    var at by remember(start) { mutableIntStateOf(0) }
    var caption by remember(start) { mutableStateOf(words) }
    var hd by remember(start) { mutableStateOf(startHd) }
    var tool by remember(start) { mutableStateOf<EditTool?>(null) }
    var before by remember(start) { mutableStateOf<EditHistory?>(null) }
    var leaving by remember { mutableStateOf(false) }
    val item = items.getOrNull(at) ?: return
    fun addAll(uris: List<Uri>) {
        if (uris.isNotEmpty()) { val first = items.size; items.addAll(uris.map { Outgoing.of(context, it) }); at = first }
    }
    val add = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(10)) { uris ->
        addAll(uris)
    }

    fun open(t: EditTool) { before = item.mark(); tool = t }
    fun cancelTool() { item.back(before); tool = null }
    fun leave() { if (tool != null) cancelTool() else if (items.any { it.edited || it.cut != null }) leaving = true else onClose() }
    fun drop(i: Int) { items.removeAt(i); at = at.let { if (it > i || it > items.lastIndex) it - 1 else it }.coerceAtLeast(0) }

    for (it in items) LaunchedEffect(it) {
        if (it.video) launch { loadFilm(context, it) }
        if (it.thumb == null) it.thumb = (if (it.video) videoStill(context, it.uri) else if (it.photo) loadUpright(context, it.uri, 480) else null)?.let(::Picture)
    }
    // The large copy is only kept for the one on screen.
    val large by produceState<Pair<Outgoing, Picture>?>(null, item) {
        value = null
        if (item.editable) loadUpright(context, item.uri, 1920)?.let { value = item to Picture(it) }
    }
    val player = if (item.video) rememberClipPlayer(item) else null
    val picture = large?.takeIf { it.first === item }?.second ?: item.thumb
    LaunchedEffect(picture) { if (picture != null) item.ready(picture.w, picture.h) }

    FullScreenDialog(::leave) {
        BoxWithConstraints(Modifier.fillMaxSize().takesDroppedFiles { if (tool == null) addAll(it) }.background(Color.Black)) {
            val wide = maxWidth > 640.dp
            val low = maxHeight < 480.dp
            Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
                val t = tool
                if (t == null) {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = if (low) 6.dp else 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        ViewerButton(::leave) { Icon(Icons.Filled.Close, "Close", Modifier.size(22.dp)) }
                        Spacer(Modifier.weight(1f))
                        if (item.editable && item.live != null) {
                            ViewerButton({ open(EditTool.Crop) }) { Icon(Icons.Filled.Crop, "Crop", Modifier.size(21.dp)) }
                            ViewerButton({ open(EditTool.Draw) }) { Icon(Icons.Filled.Edit, "Draw", Modifier.size(21.dp)) }
                            ViewerButton({ open(EditTool.Text) }) { Icon(Icons.Filled.Title, "Text", Modifier.size(23.dp)) }
                            ViewerButton({ open(EditTool.Hide) }) { Icon(HideIcon, "Hide", Modifier.size(19.dp)) }
                        }
                        item.clip?.let { c ->
                            Box(
                                Modifier.size(42.dp).clip(CircleShape).background(if (c.mute) Color(0xFF2F93C4) else Color.Black.copy(alpha = 0.45f)).border(1.dp, GlassLine, CircleShape).clickable { item.clip = c.copy(mute = !c.mute) },
                                contentAlignment = Alignment.Center,
                            ) { Icon(if (c.mute) Icons.AutoMirrored.Filled.VolumeOff else Icons.AutoMirrored.Filled.VolumeUp, if (c.mute) "Sound is off" else "Sound is on", tint = Color.White, modifier = Modifier.size(21.dp)) }
                        }
                    }
                    val latest by rememberUpdatedState(at)
                    Box(
                        Modifier.weight(1f).fillMaxWidth().clipToBounds().pointerInput(items) {
                            var moved = 0f
                            detectHorizontalDragGestures(
                                onDragStart = { moved = 0f },
                                onDragEnd = { if (abs(moved) > 48.dp.toPx()) (latest + if (moved < 0) 1 else -1).let { if (it in items.indices) at = it } },
                            ) { change, by -> change.consume(); moved += by }
                        },
                        contentAlignment = Alignment.Center,
                    ) { if (player != null) VideoShown(item, player) else Shown(item, picture) }
                    if (player != null) TrimBar(item, player, Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = if (low) 2.dp else 8.dp))
                    if (low) Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Strip(items, at, { at = it }, ::drop, { add.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }, Modifier.widthIn(max = 300.dp))
                        CaptionBar(caption, { caption = it }, hd.takeIf { items.any { it.editable || it.video } }, { hd = !hd }, { onSend(items.toList(), caption.trim(), hd) }, Modifier.weight(1f))
                    } else {
                        Strip(items, at, { at = it }, ::drop, { add.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }, Modifier.align(Alignment.CenterHorizontally).padding(vertical = 8.dp))
                        CaptionBar(caption, { caption = it }, hd.takeIf { items.any { it.editable || it.video } }, { hd = !hd }, { onSend(items.toList(), caption.trim(), hd) }, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 12.dp))
                    }
                } else if (picture != null) PhotoEditor(item, picture, t, wide || low, low, onCancel = ::cancelTool, onDone = { item.commit(); tool = null })
            }
        }
    }
    if (leaving) HearthDialog("Discard your changes?", confirm = "Discard", danger = true, onConfirm = { leaving = false; onClose() }, onDismiss = { leaving = false }) {}
}

/** The photo as edited, the video's still, or the file's name. */
@Composable
private fun Shown(item: Outgoing, picture: Picture?) {
    val edit = item.live
    val font = wordsFont()
    when {
        item.photo -> if (picture == null) HearthSpinner(color = Color.White) else {
            EditedCanvas(picture, edit ?: PhotoEdit(picture.w, picture.h), font, Modifier.fillMaxSize().semantics { contentDescription = item.name })
        }
        else -> Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(24.dp)) {
            Icon(Icons.AutoMirrored.Filled.InsertDriveFile, null, tint = Color.White, modifier = Modifier.size(64.dp))
            Text(item.name, style = H.bold.copy(color = Color.White), textAlign = TextAlign.Center, maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Where the crop of [edit] lies when it fills [w] by [h] as far as it goes. */
fun fitCrop(edit: PhotoEdit, w: Float, h: Float): Affine {
    val cw = edit.frameW * edit.crop.w
    val ch = edit.frameH * edit.crop.h
    val s = minOf(w / cw, h / ch)
    return Affine.move((w - cw * s) / 2 - edit.crop.l * edit.frameW * s, (h - ch * s) / 2 - edit.crop.t * edit.frameH * s) * Affine.scale(s)
}

@Composable
private fun EditedCanvas(picture: Picture, edit: PhotoEdit, font: Typeface, modifier: Modifier, cover: Boolean = false) {
    Canvas(modifier) {
        var view = fitCrop(edit, size.width, size.height)
        if (cover) {
            val c = maxOf(size.width / (edit.frameW * edit.crop.w), size.height / (edit.frameH * edit.crop.h)) / view.a
            view = Affine.move(size.width / 2, size.height / 2) * Affine.scale(c) * Affine.move(-size.width / 2, -size.height / 2) * view
        }
        drawIntoCanvas { drawCropped(it.nativeCanvas, picture, edit, view, font) }
    }
}

internal fun drawCropped(canvas: android.graphics.Canvas, picture: Picture, edit: PhotoEdit, view: Affine, font: Typeface, skip: Mark? = null) {
    val a = view.map(Pt(edit.crop.l * edit.frameW, edit.crop.t * edit.frameH))
    val b = view.map(Pt(edit.crop.r * edit.frameW, edit.crop.b * edit.frameH))
    canvas.save()
    canvas.clipRect(a.x, a.y, b.x, b.y)
    drawEdited(canvas, picture, edit, view, font, skip)
    canvas.restore()
}

@Composable
private fun Strip(items: List<Outgoing>, at: Int, onPick: (Int) -> Unit, onDrop: (Int) -> Unit, onAdd: () -> Unit, modifier: Modifier) {
    val font = wordsFont()
    val round = RoundedCornerShape(5.dp)
    Row(modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        items.forEachIndexed { i, item ->
            val on = i == at
            Box(
                Modifier.size(48.dp).alpha(if (on) 1f else 0.65f).clip(round).background(Glass).clickable { if (!on) onPick(i) }
                    .semantics { contentDescription = "Item ${i + 1}" },
                contentAlignment = Alignment.Center,
            ) {
                val p = item.thumb
                if (p != null) EditedCanvas(p, item.live ?: PhotoEdit(p.w, p.h), font, Modifier.fillMaxSize(), cover = true)
                else if (!item.photo && !item.video) Icon(Icons.AutoMirrored.Filled.InsertDriveFile, null, tint = Color.White, modifier = Modifier.size(22.dp))
                if (on) Box(Modifier.fillMaxSize().border(2.dp, Color.White, round))
                // The picked one can be taken out of the lot.
                if (on && items.size > 1) Box(
                    Modifier.align(Alignment.TopEnd).size(24.dp).clickable { onDrop(i) }, contentAlignment = Alignment.Center,
                ) { Box(Modifier.size(17.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.7f)), contentAlignment = Alignment.Center) { Icon(Icons.Filled.Close, "Remove", tint = Color.White, modifier = Modifier.size(12.dp)) } }
            }
        }
        Box(Modifier.size(48.dp).clip(round).background(Glass).border(1.dp, GlassLine, round).clickable(onClick = onAdd), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.Add, "Add photos", tint = Color.White, modifier = Modifier.size(22.dp))
        }
    }
}

@Composable
private fun CaptionBar(value: String, onChange: (String) -> Unit, hd: Boolean?, onHd: () -> Unit, onSend: () -> Unit, modifier: Modifier) {
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val round = RoundedCornerShape(24.dp)
        Row(Modifier.weight(1f).heightIn(min = 48.dp).clip(round).background(Glass).border(1.dp, GlassLine, round).padding(start = 18.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BasicTextField(
                value, onChange, maxLines = 4, textStyle = H.body.copy(fontSize = 15.sp, color = Color.White), cursorBrush = SolidColor(H.Accent),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                modifier = Modifier.weight(1f).padding(vertical = 10.dp).onPreviewKeyEvent { e ->
                    if (e.type == KeyEventType.KeyDown && (e.key == Key.Enter || e.key == Key.NumPadEnter) && !e.isShiftPressed) { onSend(); true } else false
                },
                decorationBox = { inner ->
                    if (value.isEmpty()) Text("Add a caption…", style = H.body.copy(fontSize = 15.sp, color = Color.White.copy(alpha = 0.6f)))
                    inner()
                },
            )
            if (hd != null) Text(
                "HD", style = H.bold.copy(fontSize = 12.5.sp, color = if (hd) Color(0xFF0A4A6B) else Color.White),
                modifier = Modifier.padding(start = 8.dp).clip(RoundedCornerShape(14.dp)).background(if (hd) Color.White else Color.Transparent)
                    .border(1.dp, if (hd) Color.White else Color.White.copy(alpha = 0.5f), RoundedCornerShape(14.dp)).clickable(onClick = onHd).padding(horizontal = 11.dp, vertical = 4.dp),
            )
        }
        Box(
            Modifier.size(48.dp).clip(CircleShape).background(Brush.verticalGradient(listOf(Color(0xFFD8F0FB), Color(0xFF6FC3E8)))).border(1.dp, Color(0xFF8FD0EE), CircleShape).clickable(onClick = onSend),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.AutoMirrored.Filled.Send, "Send", tint = Color(0xFF0A4A6B), modifier = Modifier.padding(start = 3.dp).size(22.dp)) }
    }
}

/** One tool at work: ✕ goes back to how the photo was, ✓ keeps it. */
@Composable
private fun PhotoEditor(item: Outgoing, picture: Picture, tool: EditTool, oneRow: Boolean, low: Boolean, onCancel: () -> Unit, onDone: () -> Unit) {
    val desk = remember(item, tool) { EditDesk(item, tool) }
    val focus = remember { FocusRequester() }
    Column(
        Modifier.fillMaxSize().onPreviewKeyEvent { e ->
            if (e.type != KeyEventType.KeyDown || !e.isCtrlPressed || desk.typing) return@onPreviewKeyEvent false
            when (e.key) {
                Key.Z -> { if (e.isShiftPressed) desk.redo() else desk.undo(); true }
                Key.Y -> { desk.redo(); true }
                else -> false
            }
        },
    ) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = if (low) 6.dp else 10.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            ViewerButton(onCancel) { Icon(Icons.Filled.Close, "Cancel", Modifier.size(22.dp)) }
            Spacer(Modifier.weight(1f))
            ViewerButton(desk::undo, Modifier.alpha(if (item.canUndo) 1f else 0.4f)) { Icon(Icons.AutoMirrored.Filled.Undo, "Undo", Modifier.size(22.dp)) }
            ViewerButton(desk::redo, Modifier.alpha(if (item.canRedo) 1f else 0.4f)) { Icon(Icons.AutoMirrored.Filled.Redo, "Redo", Modifier.size(22.dp)) }
            Spacer(Modifier.weight(1f))
            Box(
                Modifier.size(42.dp).clip(CircleShape).background(Brush.verticalGradient(listOf(Color(0xFF5CB8E2), Color(0xFF2F93C4)))).border(1.dp, Color(0xFF8FD0EE), CircleShape).clickable { desk.endTyping(); onDone() },
                contentAlignment = Alignment.Center,
            ) { Icon(Icons.Filled.Check, "Done", tint = Color.White, modifier = Modifier.size(24.dp)) }
        }
        EditSurface(desk, picture, focus, Modifier.weight(1f).fillMaxWidth())
        val gap = if (low) 6.dp else 12.dp
        val bar = Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, top = gap, bottom = if (low) 6.dp else 16.dp)
        if (oneRow) Row(bar, horizontalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterHorizontally), verticalAlignment = Alignment.CenterVertically) { Tools(desk, Modifier.width(130.dp)) }
        else Column(bar, verticalArrangement = Arrangement.spacedBy(gap), horizontalAlignment = Alignment.CenterHorizontally) { Tools(desk, Modifier.width(220.dp)) }
    }
}

@Composable
private fun Tools(desk: EditDesk, slider: Modifier) {
    when (desk.tool) {
        EditTool.Crop -> {
            Ruler(desk.edit.angle, desk::angle, desk::finish, Modifier.widthIn(max = 320.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ViewerButton(desk::turnLeft) { Icon(Icons.AutoMirrored.Filled.RotateLeft, "Turn left", Modifier.size(22.dp)) }
                Chips(EditDesk.Ratios.map { it.first }, desk.ratio, desk::pickRatio)
                ViewerButton(desk::flip) { Icon(Icons.Filled.Flip, "Flip", Modifier.size(22.dp)) }
            }
        }
        EditTool.Draw -> {
            Dots(desk)
            Row(Modifier.clip(RoundedCornerShape(21.dp)).background(Glass).border(1.dp, GlassLine, RoundedCornerShape(21.dp)).padding(3.dp)) {
                for ((pen, icon) in listOf(Pen.Pen to Icons.Filled.Edit, Pen.Marker to Icons.Filled.BorderColor, Pen.Arrow to Icons.Filled.NorthEast, Pen.Box to Icons.Outlined.Rectangle, Pen.Ring to Icons.Outlined.Circle)) {
                    val name = when (pen) { Pen.Pen -> "Pen"; Pen.Marker -> "Highlighter"; Pen.Arrow -> "Arrow"; Pen.Box -> "Box"; Pen.Ring -> "Circle" }
                    Box(
                        Modifier.size(44.dp, 36.dp).clip(RoundedCornerShape(18.dp)).background(if (desk.pen == pen) Color(0xFF2F93C4) else Color.Transparent).clickable { desk.pen = pen },
                        contentAlignment = Alignment.Center,
                    ) { Icon(icon, name, tint = Color.White, modifier = Modifier.size(20.dp)) }
                }
            }
            SizeRow(desk.inkPlace, { desk.inkPlace = it }, slider)
        }
        EditTool.Text -> {
            Dots(desk)
            Chips(listOf("Plain", "Boxed"), if (desk.boxed) 1 else 0) { desk.pickBoxed(it == 1) }
            SizeRow(desk.wordsPlace, desk::pickWordSize, slider)
        }
        EditTool.Hide -> Chips(listOf("Pixels", "Blur", "Black"), desk.hide.ordinal) { desk.pickHide(HideKind.entries[it]) }
    }
}

@Composable
private fun SizeRow(value: Int, onChange: (Int) -> Unit, modifier: Modifier) = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
    Box(Modifier.size(5.dp).clip(CircleShape).background(Color.White))
    HearthSlider(value, onChange, 0, 100, modifier.semantics { contentDescription = "Size" }, track = (value / 100f).let { f ->
        val rest = Color.White.copy(alpha = 0.35f)
        Brush.horizontalGradient(0f to Color(0xFF2F93C4), f to Color(0xFF2F93C4), f to rest, 1f to rest)
    })
    Box(Modifier.size(15.dp).clip(CircleShape).background(Color.White))
}

@Composable
private fun Dots(desk: EditDesk) = Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
    val names = listOf("White", "Black", "Red", "Orange", "Yellow", "Green", "Blue", "Purple")
    InkColours.forEachIndexed { i, c ->
        Box(
            Modifier.size(36.dp).clip(CircleShape).border(2.dp, if (desk.color == c) Color.White else Color.Transparent, CircleShape).clickable { desk.pickColor(c) }.semantics { contentDescription = names[i] },
            contentAlignment = Alignment.Center,
        ) { Box(Modifier.size(26.dp).clip(CircleShape).background(Color(c)).border(1.5.dp, Color.White.copy(alpha = 0.38f), CircleShape)) }
    }
}

@Composable
private fun Chips(names: List<String>, on: Int, onPick: (Int) -> Unit) = Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
    names.forEachIndexed { i, n ->
        Text(
            n, maxLines = 1, style = H.bold.copy(color = if (i == on) Color(0xFF0A4A6B) else Color.White),
            modifier = Modifier.clip(RoundedCornerShape(15.dp)).background(if (i == on) Color.White else Color.Transparent).clickable { onPick(i) }.padding(horizontal = 12.dp, vertical = 6.dp),
        )
    }
}

/** Straightening: drag the ruler; the angle above it goes back to 0 with a tap. */
@Composable
private fun Ruler(angle: Float, onAngle: (Float) -> Unit, onEnd: () -> Unit, modifier: Modifier) {
    val now by rememberUpdatedState(angle)
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text("${angle.roundToInt()}°", style = H.small.copy(color = Color.White), modifier = Modifier.clickable { onAngle(0f); onEnd() }.padding(horizontal = 14.dp, vertical = 2.dp))
        Canvas(
            Modifier.fillMaxWidth().height(30.dp).semantics { contentDescription = "Straighten" }.pointerInput(Unit) {
                var a = 0f
                detectHorizontalDragGestures(onDragStart = { a = now }, onDragEnd = onEnd, onDragCancel = onEnd) { change, by ->
                    change.consume()
                    a = (a - by / 8.dp.toPx()).coerceIn(-45f, 45f)
                    onAngle(if (abs(a) < 0.7f) 0f else a)
                }
            },
        ) {
            val step = 8.dp.toPx()
            val mid = size.width / 2
            for (d in -45..45) {
                val x = mid + (d - angle) * step
                if (x < 0 || x > size.width) continue
                val tall = if (d % 10 == 0) 14.dp.toPx() else 9.dp.toPx()
                val fade = 1f - abs(x - mid) / mid * 0.75f
                drawLine(Color.White.copy(alpha = 0.55f * fade), Offset(x, size.height - tall), Offset(x, size.height), 1.5.dp.toPx())
            }
            drawLine(Color(0xFF5CB8E2), Offset(mid, 4.dp.toPx()), Offset(mid, size.height), 2.5.dp.toPx())
        }
    }
}

private suspend fun videoStill(context: android.content.Context, uri: Uri): android.graphics.Bitmap? = withContext(Dispatchers.IO) {
    runCatching {
        val r = android.media.MediaMetadataRetriever()
        try { r.setDataSource(context, uri); r.getFrameAtTime(500_000, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC) } finally { r.release() }
    }.getOrNull() ?: runCatching { org.hearth.messenger.media.ChannelIo.of(context, uri)?.let { org.hearth.messenger.media.softStill(it, 1080) }?.first }.getOrNull()
}
