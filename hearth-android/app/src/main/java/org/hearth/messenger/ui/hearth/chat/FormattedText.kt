package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.data.Formatting
import org.hearth.messenger.data.Formatting.Kind
import org.hearth.messenger.data.User
import org.hearth.messenger.ui.chat.Mentions
import org.hearth.messenger.ui.hearth.H

/** A message body ready to draw: each block's words with their styles, links that open and @names that stand out (yours more). */
@Immutable
class RichBody(val blocks: List<Pair<Formatting.Block, AnnotatedString>>)

fun richBody(text: String, members: List<User>, meId: String, mine: Boolean): RichBody =
    RichBody(Formatting.parse(text).map { it to styled(it, members, meId, mine) })

/**
 * The bodies of one chat's messages, so that something small changing in the chat (someone reads it, comes online, a message is picked) does not
 * read every message again. The same body is also the same object, which lets the bubbles that did not change stay as they are.
 */
class BodyCache {
    private val known = HashMap<Pair<String, Boolean>, RichBody>()
    private var made: List<Any?> = emptyList()
    private var members: List<User> = emptyList()
    private var meId = ""

    /** Before a round of [of]: who can be named in the chat. Forgets everything when a name or the colours changed. */
    fun begin(members: List<User>, meId: String) {
        val now = listOf(members.map { Triple(it.id, it.username, it.displayName) }, meId, H.OutText, H.Link, H.Text, H.SelBottom)
        if (now != made || known.size > 6000) { known.clear(); made = now }
        this.members = members
        this.meId = meId
    }

    fun of(text: String, mine: Boolean): RichBody = known.getOrPut(text to mine) { richBody(text, members, meId, mine) }
}

private fun styled(block: Formatting.Block, members: List<User>, meId: String, mine: Boolean): AnnotatedString = buildAnnotatedString {
    // In my own bubble the accent-tinted link colour would sit on the same tint, so links and names there take the bubble's ink.
    val linkInk = if (mine) H.OutText else H.Link
    val shade = (if (mine) H.OutText else H.Text).copy(alpha = 0.08f)
    for (s in block.spans) {
        val style = SpanStyle(
            fontWeight = if (s.bold) FontWeight.Bold else null, fontStyle = if (s.italic) FontStyle.Italic else null,
            textDecoration = if (s.strike) TextDecoration.LineThrough else null, background = if (s.code && block.kind != Kind.Code) shade else Color.Unspecified,
        )
        withStyle(style) {
            when {
                s.link != null -> withLink(
                    LinkAnnotation.Url(s.link, TextLinkStyles(SpanStyle(color = linkInk, textDecoration = if (s.strike) TextDecoration.combine(listOf(TextDecoration.Underline, TextDecoration.LineThrough)) else TextDecoration.Underline))),
                ) { if (s.code) mono(s.text) else append(s.text) }
                s.code -> mono(s.text)
                else -> for (piece in Mentions.split(s.text, members)) {
                    val person = piece.person
                    if (person == null) append(piece.text)
                    else withStyle(SpanStyle(color = linkInk, fontWeight = FontWeight.SemiBold, background = if (person.id == meId) H.SelBottom else Color.Unspecified)) { append(piece.text) }
                }
            }
        }
    }
}

/** Code in a fixed-width font. Emoji in it stay in the app's own font, which carries the bundled set. */
private fun AnnotatedString.Builder.mono(text: String) {
    var i = 0
    while (i < text.length) {
        val plain = text[i].code < 0x2000
        var e = i
        while (e < text.length && (text[e].code < 0x2000) == plain) e++
        if (plain) withStyle(SpanStyle(fontFamily = FontFamily.Monospace, fontSize = 12.sp)) { append(text, i, e) } else append(text, i, e)
        i = e
    }
}

@Composable
fun FormattedText(body: RichBody, ink: Color, modifier: Modifier = Modifier) {
    val base = H.body.copy(color = ink)
    val only = body.blocks.singleOrNull()
    if (only != null && only.first.kind == Kind.Text) { Text(only.second, style = base, modifier = modifier); return }
    Column(modifier) {
        body.blocks.forEachIndexed { i, (b, words) ->
            val top = if (i == 0) 0.dp else if (b.gap) 8.dp else if (b.kind == Kind.Heading) 6.dp else 2.dp
            Box(Modifier.padding(top = top)) {
                when (b.kind) {
                    Kind.Text -> Text(words, style = base)
                    Kind.Heading -> {
                        val size = when (b.level) { 1 -> 18.sp; 2 -> 16.5.sp; else -> 15.5.sp }
                        Text(words, style = base.copy(fontWeight = FontWeight.Bold, fontSize = size, lineHeight = size * 1.3f))
                    }
                    Kind.Item -> Row(Modifier.padding(start = 14.dp * b.level)) {
                        Text(b.marker, style = base, modifier = Modifier.widthIn(min = 10.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(words, style = base, modifier = Modifier.weight(1f, fill = false))
                    }
                    Kind.Quote -> Text(
                        words, style = base,
                        modifier = Modifier.drawBehind { drawLine(H.ReplyBar, Offset(1.5.dp.toPx(), 0f), Offset(1.5.dp.toPx(), size.height), 3.dp.toPx()) }.padding(start = 11.dp),
                    )
                    Kind.Code -> Text(
                        words, style = base.copy(lineHeight = 17.sp),
                        modifier = Modifier.clip(RoundedCornerShape(7.dp)).background(ink.copy(alpha = 0.08f)).padding(horizontal = 9.dp, vertical = 7.dp),
                    )
                    Kind.Rule -> Box(Modifier.padding(vertical = 5.dp).fillMaxWidth().height(1.dp).background(ink.copy(alpha = 0.25f)))
                }
            }
        }
    }
}
