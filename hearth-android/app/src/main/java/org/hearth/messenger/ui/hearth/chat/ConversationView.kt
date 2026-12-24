package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Vibration
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.SentimentSatisfied
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.hearthClick
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.hearth.sky
import org.hearth.messenger.ui.hearth.wall

/** The conversation header's facts: who, how they are, and the one line about the chat. */
@Immutable
data class ChatHead(
    val title: String, val statusWord: String?, val online: Boolean, val picture: Picture,
    val encrypted: Boolean, val line: String?, val canCall: Boolean, val showNudge: Boolean,
)

@Immutable
data class Chip(val emoji: String, val count: Int, val mine: Boolean)

/** One line of the transcript. A message, a nudge or other system line, or a day/"last received" note. */
@Immutable
sealed interface Line {
    val key: String
    data class Msg(
        override val key: String, val mine: Boolean, val who: String?, val text: String, val time: String,
        val ticks: String = "", val edited: Boolean = false, val forwarded: Boolean = false, val pinned: Boolean = false,
        val quote: String? = null, val chips: List<Chip> = emptyList(), val selected: Boolean = false, val deleted: Boolean = false,
        /** The words with links and @names marked, when the screen has them; [text] otherwise. */
        val rich: RichBody? = null,
        /** Only a sticker: drawn on the wall with no bubble, as stickers are everywhere. */
        val bare: Boolean = false,
    ) : Line
    data class System(override val key: String, val text: String) : Line
    data class Note(override val key: String, val text: String) : Line
}

