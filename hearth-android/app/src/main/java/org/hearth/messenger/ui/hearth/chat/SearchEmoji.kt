package org.hearth.messenger.ui.hearth.chat

import androidx.compose.animation.core.tween
import androidx.compose.animation.togetherWith
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.AnimatedContent
import org.hearth.messenger.ui.hearth.sideEdges

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.*
import org.hearth.messenger.ui.hearth.home.Picture

@Immutable
data class ChatHit(val id: String, val title: String, val line: String, val picture: Picture, val online: Boolean)

@Immutable
data class MessageHit(val id: String, val title: String, val text: String, val day: String)

/** Search results: the query sits in the title bar; CHATS then MESSAGES with the matched word highlighted. */
@Composable
fun SearchResultsView(
    query: String, onQuery: (String) -> Unit, chats: List<ChatHit>, messages: List<MessageHit>,
    onBack: () -> Unit, onChat: (ChatHit) -> Unit, onMessage: (MessageHit) -> Unit, modifier: Modifier = Modifier,
) {
    Column(modifier.background(H.Surface)) {
        Row(
            Modifier.fillMaxWidth().background(H.bar).statusBarsPadding().padding(start = 16.dp + sideEdges().first, end = 16.dp + sideEdges().second, top = 14.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("‹", style = H.body.copy(fontSize = 22.sp, color = Color.White), modifier = Modifier.clickable(onClick = onBack))
            BasicTextField(
                query, onQuery, singleLine = true, textStyle = H.body.copy(fontSize = 13.sp, color = H.FieldText), cursorBrush = SolidColor(H.Accent),
                modifier = Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).background(H.InputFill).padding(horizontal = 12.dp, vertical = 6.dp),
            )
        }
        Column(Modifier.padding(start = sideEdges().first, end = sideEdges().second)) {
        if (chats.isNotEmpty()) {
            CapsTitle("Chats")
            chats.forEach { c -> PersonRow(c.title, c.line, c.picture, c.online, tileSize = 48.dp, onClick = { onChat(c) }) }
        }
        if (messages.isNotEmpty()) {
            CapsTitle("Messages")
            messages.forEach { m ->
                Row(
                    Modifier.fillMaxWidth().clickable { onMessage(m) }.padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(m.title, style = H.bold, maxLines = 1)
                        Text(highlight(m.text, query), style = H.small.copy(color = H.TextSoft), maxLines = 1)
                    }
                    Text(m.day, style = H.body.copy(fontSize = 11.sp, color = H.TextFaint))
                }
            }
        }
        }
    }
}

private fun highlight(text: String, q: String) = buildAnnotatedString {
    val i = if (q.isEmpty()) -1 else text.indexOf(q, ignoreCase = true)
    if (i < 0) append(text) else {
        append(text.substring(0, i))
        withStyle(SpanStyle(background = Color(0xFFFFE27A), fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold)) { append(text.substring(i, i + q.length)) }
        append(text.substring(i + q.length))
    }
}

