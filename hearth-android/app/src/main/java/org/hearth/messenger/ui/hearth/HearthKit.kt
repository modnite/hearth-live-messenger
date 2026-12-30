package org.hearth.messenger.ui.hearth

import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.composed
import androidx.compose.ui.input.pointer.isSecondaryPressed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.layout.layout
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.animation.core.animateFloat
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import kotlinx.coroutines.launch
import androidx.compose.foundation.gestures.draggable
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.sp
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBackIos

/* The pieces every Hearth screen is built from. Names follow the board CSS classes (.sky, .bar, .sec, .r, .tile, .nav ...). */

/** .sky: #3B9ECD at the top, #55B3DF at 90 dp, #D3EDF8 at 170 dp, white from 260 dp, whatever the box's height. */
fun Modifier.sky(): Modifier = drawBehind {
    // The sky band (che, Dec 19): a light sky that ends on a crisp line where the list starts, no fade to white.
    drawRect(Brush.verticalGradient(listOf(H.Sky2, H.Sky3)))
    drawLine(H.Line, androidx.compose.ui.geometry.Offset(0f, size.height - 0.5f), androidx.compose.ui.geometry.Offset(size.width, size.height - 0.5f), 1.dp.toPx())
}

/** .wall: the chat background, a pale wash fading to white. */
fun Modifier.wall(): Modifier = drawBehind {
    drawRect(Brush.verticalGradient(0f to H.Wall, 0.4f to H.Surface))
}

enum class Presence { Online, Busy, Away, Offline }

/** .p: the 10 dp presence square. */
@Composable
fun PresenceSquare(p: Presence, modifier: Modifier = Modifier) {
    val c = when (p) { Presence.Online -> H.SqOnline; Presence.Busy -> H.SqBusy; Presence.Away -> H.SqAway; Presence.Offline -> H.SqOffline }
    Box(modifier.size(10.dp).clip(RoundedCornerShape(2.dp)).background(c))
}

/** .tile: a square picture of [size] inside a 3 dp ring (so the whole tile is size + 6 dp, as the board's content-box CSS draws it), green when online and grey otherwise. */
@Composable
fun FramedTile(size: Dp, online: Boolean, modifier: Modifier = Modifier, frame: Brush? = null, picture: @Composable () -> Unit) {
    val shape = RoundedCornerShape(8.dp)
    val whole = size + 6.dp
    if (!HearthLook.tiles) {
        // Framed tiles off: the plain picture, rounded, with the presence square on its corner while online.
        Box(modifier.size(whole)) {
            Box(Modifier.size(whole).clip(RoundedCornerShape(whole * 0.22f))) { picture() }
            if (online) PresenceSquare(Presence.Online, Modifier.align(Alignment.BottomEnd).border(2.dp, H.Surface, RoundedCornerShape(2.dp)))
        }
        return
    }
    Box(modifier.size(whole).shadow(2.dp, shape).clip(shape).then(if (frame != null) Modifier.background(frame) else Modifier.background(if (online) H.Online else H.Offline))) {
        Box(Modifier.padding(3.dp).size(size).clip(RoundedCornerShape(5.dp))) { picture() }
        Box(Modifier.padding(3.dp).size(size).border(1.dp, Color.White.copy(alpha = 0.6f), RoundedCornerShape(5.dp)))
    }
}