/** The tall sky header: back, large framed tile, name with status, the encryption or members line, and Nudge · Call as words. */
@Composable
fun ConversationHeader(head: ChatHead, onBack: (() -> Unit)?, onDetails: () -> Unit, onNudge: () -> Unit, onCall: () -> Unit, onMore: (() -> Unit)? = null) {
    Box(Modifier.fillMaxWidth().sky().statusBarsPadding().height(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 76.dp else 118.dp)) {
        if (onBack != null) Box(Modifier.size(width = 28.dp, height = 44.dp).clickable(onClick = onBack), contentAlignment = Alignment.Center) {
            Text("‹", style = H.body.copy(fontSize = 26.sp, lineHeight = 26.sp, color = H.Section))
        }
        // Only the picture and the name open the details. The whole header used to, and Nudge and Call sit on top of it as
        // small words, so a tap a little off a word landed on the header and opened the details instead.
        Row(
            Modifier.fillMaxSize().padding(start = 28.dp, end = 14.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) { Row(
            Modifier.weight(1f, fill = false).clickable(onClick = onDetails),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            FramedTile(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 46.dp else 76.dp, head.online) { PictureFill(head.picture) }
            Column(Modifier.weight(1f, fill = false)) {
                Row(verticalAlignment = Alignment.Bottom) {
                    Text(head.title, style = H.name.copy(color = H.Caption), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    if (head.statusWord != null) Text(" (${head.statusWord})", style = H.body.copy(fontSize = 12.sp, lineHeight = 22.sp, color = H.Caption))
                }
                if (head.encrypted || head.line != null) Row(verticalAlignment = Alignment.CenterVertically) {
                    if (head.encrypted) Icon(Icons.Filled.Lock, null, tint = H.Section, modifier = Modifier.size(12.dp).padding(end = 2.dp))
                    Text(
                        if (head.encrypted) "End-to-end encrypted" else head.line ?: "",
                        style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp, color = H.Section), maxLines = 2, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        } }
        Row(Modifier.align(Alignment.TopEnd).padding(top = 4.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            val words = buildList {
                if (head.showNudge) add("Nudge" to onNudge)
                if (head.canCall) add("Call" to onCall)
                if (onMore != null) add("More" to onMore)
            }
            words.forEachIndexed { i, (w, act) ->
                if (i > 0) Text("·", style = H.body.copy(fontSize = 12.sp, color = H.Section))
                HeaderWord(w, 12.sp, act)
            }
        }
    }
}

/** A word button in a header (Nudge, Call, More): the word stays small, the place to tap is finger-sized (44 dp tall). */
@Composable
fun HeaderWord(word: String, size: androidx.compose.ui.unit.TextUnit, onClick: () -> Unit) {
    Box(Modifier.heightIn(min = 44.dp).widthIn(min = 44.dp).clickable(onClick = onClick).padding(horizontal = 8.dp), contentAlignment = Alignment.Center) {
        Text(word, style = H.body.copy(fontSize = size, color = H.Section))
    }
}

/** .who: "mira says:" above a run. */
@Composable
private fun Who(text: String, mine: Boolean, busy: Boolean = false) {
    Box(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 4.dp), contentAlignment = if (mine) Alignment.CenterEnd else Alignment.CenterStart) {
        Text(text, style = H.tiny, modifier = Modifier.onWall(busy))
    }
}

/** Words that sit straight on the wallpaper get a soft plate of the page colour when the wallpaper is a photo or dimmed, so they stay readable. */
fun Modifier.onWall(busy: Boolean): Modifier =
    if (!busy) this else clip(RoundedCornerShape(8.dp)).background(H.Surface.copy(alpha = 0.86f)).padding(horizontal = 7.dp, vertical = 1.dp)

/** .bi / .bo: the bubbles. Incoming white with a pale edge, mine the glossy blue; the small corner is the tail. */
@Composable
fun Bubble(
    m: Line.Msg, onClick: () -> Unit, onLongClick: () -> Unit, onChip: (Chip) -> Unit,
    attachment: (@Composable () -> Unit)? = null,
) {
    val shape = if (m.mine) RoundedCornerShape(18.dp, 18.dp, 5.dp, 18.dp) else RoundedCornerShape(18.dp, 18.dp, 18.dp, 5.dp)
    Box(Modifier.fillMaxWidth(), contentAlignment = if (m.mine) Alignment.CenterEnd else Alignment.CenterStart) {
        var b = Modifier.widthIn(max = 300.dp).clip(shape)
        b = if (m.bare) b else if (m.mine) b.background(H.out).border(1.dp, H.OutLine, shape) else b.background(H.BubbleIn).border(1.dp, H.InLine, shape)
        if (m.selected) b = b.border(3.dp, Color(0xFFFFE27A), shape)
        Column(b.hearthClick(onClick, onLongClick).padding(horizontal = if (m.bare) 4.dp else if (org.hearth.messenger.ui.hearth.HearthLook.compact) 11.dp else 13.dp, vertical = if (m.bare) 4.dp else if (org.hearth.messenger.ui.hearth.HearthLook.compact) 5.dp else 8.dp)) {
            if (m.forwarded) Text("Forwarded", style = H.tiny.copy(fontSize = 11.sp, color = if (m.mine) H.OutText.copy(alpha = 0.7f) else H.TextSoft))
            if (m.quote != null) Text(
                m.quote, style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp, color = if (m.mine) H.OutText.copy(alpha = 0.8f) else H.ReplyText),
                maxLines = 2, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(bottom = 3.dp).drawBehind { drawLine(H.ReplyBar, Offset(1.5.dp.toPx(), 0f), Offset(1.5.dp.toPx(), size.height), 3.dp.toPx()) }.padding(start = 10.dp),
            )
            val ink = if (m.bare) H.TextSoft else if (m.mine) H.OutText else H.Text
            if (m.deleted) Text("This message was deleted.", style = H.body.copy(color = ink.copy(alpha = 0.6f), fontWeight = FontWeight.Normal))
            else Row(verticalAlignment = Alignment.Bottom) {
                if (m.rich != null) FormattedText(m.rich, ink, Modifier.weight(1f, fill = false))
                else if (m.text.isNotEmpty()) Text(m.text, style = H.body.copy(color = ink), modifier = Modifier.weight(1f, fill = false))
                m.chips.forEach { c ->
                    Text(
                        if (c.count > 1) "${c.emoji} ${c.count}" else c.emoji,
                        style = H.body.copy(fontSize = 11.sp, lineHeight = 16.sp, color = H.Section),
                        modifier = Modifier.padding(start = 4.dp).clip(RoundedCornerShape(9.dp))
                            .background(if (c.mine) H.SelBottom else H.Wall).border(1.dp, H.InLine, RoundedCornerShape(9.dp))
                            .clickable { onChip(c) }.padding(horizontal = 6.dp),
                    )
                }
            }
            if (attachment != null) Box(Modifier.padding(top = if (m.bare) 0.dp else 5.dp)) { attachment() }
            if (m.mine || m.pinned || m.edited) Row(Modifier.align(Alignment.End), verticalAlignment = Alignment.CenterVertically) {
                if (m.pinned) Icon(Icons.Filled.PushPin, "Pinned", tint = ink.copy(alpha = 0.7f), modifier = Modifier.size(11.dp))
                val words = listOfNotNull(if (m.edited) "edited" else null, if (m.mine) m.time else null).joinToString(" ")
                if (words.isNotEmpty()) Text(words, style = H.body.copy(fontSize = 10.5.sp, lineHeight = 14.sp, color = ink.copy(alpha = 0.7f)))
                if (m.ticks.isNotEmpty()) TickMark(m.ticks.length > 1, ink.copy(alpha = 0.7f), Modifier.padding(start = 3.dp))
            }
        }
    }
}

/** .sysl: a nudge or other event, centred on a rule. */
@Composable
fun SystemLine(text: String, busy: Boolean = false) {
    if (busy) Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.Center) {
        Text(text, style = H.body.copy(fontSize = 12.sp, color = H.Typing), textAlign = TextAlign.Center, modifier = Modifier.padding(horizontal = 30.dp).onWall(true))
    } else Text(
        text, style = H.body.copy(fontSize = 12.sp, color = H.Typing), textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 30.dp).padding(top = 4.dp)
            .drawBehind { drawLine(H.SysLine, Offset(0f, 0f), Offset(size.width, 0f), 1.dp.toPx()) }.padding(top = 6.dp),
    )
}

/**
 * The transcript on the wall. [lines] run oldest first. The list itself is drawn newest first from the bottom (reverseLayout, like the old
 * ChatScreen), so item 0 of [state] is the newest line and the bottom stays put when the keyboard opens, the window turns or a picture loads.
 */
@Composable
fun Transcript(
    lines: List<Line>, typing: String?, state: LazyListState = rememberLazyListState(), modifier: Modifier = Modifier,
    onTap: (Line.Msg) -> Unit = {}, onHold: (Line.Msg) -> Unit = {}, onChip: (Line.Msg, Chip) -> Unit = { _, _ -> },
    attachmentFor: (Line.Msg) -> (@Composable () -> Unit)? = { null },
    wall: Modifier = Modifier.wall(),
    busyWall: Boolean = false,
) {
    val (s0, s1) = org.hearth.messenger.ui.hearth.sideEdges()
    Column(modifier.fillMaxSize().then(wall)) {
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth(), state = state, reverseLayout = true,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(start = 12.dp + s0, end = 12.dp + s1, top = 10.dp, bottom = 10.dp),
            verticalArrangement = Arrangement.spacedBy(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 3.dp else 6.dp),
        ) {
            items(lines.asReversed(), key = { it.key }) { l ->
                when (l) {
                    is Line.Msg -> Column(verticalArrangement = Arrangement.spacedBy(if (org.hearth.messenger.ui.hearth.HearthLook.compact) 2.dp else 6.dp)) {
                        if (l.who != null) Who(l.who, l.mine, busyWall)
                        Bubble(l, { onTap(l) }, { onHold(l) }, { onChip(l, it) }, attachmentFor(l))
                    }
                    is Line.System -> SystemLine(l.text, busyWall)
                    is Line.Note -> Text(l.text, style = H.body.copy(fontSize = 11.sp, color = H.TextFaint), modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp).onWall(busyWall))
                }
            }
        }
        if (typing != null) Text(typing, style = H.body.copy(fontSize = 12.5.sp, color = H.Typing), modifier = Modifier.padding(start = 12.dp + s0, end = 12.dp + s1, bottom = 6.dp).onWall(busyWall))
    }
}

