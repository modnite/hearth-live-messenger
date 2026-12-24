package org.hearth.messenger.ui.chat

import android.widget.Toast
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.unit.sp
import org.hearth.messenger.data.SignalPack
import org.hearth.messenger.ui.hearth.sideEdges
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import coil.compose.AsyncImage
import org.hearth.messenger.data.StickerPack
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.NoticeStrip
import org.hearth.messenger.ui.hearth.SearchPill
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.sky

/**
 * Sticker packs, all in one list (che, Dec 19): your packs (Hearth's and the Signal packs you follow, together), more of Hearth's,
 * then Signal's public packs to search. A settings page like the others: blue bar, one scrolling body that reaches the bottom.
 */
@Composable
fun StickerStore(onClose: () -> Unit) {
    val context = LocalContext.current
    val app = context.hearth
    val sync = app.serverStickers
    LaunchedEffect(Unit) { sync.start() }
    val state by sync.state.collectAsState()
    val supported by sync.supported.collectAsState()
    val catalogue by produceState<Result<List<StickerPack>>?>(null) { value = runCatching { app.repo.api.stickerPacks() } }
    var preview by remember { mutableStateOf<StickerPack?>(null) }
    var query by remember { mutableStateOf("") }
    val (start, end) = sideEdges()
    Column(Modifier.fillMaxSize().background(H.Surface)) {
        Box(Modifier.fillMaxWidth().background(H.bar)) { TitleBar("Sticker packs", onClose, Modifier.padding(start = start, end = end)) }
        val installed = state?.packs.orEmpty()
        val signal = state?.signalPacks.orEmpty()
        val q = query.trim()
        val others = catalogue?.getOrNull().orEmpty().filter { c -> installed.none { it.id == c.id } && (q.isEmpty() || c.title.contains(q, ignoreCase = true)) }
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth().padding(start = start, end = end).imePadding(),
            contentPadding = WindowInsets.navigationBars.asPaddingValues().let { PaddingValues(bottom = it.calculateBottomPadding() + 24.dp) },
        ) {
            if (!supported) item { NoticeStrip("This server doesn't keep sticker packs yet.", onClose = null) }
            if (installed.isNotEmpty() || signal.isNotEmpty()) item { Caps("Your packs") }
            items(installed.size, key = { "i" + installed[it].id }) { i ->
                val p = installed[i]
                PackRow(p, { app.repo.api.url(it) }, { preview = p }) {
                    MoveWord("↑", i > 0) { sync.move(p.id, -1) }
                    MoveWord("↓", i < installed.lastIndex) { sync.move(p.id, 1) }
                    PillButton("Remove") { sync.install(p, false) }
                }
            }
            items(signal.size, key = { "s" + signal[it].id }) { i ->
                val r = signal[i]
                val pack = SignalPack(r.id, r.key, emptyList())
                SignalRow(app.online.signal, pack, r.title) { PillButton("Remove") { sync.followSignal(pack, r.title, false) } }
            }
            // Everything you can add, Hearth's and Signal's, in one place under one search.
            item { Caps("Add packs") }
            item { SearchPill(query, { query = it }, "Search packs", Modifier.padding(horizontal = 12.dp, vertical = 4.dp)) }
            items(others.size, key = { "o" + others[it].id }) { i ->
                val p = others[i]
                PackRow(p, { app.repo.api.url(it) }, { preview = p }) { PillButton("Add", ButtonKind.Primary) { sync.install(p, true) } }
            }
            if (catalogue == null) item { Box(Modifier.fillMaxWidth().height(80.dp), contentAlignment = Alignment.Center) { org.hearth.messenger.ui.hearth.HearthSpinner() } }
            item {
                SignalPicker(
                    app.online.signal, query, 76.dp, 900.dp,
                    onSend = { _, _, _ -> }, onKeep = {},
                    followed = { id -> state?.signalPacks?.any { it.id == id } == true },
                    onFollow = { pack, title, on -> sync.followSignal(pack, title, on) },
                    onFavourite = { pack, id, emoji ->
                        val on = !sync.isSignalFavourite(pack.id, id)
                        sync.signalFavourite(pack, id, emoji, on)
                        Toast.makeText(context, if (on) "Added to favourites" else "Removed from favourites", Toast.LENGTH_SHORT).show()
                    },
                )
            }
        }
    }
    preview?.let { p ->
        val full by produceState<StickerPack?>(null, p.id) { value = runCatching { app.repo.api.stickerPack(p.id) }.getOrNull() }
        val installed = state?.packs?.any { it.id == p.id } == true
        PackPreview(full ?: p, installed, { app.repo.api.url(it) }, onToggle = { sync.install(full ?: p, !installed) }, onClose = { preview = null })
    }
}

@Composable
private fun MoveWord(arrow: String, enabled: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(36.dp).clip(RoundedCornerShape(18.dp)).then(if (enabled) Modifier.clickable(onClick = onClick) else Modifier),
        contentAlignment = Alignment.Center,
    ) { Text(arrow, style = H.bold.copy(color = if (enabled) H.Section else H.LineSoft, fontSize = 17.sp)) }
}