/** .bar: the blue title bar of a sub-page, with a back chevron and words on the right. */
@Composable
fun TitleBar(title: String, onBack: (() -> Unit)?, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier.fillMaxWidth().background(H.bar).statusBarsPadding().padding(horizontal = 16.dp, vertical = if (HearthLook.compact) 9.dp else 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (onBack != null) Icon(
            Icons.AutoMirrored.Filled.ArrowBackIos, "Back", tint = H.OnBar,
            modifier = Modifier.size(16.dp).clickable(onClick = onBack),
        )
        Text(title, style = H.title, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        actions()
    }
}

/** A word in a title bar ("Edit", "Reply · Forward · Delete"). */
@Composable
fun BarWord(text: String, onClick: () -> Unit) {
    Text(text, style = H.body.copy(fontSize = 13.sp, color = H.OnBar), modifier = Modifier.clickable(onClick = onClick))
}

/** .sec: a presence or list section title, 16 sp blue with a grey count. */
@Composable
fun SectionTitle(text: String, count: String? = null, modifier: Modifier = Modifier, folded: Boolean? = null, onToggle: () -> Unit = {}) {
    // A foldable section (contact groups): the whole line folds it, a small triangle shows which way (same as the desktop app).
    Row(modifier.fillMaxWidth().then(if (folded != null) Modifier.clickable(onClick = onToggle) else Modifier).padding(start = 16.dp, end = 16.dp, top = 10.dp, bottom = 3.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.Bottom) {
        if (folded != null) {
            val tint = H.Section
            androidx.compose.foundation.Canvas(Modifier.padding(bottom = 6.dp).size(9.dp)) {
                val w = size.width; val h = size.height
                val p = androidx.compose.ui.graphics.Path().apply {
                    if (folded) { moveTo(w * 0.2f, 0f); lineTo(w * 0.95f, h / 2f); lineTo(w * 0.2f, h) }
                    else { moveTo(0f, h * 0.2f); lineTo(w, h * 0.2f); lineTo(w / 2f, h * 0.95f) }
                    close()
                }
                drawPath(p, tint)
            }
        }
        Text(text, style = H.section)
        if (count != null) Text(count, style = H.small.copy(fontSize = 12.sp, color = H.TextFaint), modifier = Modifier.padding(bottom = 2.dp))
    }
}

/** Capitals heading used on settings and details pages ("PREFERENCES", "3 MEMBERS"). */
@Composable
fun CapsTitle(text: String, modifier: Modifier = Modifier) {
    Text(text.uppercase(), style = H.caps, modifier = modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 4.dp))
}

/** .r: a 36 dp buddy-list row; selected rows get the pale blue wash and outline. */
@Composable
fun BuddyRow(selected: Boolean = false, onClick: () -> Unit = {}, onLongClick: (() -> Unit)? = null, content: @Composable RowScope.() -> Unit) {
    var m = Modifier.fillMaxWidth().height(if (HearthLook.compact) 28.dp else 36.dp)
    if (selected) m = m.background(H.selected).border(1.dp, H.SelLine)
    Row(
        m.hearthClick(onClick, onLongClick).padding(start = 26.dp, end = 16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp), content = content,
    )
}

/** .nav: the text-only pill tab bar at the bottom of the phone. */
@Composable
fun PillTabs(tabs: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().background(H.nav)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(H.Line))
        Row(
            Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, top = 10.dp, bottom = 12.dp).windowInsetsPadding(WindowInsets.navigationBars),
            horizontalArrangement = Arrangement.SpaceAround,
        ) {
            tabs.forEachIndexed { i, t ->
                val on = i == selected
                Text(
                    t, style = H.body.copy(fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = if (on) H.NavOnText else H.Section),
                    modifier = Modifier.clip(RoundedCornerShape(12.dp)).then(if (on) Modifier.background(H.NavOn) else Modifier)
                        .clickable { onSelect(i) }.padding(horizontal = 14.dp, vertical = 2.dp),
                )
            }
        }
    }
}

/** The rounded search field on the sky ("Search chats"). */
@Composable
fun SearchPill(value: String, onChange: (String) -> Unit, hint: String, modifier: Modifier = Modifier) {
    BasicTextField(
        value, onChange, singleLine = true, textStyle = H.body.copy(fontSize = 13.sp), cursorBrush = SolidColor(H.Accent),
        modifier = modifier.fillMaxWidth(),
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(H.InputFill).border(1.dp, H.InputLine, RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 8.dp)) {
                if (value.isEmpty()) Text(hint, style = H.body.copy(fontSize = 13.sp, color = H.Hint))
                inner()
            }
        },
    )
}