/** The emoji / stickers / GIFs panel at the bottom: tabs with an underline on the active one, a search field, a grid of [items]. */
@Composable
fun EmojiPanel(
    tabs: List<String>, selectedTab: Int, onTab: (Int) -> Unit, search: String, onSearch: (String) -> Unit,
    items: List<String>, onPick: (String) -> Unit, modifier: Modifier = Modifier, searchHint: String = "Search emoji",
    body: (@Composable () -> Unit)? = null,
    /** The body for each tab (null = the emoji grid), so a tab sliding out keeps showing its own content. */
    bodyFor: ((Int) -> (@Composable () -> Unit)?)? = null,
    /** The Unicode emoji groups (recents first), shown with a category strip while nothing is searched. */
    sections: List<EmojiSection>? = null,
    /** The section the grid opens at. */
    startSection: Int = 0,
    /** Takes the drag that moves the drawer (its grabber and tab row); the grid below keeps its own scrolling. */
    handle: Modifier? = null,
) {
    val shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp)
    Column(
        modifier.fillMaxWidth().drawerSheet()
            .padding(start = 16.dp + sideEdges().first, end = 16.dp + sideEdges().second, top = 14.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(Modifier.fillMaxWidth().then(handle ?: Modifier), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (handle != null) Box(Modifier.align(Alignment.CenterHorizontally).size(40.dp, 4.dp).clip(RoundedCornerShape(2.dp)).background(H.SwitchOff))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            tabs.forEachIndexed { i, t ->
                Text(
                    t, style = H.bold.copy(color = H.Section),
                    modifier = Modifier.clickable { onTab(i) }.then(
                        if (i == selectedTab) Modifier.drawBehind { drawLine(H.Accent, Offset(0f, size.height), Offset(size.width, size.height), 2.dp.toPx()) } else Modifier,
                    ),
                )
            }
        }
        }
        // Switching tabs slides the new one in from the side it sits on and fades the old one out, instead of a hard cut.
        AnimatedContent(
            targetState = selectedTab, modifier = Modifier.weight(1f).fillMaxWidth(), label = "drawer tab",
            transitionSpec = {
                val dir = if (targetState > initialState) 1 else -1
                (slideInHorizontally(tween(240)) { dir * it / 6 } + fadeIn(tween(200, delayMillis = 40))) togetherWith
                    (slideOutHorizontally(tween(200)) { -dir * it / 6 } + fadeOut(tween(120)))
            },
        ) { t ->
            val tabBody = if (bodyFor != null) bodyFor(t) else if (t == selectedTab) body else null
            if (tabBody != null) Box(Modifier.fillMaxSize()) { tabBody() }
            else Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SearchPill(search, onSearch, searchHint)
                val emojiStyle = H.body.copy(fontSize = 24.sp, lineHeight = 28.sp, textAlign = TextAlign.Center)
                val cell: @Composable (String) -> Unit = { e ->
                    Box(Modifier.aspectRatio(1f).clickable { onPick(e) }, contentAlignment = Alignment.Center) {
                        Text(e, style = emojiStyle)
                    }
                }
                val shown = sections?.filter { it.items.isNotEmpty() }
                if (search.isNotEmpty() || shown.isNullOrEmpty()) {
                    LazyVerticalGrid(GridCells.Adaptive(34.dp), Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        items(items, key = { it }, contentType = { 1 }) { cell(it) }
                    }
                    return@Column
                }
                // Where each section's header sits in the grid, so a tap on the strip scrolls there.
                val starts = remember(shown) { var i = 0; shown.map { sec -> i.also { i += 1 + sec.items.size } } }
                val grid = androidx.compose.foundation.lazy.grid.rememberLazyGridState(starts.getOrElse(startSection) { 0 })
                val scope = rememberCoroutineScope()
                val at by remember(starts) { derivedStateOf { starts.indexOfLast { it <= grid.firstVisibleItemIndex }.coerceAtLeast(0) } }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    shown.forEachIndexed { i, sec ->
                        Box(
                            Modifier.size(34.dp).clip(RoundedCornerShape(10.dp)).then(if (i == at) Modifier.background(H.Sky3) else Modifier)
                                .clickable { scope.launch { grid.scrollToItem(starts[i]) } },
                            contentAlignment = Alignment.Center,
                        ) { Text(sec.icon, style = H.body.copy(fontSize = 19.sp, lineHeight = 22.sp)) }
                    }
                }
                LazyVerticalGrid(GridCells.Adaptive(34.dp), Modifier.weight(1f), state = grid, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    shown.forEach { sec ->
                        item(key = "h:" + sec.name, contentType = 0, span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                            Text(sec.name, style = H.bold.copy(fontSize = 13.sp, color = H.Section), modifier = Modifier.padding(top = 6.dp))
                        }
                        items(sec.items, key = { sec.name + it }, contentType = { 1 }) { cell(it) }
                    }
                }
            }
        }
    }
}

/** One emoji group: its name as Unicode gives it, the emoji on its strip button, and its emoji in Unicode order. */
@Immutable
data class EmojiSection(val name: String, val icon: String, val items: List<String>)
