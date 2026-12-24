package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.*

@Immutable
data class MessageAction(val label: String, val danger: Boolean = false)

/**
 * Multi-select title bar plus the reaction bar and action menu over the chosen message. [behind] is the transcript
 * (the chosen bubble drawn with selected = true). Tapping outside the menus calls [onDismiss].
 */
@Composable
fun MessageActionsView(
    selectedCount: Int, reactions: List<String>, actions: List<MessageAction>,
    onClose: () -> Unit, onBarWord: (String) -> Unit, onReact: (String) -> Unit, onMore: () -> Unit, onAction: (MessageAction) -> Unit,
    modifier: Modifier = Modifier, menuTop: androidx.compose.ui.unit.Dp = 210.dp,
    barWords: List<String> = listOf("Reply", "Forward", "Delete"),
    anchor: BubbleAnchor? = null,
    behind: @Composable () -> Unit,
) {
    // The cutout and side bars in landscape (either way round): words and menus keep clear of them, backgrounds still run edge to edge.
    val (s0, s1) = sideEdges()
    Column(modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().background(H.bar).statusBarsPadding().padding(start = 16.dp + s0, end = 16.dp + s1, top = 14.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("✕", style = H.body.copy(color = Color.White), modifier = Modifier.clickable(onClick = onClose))
            Text("$selectedCount selected", style = H.title.copy(fontSize = 17.sp), modifier = Modifier.weight(1f))
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                barWords.forEachIndexed { i, w ->
                    if (i > 0) Text("·", style = H.body.copy(fontSize = 13.sp, color = Color.White))
                    BarWord(w) { onBarWord(w) }
                }
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth().background(H.Wall)) {
            behind()
            val menus: @Composable () -> Unit = { Column(
                Modifier.verticalScroll(androidx.compose.foundation.rememberScrollState()).padding(bottom = if (anchor == null) 12.dp else 0.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (reactions.isNotEmpty()) Row(
                    Modifier.fillMaxWidth().menuBox(26.dp).padding(horizontal = 6.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceAround, verticalAlignment = Alignment.CenterVertically,
                ) {
                    reactions.forEach { e -> Text(e, style = H.body.copy(fontSize = 17.sp), modifier = Modifier.clickable { onReact(e) }) }
                    Text("＋ more", style = H.body.copy(fontSize = 15.sp), modifier = Modifier.clickable(onClick = onMore))
                }
                // A short window (a phone on its side) lays the actions out two to a row, so the whole menu fits.
                val short = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp < 480
                val rows = if (short) actions.chunked(2) else actions.map { listOf(it) }
                if (actions.isNotEmpty()) Column(Modifier.fillMaxWidth().menuBox(10.dp)) {
                    rows.forEachIndexed { i, row ->
                        Row(Modifier.fillMaxWidth().then(if (i < rows.lastIndex) Modifier.drawBehind { drawLine(H.LineMenu, Offset(0f, size.height - 0.5f), Offset(size.width, size.height - 0.5f), 1.dp.toPx()) } else Modifier)) {
                            row.forEach { a ->
                                Text(
                                    a.label, style = H.body.copy(fontSize = 15.sp, lineHeight = 20.sp, color = if (a.danger) H.Danger else H.Text),
                                    modifier = Modifier.weight(1f).clickable { onAction(a) }.padding(horizontal = 16.dp, vertical = if (short) 9.dp else 11.dp),
                                )
                            }
                            if (row.size == 1 && short) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            } }
            // The gap around the menus is a plain layout, so a tap there still reaches the transcript behind.
            if (reactions.isNotEmpty() || actions.isNotEmpty()) {
                if (anchor != null) NearBubble(anchor, s0, s1, menus)
                else Box(Modifier.padding(top = (menuTop - 51.dp).coerceAtLeast(0.dp), start = 28.dp + s0, end = 28.dp + s1)) { menus() }
            }
        }
    }
}

/** Where the chosen bubble is, measured from the top of the area under the selection bar, and on which side it sits. */
@Immutable
data class BubbleAnchor(val top: androidx.compose.ui.unit.Dp, val bottom: androidx.compose.ui.unit.Dp, val mine: Boolean)

/**
 * The menus next to the chosen bubble: under it when they fit, else over it, else as near as the screen allows. Always fully on screen.
 * A plain layout with no pointer input, so a tap beside the menus still reaches the transcript behind.
 */
@Composable
private fun NearBubble(anchor: BubbleAnchor, startEdge: androidx.compose.ui.unit.Dp, endEdge: androidx.compose.ui.unit.Dp, content: @Composable () -> Unit) {
    androidx.compose.ui.layout.Layout(content, Modifier.fillMaxSize()) { measurables, c ->
        val gap = 8.dp.roundToPx()
        // Start and end in layout terms; Layout places in left-to-right pixels, so swap them for a right-to-left language.
        val rtl = layoutDirection == androidx.compose.ui.unit.LayoutDirection.Rtl
        val left = 16.dp.roundToPx() + (if (rtl) endEdge else startEdge).roundToPx()
        val right = 16.dp.roundToPx() + (if (rtl) startEdge else endEdge).roundToPx()
        val h = c.maxHeight
        val w = (c.maxWidth - left - right).coerceAtMost(360.dp.roundToPx()).coerceAtLeast(0)
        val p = measurables.first().measure(androidx.compose.ui.unit.Constraints(maxWidth = w, maxHeight = (h - 2 * gap).coerceAtLeast(0)))
        val top = anchor.top.roundToPx()
        val bottom = anchor.bottom.roundToPx()
        // A wide, short window (a phone on its side): when the menus fit neither under nor over the bubble,
        // put them beside it on the other half of the screen, so the message stays in view.
        val fitsAbove = top - gap - p.height >= gap
        val fitsBelow = bottom + gap + p.height <= h - gap
        if (!fitsAbove && !fitsBelow && c.maxWidth >= w + left + right + 240.dp.roundToPx()) {
            val y = (top).coerceAtMost(h - gap - p.height).coerceAtLeast(gap)
            val x = if (anchor.mine != rtl) left else c.maxWidth - right - p.width
            return@Layout layout(c.maxWidth, h) { p.place(x, y) }
        }
        val y = when {
            bottom + gap + p.height <= h - gap -> bottom + gap
            top - gap - p.height >= gap -> top - gap - p.height
            // Fits neither side: as close under the bubble as the bottom edge allows.
            else -> (h - gap - p.height).coerceAtMost(bottom + gap).coerceAtLeast(gap)
        }
        val x = if (anchor.mine != rtl) c.maxWidth - right - p.width else left
        layout(c.maxWidth, h) { p.place(x, y) }
    }
}

/** .menu: white, 1 px #9bb7c7 edge, soft drop shadow. */
private fun Modifier.menuBox(radius: androidx.compose.ui.unit.Dp): Modifier {
    val s = RoundedCornerShape(radius)
    return shadow(8.dp, s).clip(s).background(H.Surface).border(1.dp, H.MenuLine, s)
}