/** .in: the square-ish text field used on cards and forms. */
@Composable
fun HearthField(value: String, onChange: (String) -> Unit, hint: String, modifier: Modifier = Modifier, singleLine: Boolean = true, visual: androidx.compose.ui.text.input.VisualTransformation = androidx.compose.ui.text.input.VisualTransformation.None, keyboard: androidx.compose.foundation.text.KeyboardOptions = androidx.compose.foundation.text.KeyboardOptions.Default, keyboardActions: androidx.compose.foundation.text.KeyboardActions = androidx.compose.foundation.text.KeyboardActions.Default) {
    BasicTextField(
        value, onChange, singleLine = singleLine, textStyle = H.body, cursorBrush = SolidColor(H.Accent),
        visualTransformation = visual, keyboardOptions = keyboard, keyboardActions = keyboardActions,
        modifier = modifier.fillMaxWidth(),
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth().heightIn(min = 36.dp).clip(RoundedCornerShape(5.dp)).background(H.InputFill).border(1.dp, H.Field, RoundedCornerShape(5.dp)).padding(horizontal = 10.dp, vertical = 8.dp)) {
                if (value.isEmpty()) Text(hint, style = H.body.copy(color = H.Hint))
                inner()
            }
        },
    )
}

enum class ButtonKind { Primary, Plain, Danger }

/** .btn / .btn.p1 / .btn.dg: the glossy pill buttons. */
@Composable
fun PillButton(text: String, kind: ButtonKind = ButtonKind.Plain, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    val shape = RoundedCornerShape(15.dp)
    val (fill, edge, ink) = when (kind) {
        ButtonKind.Primary -> Triple(H.glossy, H.OutLine, H.NavOnText)
        ButtonKind.Plain -> Triple(H.plain, H.PlainLine, H.Text)
        ButtonKind.Danger -> Triple(H.plain, H.DangerLine, H.Danger)
    }
    Box(
        modifier.clip(shape).background(fill).border(1.dp, edge, shape).clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 5.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, style = H.bold.copy(color = if (enabled) ink else ink.copy(alpha = 0.45f)), maxLines = 1) }
}

/** .card: a white card with a pale blue edge. */
@Composable
fun HearthCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(H.Surface).border(1.dp, H.CardLine, RoundedCornerShape(10.dp))
            .padding(horizontal = 13.dp, vertical = 11.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp), content = content,
    )
}

/** .sw: the Hearth switch. */
@Composable
fun HearthSwitch(on: Boolean, onChange: ((Boolean) -> Unit)?, modifier: Modifier = Modifier, offColour: Color = H.SwitchOff) {
    Box(
        modifier.size(38.dp, 22.dp).clip(RoundedCornerShape(11.dp)).background(if (on) H.Accent else offColour)
            .then(if (onChange != null) Modifier.clickable { onChange(!on) } else Modifier),
    ) {
        Box(Modifier.offset(x = if (on) 18.dp else 2.dp, y = 2.dp).size(18.dp).clip(RoundedCornerShape(9.dp)).background(H.Knob))
    }
}

/** .cb: the check box: a white tick on the accent, as on the desktop app and the web. */
@Composable
fun HearthCheck(on: Boolean, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(3.dp)
    Box(
        modifier.size(17.dp).clip(shape).background(if (on) H.CheckOn else H.InputFill).border(1.dp, if (on) H.CheckOn else H.Field, shape).drawBehind {
            if (!on) return@drawBehind
            // Drawn on an 11 x 9 grid in the middle of the box.
            val u = size.width / 17f; val x = 3f * u; val y = 4f * u
            val tick = androidx.compose.ui.graphics.Path().apply { moveTo(x + u, y + 4.5f * u); lineTo(x + 4f * u, y + 7.5f * u); lineTo(x + 10f * u, y + u) }
            drawPath(tick, Color.White, style = androidx.compose.ui.graphics.drawscope.Stroke(1.8f * u))
        },
    )
}