/** .comp: the pill message box on top, the word toolbar under it, the glossy Send pill at the end. */
@Composable
fun Composer(
    text: String, onText: (String) -> Unit, onSend: () -> Unit, onEmoji: () -> Unit, onSticker: () -> Unit, onAttach: () -> Unit, onMic: () -> Unit,
    replying: String? = null, onCancelReply: () -> Unit = {}, enabled: Boolean = true, hint: String = "Message",
    field: (@Composable (Modifier) -> Unit)? = null, replyLabel: String = "Replying to", bottomInset: Boolean = true,
    drawerOpen: Boolean = false, onNudge: (() -> Unit)? = null,
) {
    Column(
        Modifier.fillMaxWidth().background(H.composer).drawBehind { drawLine(H.Line, Offset(0f, 0f), Offset(size.width, 0f), 1.dp.toPx()) }
            .then(if (bottomInset) Modifier.navigationBarsPadding() else Modifier).padding(start = 10.dp, end = 10.dp, top = 8.dp, bottom = 10.dp),
        verticalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        if (replying != null) Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "$replyLabel $replying", style = H.body.copy(fontSize = 12.sp, color = H.ReplyText), maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).drawBehind { drawLine(H.ReplyBar, Offset(1.5.dp.toPx(), 0f), Offset(1.5.dp.toPx(), size.height), 3.dp.toPx()) }.padding(start = 10.dp),
            )
            Text("×", style = H.body.copy(fontSize = 16.sp, color = H.TextSoft), modifier = Modifier.clickable(onClick = onCancelReply).padding(horizontal = 6.dp))
        }
        MessageBar(text, onText, onSend, onEmoji, onAttach, onMic, hint, field, enabled, drawerOpen, onNudge = onNudge)
    }
}