/** A Signal pack you follow, in the same row as Hearth's packs: its cover and title, from Signal. */
@Composable
private fun SignalRow(signal: org.hearth.messenger.data.SignalStickers, pack: SignalPack, title: String, actions: @Composable () -> Unit) {
    val manifest by produceState<org.hearth.messenger.data.SignalManifest?>(null, pack.id) { value = runCatching { signal.manifest(pack) }.getOrNull() }
    val cover by produceState<ByteArray?>(null, pack.id, manifest) { value = manifest?.let { m -> runCatching { signal.sticker(pack, m.cover) }.getOrNull() } }
    val context = LocalContext.current
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(48.dp).clip(RoundedCornerShape(10.dp)).background(H.Sky3), contentAlignment = Alignment.Center) {
            cover?.let { b -> AsyncImage(remember(b) { coil.request.ImageRequest.Builder(context).data(java.nio.ByteBuffer.wrap(b)).build() }, null, Modifier.size(40.dp), contentScale = ContentScale.Fit) }
        }
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(title.ifBlank { manifest?.title.orEmpty() }, style = H.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(listOf(manifest?.author.orEmpty(), "Signal").filter { it.isNotBlank() }.joinToString(" · "), style = H.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        actions()
    }
    Box(Modifier.padding(start = 76.dp).fillMaxWidth().height(1.dp).background(H.LineMenu))
}

/** The list itself, free of the app so it can be drawn with sample data. */
@Composable
fun StorePackList(
    installed: List<StickerPack>, others: List<StickerPack>, loading: Boolean, resolve: (String) -> String,
    onToggle: (StickerPack, Boolean) -> Unit, onMove: (StickerPack, Int) -> Unit, onOpen: (StickerPack) -> Unit,
) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        if (installed.isNotEmpty()) item { Caps("Your packs") }
        items(installed.size, key = { "i" + installed[it].id }) { i ->
            val p = installed[i]
            PackRow(p, resolve, { onOpen(p) }) {
                IconButton(onClick = { onMove(p, -1) }, enabled = i > 0) { Icon(Icons.Filled.KeyboardArrowUp, "Move up", tint = if (i > 0) H.Section else H.LineSoft) }
                IconButton(onClick = { onMove(p, 1) }, enabled = i < installed.lastIndex) { Icon(Icons.Filled.KeyboardArrowDown, "Move down", tint = if (i < installed.lastIndex) H.Section else H.LineSoft) }
                PillButton("Remove") { onToggle(p, false) }
            }
        }
        if (others.isNotEmpty()) item { Caps("More packs") }
        items(others.size, key = { "o" + others[it].id }) { i ->
            val p = others[i]
            PackRow(p, resolve, { onOpen(p) }) { PillButton("Add", ButtonKind.Primary) { onToggle(p, true) } }
        }
        if (loading) item { Box(Modifier.fillMaxWidth().height(80.dp), contentAlignment = Alignment.Center) { org.hearth.messenger.ui.hearth.HearthSpinner() } }
    }
}

@Composable
private fun Caps(text: String) = Text(text.uppercase(), style = H.caps, modifier = Modifier.padding(start = 16.dp, top = 14.dp, bottom = 4.dp))

@Composable
private fun PackRow(p: StickerPack, resolve: (String) -> String, onOpen: () -> Unit, actions: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onOpen).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp).clip(RoundedCornerShape(10.dp)).background(H.Sky3), contentAlignment = Alignment.Center) {
            val cover = p.cover ?: p.stickers.firstOrNull()
            if (cover != null) StickerImage(resolve(cover.thumb), null, Modifier.size(40.dp))
        }
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(p.title, style = H.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(listOf(p.author, "${p.count}").filter { it.isNotBlank() }.joinToString(" · "), style = H.small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Row(verticalAlignment = Alignment.CenterVertically) { actions() }
        Spacer(Modifier.width(2.dp))
    }
    Box(Modifier.padding(start = 76.dp).fillMaxWidth().height(1.dp).background(H.LineMenu))
}

/** One pack's stickers before adding it, with its credit. */
@Composable
fun PackPreview(p: StickerPack, installed: Boolean, resolve: (String) -> String, onToggle: () -> Unit, onClose: () -> Unit) {
    Dialog(onDismissRequest = onClose) { PackPreviewCard(p, installed, resolve, onToggle, onClose) }
}

@Composable
fun PackPreviewCard(p: StickerPack, installed: Boolean, resolve: (String) -> String, onToggle: () -> Unit, onClose: () -> Unit) {
    run {
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(H.Surface)) {
            Row(Modifier.fillMaxWidth().sky().padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(p.title, style = H.title.copy(color = H.Caption), modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                PillButton(if (installed) "Remove" else "Add", if (installed) ButtonKind.Plain else ButtonKind.Primary) { onToggle(); onClose() }
            }
            if (p.stickers.isEmpty()) Box(Modifier.fillMaxWidth().height(160.dp), contentAlignment = Alignment.Center) { org.hearth.messenger.ui.hearth.HearthSpinner() }
            else LazyVerticalGrid(
                GridCells.Adaptive(68.dp), Modifier.fillMaxWidth().height(360.dp).padding(8.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                items(p.stickers.size, key = { p.stickers[it].id }) { i ->
                    StickerImage(resolve(p.stickers[i].thumb), p.stickers[i].emoji, Modifier.aspectRatio(1f).padding(4.dp))
                }
            }
            val credit = listOf(p.author, p.licence.substringBefore(" — ")).filter { it.isNotBlank() }.joinToString(" · ")
            if (credit.isNotBlank()) Text(credit, style = H.small.copy(color = H.TextFaint), modifier = Modifier.padding(start = 14.dp, end = 14.dp, bottom = 12.dp))
        }
    }
}