/** .tg: a small tag at the end of a row ("this device", "server feature"). */
@Composable
fun Tag(text: String, device: Boolean = true) {
    Text(
        text, style = H.body.copy(fontSize = 10.5.sp, lineHeight = 14.sp, color = if (device) H.TagDeviceText else H.Section),
        modifier = Modifier.clip(RoundedCornerShape(8.dp)).background(if (device) H.TagDevice else H.TagServer).padding(horizontal = 7.dp, vertical = 1.dp),
    )
}

/** .ic: the 34 dp rounded icon chip at the start of a settings or details row. */
@Composable
fun IconChip(icon: ImageVector, tint: Color = H.Accent, fill: Color = H.ChipFill) {
    Box(Modifier.size(34.dp).clip(RoundedCornerShape(10.dp)).background(fill), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = tint, modifier = Modifier.size(19.dp))
    }
}

/** .sr: a settings row: chip, bold title, the current value under it, then a tag and a trailing control. */
@Composable
fun SettingRow(
    title: String, value: String? = null, modifier: Modifier = Modifier,
    danger: Boolean = false, onClick: (() -> Unit)? = null, trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .drawBehind { drawLine(H.LineSoft, androidx.compose.ui.geometry.Offset(0f, size.height - 0.5f), androidx.compose.ui.geometry.Offset(size.width, size.height - 0.5f), 1.dp.toPx()) }
            .padding(horizontal = 16.dp, vertical = if (HearthLook.compact) 6.dp else 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = H.bold.copy(color = if (danger) H.Danger else H.Text))
            if (value != null) Text(value, style = H.small.copy(fontSize = 12.sp, lineHeight = 16.sp))
        }
        trailing?.invoke()
    }
}

/** .bd: the unread count. */
@Composable
fun CountBadge(n: Int) {
    Box(Modifier.heightIn(min = 18.dp).widthIn(min = 18.dp).clip(RoundedCornerShape(10.dp)).background(H.Badge).padding(horizontal = 5.dp), contentAlignment = Alignment.Center) {
        Text(if (n > 99) "99+" else n.toString(), style = H.body.copy(fontSize = 11.sp, lineHeight = 18.sp, fontWeight = FontWeight.SemiBold, color = H.OnBar))
    }
}

/** The yellow strip under the sky: connection trouble, waiting requests. It can always be closed. */
@Composable
fun NoticeStrip(text: String, action: String? = null, onAction: () -> Unit = {}, onClose: (() -> Unit)? = null) {
    Row(
        Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 2.dp, bottom = 4.dp).clip(RoundedCornerShape(8.dp))
            .background(H.NoticeFill).border(1.dp, H.NoticeEdge, RoundedCornerShape(8.dp)).padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        // The words and their action take the room that is left, so the close mark always sits at the far right.
        // (Two weights in one row split the room, and a fill = false share left a gap before the ×.)
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(text, style = H.body.copy(fontSize = 12.5.sp), modifier = Modifier.weight(1f, fill = false))
            if (action != null) Text(action, style = H.body.copy(fontSize = 12.5.sp, color = H.Link), modifier = Modifier.clickable(onClick = onAction))
        }
        if (onClose != null) Text("×", style = H.body.copy(fontSize = 16.sp, color = H.TextSoft), modifier = Modifier.clickable(onClick = onClose).padding(horizontal = 4.dp))
    }
}

/** A long press and a tap on the same thing. */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun Modifier.hearthClick(onClick: () -> Unit, onLongClick: (() -> Unit)? = null): Modifier =
    if (onLongClick == null) clickable(onClick = onClick) else composed {
        var origin by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
        combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .onGloballyPositioned { origin = it.positionInWindow() }
            // With a mouse (DeX, desktop windows) a right-click opens what a long press opens, as a menu at the pointer.
            .pointerInput(onLongClick) {
                awaitPointerEventScope {
                    while (true) {
                        val e = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                        if (e.type == androidx.compose.ui.input.pointer.PointerEventType.Press && e.buttons.isSecondaryPressed) {
                            MenuAnchor.set(origin + (e.changes.firstOrNull()?.position ?: androidx.compose.ui.geometry.Offset.Zero))
                            onLongClick()
                        }
                    }
                }
            }
    }