/**
 * The message box (che's pick, Dec 20): emoji on the left and the paperclip on the right inside the box, and a round
 * button beside it that records a voice note while the box is empty and sends once something is typed.
 * The buttons sit at the bottom, so a box that grows with a long message keeps them in place.
 */
@Composable
fun MessageBar(
    text: String, onText: (String) -> Unit, onSend: () -> Unit, onEmoji: () -> Unit, onAttach: () -> Unit, onMic: () -> Unit,
    hint: String = "Message", field: (@Composable (Modifier) -> Unit)? = null, enabled: Boolean = true, drawerOpen: Boolean = false,
    short: Boolean = false, modifier: Modifier = Modifier, onNudge: (() -> Unit)? = null,
) {
    val tall = if (short) 46.dp else 54.dp
    val button = if (short) 38.dp else 46.dp
    val typed = text.isNotBlank()
    val shape = RoundedCornerShape(27.dp, 27.dp, 27.dp, 8.dp)
    Row(
        modifier.fillMaxWidth().heightIn(min = tall).clip(shape).background(H.InputFill).border(1.dp, H.InputLine, shape).padding(horizontal = 2.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        val iconBox = Modifier.size(42.dp, tall - 2.dp)
        Box(iconBox.clickable(onClick = onEmoji), contentAlignment = Alignment.Center) {
            Icon(
                if (drawerOpen) Icons.Filled.Keyboard else Icons.Outlined.SentimentSatisfied, if (drawerOpen) "Keyboard" else "Emoji, GIFs and stickers",
                tint = H.Section, modifier = Modifier.size(22.dp),
            )
        }
        Box(Modifier.weight(1f).heightIn(min = tall - 2.dp), contentAlignment = Alignment.CenterStart) {
            if (field != null) field(Modifier.fillMaxWidth()) else BasicTextField(
                text, onText, enabled = enabled, textStyle = H.body, cursorBrush = SolidColor(H.Accent), maxLines = if (short) 3 else 6,
                modifier = Modifier.fillMaxWidth(),
                decorationBox = { inner ->
                    Box(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = if (short) 8.dp else 10.dp)) {
                        if (text.isEmpty()) Text(hint, style = H.body.copy(color = H.Hint))
                        inner()
                    }
                },
            )
        }
        Box(iconBox.clickable(onClick = onAttach), contentAlignment = Alignment.Center) {
            Icon(Icons.Filled.AttachFile, "Attach", tint = H.Section, modifier = Modifier.size(22.dp).graphicsLayer { rotationZ = 45f })
        }
        // Nudge (che's pick, Dec 20): beside the mic while the box is empty, gone as soon as something is typed so a tap meant
        // for Send can't land on it, and greyed for 3 s after each nudge.
        if (onNudge != null && !typed) NudgeButton(onNudge, enabled, tall - 2.dp, if (short) 32.dp else 36.dp)
        // The round send/mic button inside the box; its tap area is the box's full height.
        Box(Modifier.size(button + 4.dp, tall - 2.dp).clickable(enabled = enabled) { if (typed) onSend() else onMic() }, contentAlignment = Alignment.Center) {
            Box(Modifier.size(button).clip(CircleShape).background(H.glossy).border(1.dp, H.OutLine, CircleShape), contentAlignment = Alignment.Center) {
                Icon(
                    if (typed) Icons.AutoMirrored.Filled.Send else Icons.Filled.Mic, if (typed) "Send" else "Record a voice note",
                    tint = H.NavOnText, modifier = Modifier.size(22.dp),
                )
            }
        }
    }
}