/** Where the last right-click was (window pixels), so the menu it opens appears at the pointer rather than mid-screen. */
object MenuAnchor {
    private var at: androidx.compose.ui.geometry.Offset? = null
    private var time = 0L
    fun set(p: androidx.compose.ui.geometry.Offset) { at = p; time = android.os.SystemClock.uptimeMillis() }
    /** The right-click that just opened a menu, once; null for a long press with a finger. */
    fun take(): androidx.compose.ui.geometry.Offset? = at.takeIf { android.os.SystemClock.uptimeMillis() - time < 600 }.also { at = null }
}

/**
 * A drawer that follows the finger: it slides up when it opens, moves down with a drag, closes when let go far or fast
 * enough, and springs back otherwise. [shown] goes from 1 (open) to 0 (gone), for a scrim behind it.
 */
class SheetDrag internal constructor(
    internal val offset: androidx.compose.animation.core.Animatable<Float, androidx.compose.animation.core.AnimationVector1D>,
    private val scope: kotlinx.coroutines.CoroutineScope,
    private val onDismiss: () -> Unit,
) {
    internal var height by androidx.compose.runtime.mutableFloatStateOf(0f)
    val shown: Float get() = if (height <= 0f) 1f else (1f - offset.value / height).coerceIn(0f, 1f)
    private var closing = false

    /** Slides the drawer away, then closes it. */
    fun dismiss() {
        if (closing) return
        closing = true
        scope.launch {
            offset.animateTo(if (height > 0f) height else offset.value + 2000f, androidx.compose.animation.core.tween(180))
            onDismiss()
        }
    }

    internal fun dragBy(delta: Float) { if (!closing) scope.launch { offset.snapTo((offset.value + delta).coerceAtLeast(0f)) } }

    internal fun release(velocity: Float) {
        if (closing) return
        if (offset.value > height * 0.3f || velocity > 1200f) dismiss()
        else scope.launch { offset.animateTo(0f, androidx.compose.animation.core.spring(dampingRatio = 0.8f, stiffness = 500f)) }
    }
}

@Composable
fun rememberSheetDrag(onDismiss: () -> Unit): SheetDrag {
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val latest = androidx.compose.runtime.rememberUpdatedState(onDismiss)
    // Opening is animated by the chat's drawer place (it grows the drawer up from the message box), so the drag starts at rest.
    return remember { SheetDrag(androidx.compose.animation.core.Animatable(0f), scope) { latest.value() } }
}

/** Moves with [drag]. [handle] (the whole drawer, or only its top when the rest scrolls) takes the drag. */
/**
 * The drawer gives up height as it is dragged down: its top follows the finger, its content stays pinned to the top edge and the bottom
 * is cut off by the message box it stands on.
 */
fun Modifier.sheetOffset(drag: SheetDrag): Modifier = layout { measurable, constraints ->
    val p = measurable.measure(constraints.copy(minHeight = 0))
    drag.height = p.height.toFloat()
    val shown = (p.height - drag.offset.value.toInt()).coerceIn(0, p.height)
    layout(p.width, shown) { p.placeRelative(0, 0) }
}.clipToBounds()

@Composable
fun Modifier.sheetHandle(drag: SheetDrag): Modifier = draggable(
    androidx.compose.foundation.gestures.rememberDraggableState { drag.dragBy(it) },
    androidx.compose.foundation.gestures.Orientation.Vertical,
    onDragStopped = { v -> drag.release(v) },
)

/**
 * Every bottom drawer (emoji, GIFs, stickers, attach) is the same kind: it stands on the message box, over the dimmed chat (DrawerPlace).
 * Its sheet is the message box's soft gradient with a rounded top and a hairline.
 */
fun Modifier.drawerSheet(): Modifier {
    val shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp)
    return clip(shape).background(Brush.verticalGradient(listOf(H.ComposerTop, H.ComposerBottom))).border(1.dp, H.Line, shape)
}

/** A choice among a few (sources, filters): the same pill as the bottom tabs, NavOn when picked. */
@Composable
fun HeaderTabs(tabs: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    // The page tabs inside the sky header, under the search pill (che, Dec 20; same as the desktop contact list).
    androidx.compose.foundation.layout.Row(modifier, horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(4.dp)) {
        tabs.forEachIndexed { i, t ->
            val on = i == selected
            val shape = androidx.compose.foundation.shape.RoundedCornerShape(50)
            Text(
                t, style = H.body.copy(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = if (on) H.NavOnText else H.Section), maxLines = 1,
                modifier = Modifier.clip(shape).then(if (on) Modifier.background(H.Surface).border(1.dp, H.InputLine, shape) else Modifier)
                    .hearthClick({ onSelect(i) }).padding(horizontal = 16.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
fun HearthChip(text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Text(
        text, style = H.body.copy(fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = if (selected) H.NavOnText else H.Section),
        maxLines = 1,
        modifier = modifier.clip(RoundedCornerShape(12.dp)).background(if (selected) H.NavOn else H.ChipFill.copy(alpha = 0.5f))
            .clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = 5.dp),
    )
}

/** Something is loading: a thin accent ring, the only spinner in the app. */
@Composable
fun HearthSpinner(modifier: Modifier = Modifier, size: Dp = 22.dp, color: Color = H.Accent, track: Color = H.LineSoft) {
    androidx.compose.material3.CircularProgressIndicator(modifier.size(size), color = color, trackColor = track, strokeWidth = 2.dp)
}

/** A tap target for an icon or a one-character glyph, 40 dp, with the Hearth press glow (Material's IconButton ripples). */
@Composable
fun HearthIconButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable () -> Unit) {
    Box(
        modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).clickable(enabled = enabled, onClick = onClick)
            .graphicsLayer { alpha = if (enabled) 1f else 0.4f },
        contentAlignment = Alignment.Center,
    ) {
        androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides H.Section) { content() }
    }
}

/** A loading place in a list or grid: the spinner, centred, at least [minHeight] tall. */
@Composable
fun HearthLoading(modifier: Modifier = Modifier, minHeight: Dp = 120.dp) {
    Box(modifier.fillMaxWidth().heightIn(min = minHeight), contentAlignment = Alignment.Center) { HearthSpinner() }
}

/** Something went wrong in place (a search, a pack): the reason in Danger and a Try again pill. */
@Composable
fun HearthError(message: String, onRetry: (() -> Unit)? = null, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(20.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(message, style = H.body.copy(color = H.Danger), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (onRetry != null) PillButton("Try again", onClick = onRetry)
    }
}

/** Nothing here yet, in soft words, centred. */
@Composable
fun HearthEmpty(text: String, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(vertical = 36.dp, horizontal = 20.dp), contentAlignment = Alignment.Center) {
        Text(text, style = H.body.copy(color = H.TextSoft), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
    }
}

/** A progress bar: an accent fill on the field colour, rounded, no end marker. A null [progress] slides a short fill across while the length is unknown. */
@Composable
fun HearthProgress(progress: Float?, modifier: Modifier = Modifier, track: Color = H.Sky3) {
    Box(modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(track)) {
        if (progress != null) Box(Modifier.fillMaxHeight().fillMaxWidth(progress.coerceIn(0f, 1f)).clip(RoundedCornerShape(3.dp)).background(H.Accent))
        else {
            val t by androidx.compose.animation.core.rememberInfiniteTransition(label = "busy").animateFloat(
                0f, 1f, androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(1300, easing = androidx.compose.animation.core.LinearEasing)), label = "slide",
            )
            Box(Modifier.fillMaxHeight().fillMaxWidth().drawBehind {
                val w = size.width * 0.3f
                val x = -w + (size.width + w) * t
                drawRoundRect(H.Accent, topLeft = androidx.compose.ui.geometry.Offset(x, 0f), size = androidx.compose.ui.geometry.Size(w, size.height), cornerRadius = androidx.compose.ui.geometry.CornerRadius(size.height / 2))
            })
        }
    }
}

/** A round button over a photo or video: a dark glass circle with a white glyph, the same in light and dark. */
@Composable
fun ViewerButton(onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 42.dp, content: @Composable () -> Unit) {
    Box(
        modifier.size(size).clip(androidx.compose.foundation.shape.CircleShape).background(Color.Black.copy(alpha = 0.45f))
            .border(1.dp, Color.White.copy(alpha = 0.18f), androidx.compose.foundation.shape.CircleShape).hearthClick(onClick),
        contentAlignment = Alignment.Center,
    ) {
        androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides Color.White) { content() }
    }
}