/** The round nudge button beside the mic: one tap nudges, then it rests greyed for 3 s. */
@Composable
private fun NudgeButton(onNudge: () -> Unit, enabled: Boolean, tall: androidx.compose.ui.unit.Dp, size: androidx.compose.ui.unit.Dp) {
    var resting by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    androidx.compose.runtime.LaunchedEffect(resting) { if (resting) { kotlinx.coroutines.delay(3000); resting = false } }
    Box(
        Modifier.size(size + 6.dp, tall).clickable(enabled = enabled && !resting) { resting = true; onNudge() },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(size).graphicsLayer { alpha = if (resting) 0.4f else 1f }.clip(CircleShape).background(H.Surface).border(1.dp, H.InputLine, CircleShape),
            contentAlignment = Alignment.Center,
        ) { Icon(org.hearth.messenger.ui.hearth.NudgeIcon, "Nudge", tint = H.Section, modifier = Modifier.size(22.dp * org.hearth.messenger.ui.hearth.NUDGE_SCALE)) }
    }
}

/** ✓ sent, ✓✓ read: one drawn glyph, 13 dp, the same Material/MDI shapes the desktop app draws, so the two ticks sit tight on every client (che, Dec 20). */
private val TickPath = androidx.compose.ui.graphics.vector.PathParser().parsePathString("M9,16.17L4.83,12L3.41,13.41L9,19L21,7L19.59,5.59L9,16.17Z").toPath()
private val DoubleTickPath = androidx.compose.ui.graphics.vector.PathParser().parsePathString(
    "M18,7L16.59,5.59L10.25,11.93L11.66,13.34L18,7M22.24,5.59L11.66,16.17L7.48,12L6.07,13.41L11.66,19L23.66,7L22.24,5.59M0.41,13.41L6,19L7.41,17.59L1.83,12L0.41,13.41Z",
).toPath()

@Composable
fun TickMark(double: Boolean, color: androidx.compose.ui.graphics.Color, modifier: Modifier = Modifier) {
    androidx.compose.foundation.Canvas(modifier.size(13.dp)) {
        val k = size.width / 24f
        scale(k, k, pivot = androidx.compose.ui.geometry.Offset.Zero) { drawPath(if (double) DoubleTickPath else TickPath, color) }
    }
}