/**
 * The Hearth slider: a thin sky track, filled in accent up to the value, with a round white knob ringed in accent. Drag or tap anywhere on
 * it; [onChange] hears whole steps between [min] and [max].
 */
@Composable
fun HearthSlider(
    value: Int, onChange: (Int) -> Unit, min: Int, max: Int, modifier: Modifier = Modifier, step: Int = 1,
    /** A track painted end to end (a rainbow, grey to a colour) instead of the sky track with an accent fill. */
    track: androidx.compose.ui.graphics.Brush? = null,
) {
    val latest by androidx.compose.runtime.rememberUpdatedState(onChange)
    val knob = 9.dp
    fun at(x: Float, w: Float, padPx: Float): Int {
        val f = ((x - padPx) / (w - 2 * padPx)).coerceIn(0f, 1f)
        val raw = min + f * (max - min)
        return ((Math.round(raw / step) * step)).coerceIn(min, max)
    }
    val accent = H.Accent
    val paint = track
    val track = H.Sky3
    val line = H.Line
    androidx.compose.foundation.Canvas(
        modifier.fillMaxWidth().height(28.dp)
            .pointerInput(min, max, step) {
                val pad = knob.toPx()
                detectTapGestures { latest(at(it.x, size.width.toFloat(), pad)) }
            }
            .pointerInput(min, max, step) {
                val pad = knob.toPx()
                detectHorizontalDragGestures { change, _ -> change.consume(); latest(at(change.position.x, size.width.toFloat(), pad)) }
            },
    ) {
        val pad = knob.toPx()
        val y = size.height / 2
        val f = if (max > min) (value - min).toFloat() / (max - min) else 0f
        val x = pad + f * (size.width - 2 * pad)
        val h = 4.dp.toPx()
        val corner = androidx.compose.ui.geometry.CornerRadius(h / 2)
        if (paint != null) {
            val t = 6.dp.toPx()
            drawRoundRect(paint, topLeft = androidx.compose.ui.geometry.Offset(pad, y - t / 2), size = androidx.compose.ui.geometry.Size(size.width - 2 * pad, t), cornerRadius = androidx.compose.ui.geometry.CornerRadius(t / 2))
        } else {
            drawRoundRect(track, topLeft = androidx.compose.ui.geometry.Offset(pad, y - h / 2), size = androidx.compose.ui.geometry.Size(size.width - 2 * pad, h), cornerRadius = corner)
            drawRoundRect(accent, topLeft = androidx.compose.ui.geometry.Offset(pad, y - h / 2), size = androidx.compose.ui.geometry.Size(x - pad, h), cornerRadius = corner)
        }
        drawCircle(line, radius = pad, center = androidx.compose.ui.geometry.Offset(x, y + 1f))
        drawCircle(Color.White, radius = pad - 1f, center = androidx.compose.ui.geometry.Offset(x, y))
        drawCircle(if (paint != null) line else accent, radius = pad - 1f, center = androidx.compose.ui.geometry.Offset(x, y), style = androidx.compose.ui.graphics.drawscope.Stroke(if (paint != null) 1.5.dp.toPx() else 2.dp.toPx()))
    }
}
