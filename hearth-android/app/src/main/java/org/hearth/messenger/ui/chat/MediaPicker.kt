package org.hearth.messenger.ui.chat

import androidx.compose.ui.focus.focusRequester
import android.widget.Toast
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.layout.height
import androidx.compose.material3.IconButton
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.hearth.messenger.data.MediaKind
import org.hearth.messenger.data.OnlineItem
import org.hearth.messenger.data.OnlineMedia
import org.hearth.messenger.hearth

private sealed interface Results {
    data object Loading : Results
    data class Failed(val message: String) : Results
    data class Found(val items: List<OnlineItem>) : Results
}

/**
 * GIFs (and stickers on a server without its own): the ones you keep, and KLIPY search through the Hearth server (no key on the phone).
 * A tap picks (the drawer shows it large, with Send), a long press keeps a result among your favourites.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun MediaPicker(
    kind: MediaKind, onSendFavourite: (File) -> Unit, onSendOnline: (OnlineItem) -> Unit, onSendBytes: (ByteArray, String, String) -> Unit, onOpenSettings: () -> Unit,
    availableHeight: androidx.compose.ui.unit.Dp? = null, onSearching: (Boolean) -> Unit = {},
) {
    val context = LocalContext.current
    LaunchedEffect(Unit) { org.hearth.messenger.data.GifSearch.refresh((context.applicationContext as org.hearth.messenger.HearthApp).repo.api) }
    val app = context.hearth
    val scope = rememberCoroutineScope()
    val sources = remember(kind) { app.online.sourcesFor(kind) }
    val favourites by (if (kind == MediaKind.Sticker) app.stickers else app.gifs).items.collectAsState()
    // Start on what you keep, or on the first place that can be searched when nothing is kept yet.
    var selected by remember(kind) { mutableStateOf(if (favourites.isNotEmpty()) "saved" else sources.firstOrNull { it.ready() }?.id ?: "saved") }
    var query by remember(kind) { mutableStateOf("") }
    var results by remember(kind) { mutableStateOf<Results>(sources.firstOrNull { it.id == selected }?.known(kind, "")?.let { Results.Found(it) } ?: Results.Loading) }
    val source = sources.firstOrNull { it.id == selected }

    LaunchedEffect(selected, query, source) {
        if (source == null || !source.ready() || source is org.hearth.messenger.data.SignalSource) return@LaunchedEffect
        // An answer that is already here shows at once. Otherwise the last results stay up until the new ones are in.
        source.known(kind, query)?.let { results = Results.Found(it); return@LaunchedEffect }
        if ((results as? Results.Found)?.items.isNullOrEmpty()) results = Results.Loading
        if (query.isNotBlank()) delay(300)
        results = try {
            Results.Found(source.search(kind, query.trim()))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Results.Failed(e.message ?: "The search failed.")
        }
    }

    fun keepBytes(bytes: ByteArray) {
        if (kind == MediaKind.Sticker) app.stickers.add(bytes) else app.gifs.add(bytes)
        Toast.makeText(context, "Added to your favourites", Toast.LENGTH_SHORT).show()
    }

    fun keep(item: OnlineItem) {
        scope.launch {
            val saved = runCatching {
                val bytes = app.online.download(item)
                if (kind == MediaKind.Sticker) app.stickers.add(bytes) else app.gifs.add(bytes)
            }
            Toast.makeText(context, if (saved.isSuccess) "Added to your favourites" else saved.exceptionOrNull()?.message ?: "Could not save that.", Toast.LENGTH_SHORT).show()
        }
    }

    // The grid takes what the screen can spare, so the sheet still fits sideways.
    // Sideways the drawer is short: the sources and the search share one row (the magnifier opens the search) so the grid keeps the room.
    // A keyboard-high drawer (about 300 dp) is short too: one row of sources and a magnifier leaves the stickers two rows, not one.
    val compact = availableHeight != null && availableHeight < 360.dp
    var searchOpen by remember { mutableStateOf(false) }
    val searchFocus = remember { androidx.compose.ui.focus.FocusRequester() }
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    val focusManager = androidx.compose.ui.platform.LocalFocusManager.current
    // The chat makes room for the search while it is open sideways (the message box steps aside), so the keyboard does not hide it.
    androidx.compose.runtime.LaunchedEffect(searchOpen) { onSearching(searchOpen) }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { onSearching(false) } }
    androidx.compose.runtime.LaunchedEffect(searchOpen) { if (searchOpen) { kotlinx.coroutines.delay(120); runCatching { searchFocus.requestFocus() }; keyboard?.show() } }
    val gridMax = availableHeight?.let { (it - 96.dp).coerceAtLeast(70.dp) } ?: (LocalConfiguration.current.screenHeightDp * 0.42f).dp.coerceIn(150.dp, 360.dp)
    val tile = if (LocalConfiguration.current.screenHeightDp < 500) 76.dp else 92.dp

    Column(Modifier.fillMaxWidth().then(if (availableHeight == null) Modifier.heightIn(min = gridMax + 150.dp) else Modifier)) {
        // Laid out like the sticker drawer: the search pill on top, then the places to look as Hearth chips.
        // Always there, Saved included (typing there searches the first source), so nothing below jumps between tabs.
        org.hearth.messenger.ui.hearth.SearchPill(
            query, { query = it; if (source == null && it.isNotBlank()) sources.firstOrNull()?.let { f -> selected = f.id } },
            when { source == null -> if (kind == MediaKind.Sticker) "Search stickers" else "Search GIFs"; source is org.hearth.messenger.data.SignalSource -> "Search packs"; else -> "Search ${source.label}" },
            Modifier.fillMaxWidth().padding(bottom = 8.dp),
        )
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            org.hearth.messenger.ui.hearth.HearthChip("Saved", selected == "saved", { selected = "saved" })
            for (s in sources) org.hearth.messenger.ui.hearth.HearthChip(s.label, selected == s.id, { selected = s.id })
        }
        if (source == null) {
            FavouritesGrid(sticker = kind == MediaKind.Sticker, onSend = onSendFavourite, gridMax = gridMax)
            return@Column
        }
        if (source is org.hearth.messenger.data.SignalSource) {
            SignalPicker(source.signal, query, tile, gridMax, onSendBytes, ::keepBytes)
            return@Column
        }
        when (val r = results) {
            Results.Loading -> org.hearth.messenger.ui.hearth.HearthLoading()
            is Results.Failed -> org.hearth.messenger.ui.hearth.HearthError(r.message)
            is Results.Found -> {
            // A picture whose host refuses it (or answers with a page instead) is tried once more, then dropped from the grid rather than
            // left as an empty tile.
            val tries = androidx.compose.runtime.remember(r) { androidx.compose.runtime.mutableStateMapOf<String, Int>() }
            val shown = r.items.filter { (tries[it.id] ?: 0) < 2 }
            if (shown.isEmpty()) org.hearth.messenger.ui.hearth.HearthEmpty("Nothing found")
            else LazyVerticalGrid(
                columns = GridCells.Adaptive(tile),
                modifier = Modifier.fillMaxWidth().heightIn(max = gridMax),
                contentPadding = PaddingValues(bottom = 16.dp, top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                items(shown.size, key = { shown[it].id }) { i ->
                    val item = shown[i]
                    val attempt = tries[item.id] ?: 0
                    val modifier = Modifier.size(tile).clip(RoundedCornerShape(14.dp)).combinedClickable(onClick = { onSendOnline(item) }, onLongClick = { keep(item) })
                    if (item.glyph != null) Box(modifier.background(org.hearth.messenger.ui.hearth.H.Sky3), contentAlignment = Alignment.Center) { Text(item.glyph, fontSize = 40.sp) }
                    else AsyncImage(
                        // Some hosts (Wikimedia) turn away a request that does not say who it is from.
                        model = coil.request.ImageRequest.Builder(context).data(item.previewUrl).addHeader("User-Agent", "HearthLiveMessenger/0.2")
                            .setParameter("try", attempt, memoryCacheKey = attempt.toString())
                            .apply { if (attempt > 0) diskCachePolicy(coil.request.CachePolicy.WRITE_ONLY).memoryCachePolicy(coil.request.CachePolicy.WRITE_ONLY) }
                            .crossfade(true).build(),
                        contentDescription = item.title.ifBlank { if (kind == MediaKind.Sticker) "Sticker" else "GIF" },
                        contentScale = if (kind == MediaKind.Sticker) ContentScale.Fit else ContentScale.Crop,
                        modifier = modifier.background(org.hearth.messenger.ui.hearth.H.Sky3),
                        onError = { tries[item.id] = attempt + 1 },
                    )
                }
            }
            }
        }
    }
}

/** What an online result is sent as: the downloaded bytes under a name every client reads right (stickers keep the sticker- prefix). */
suspend fun OnlineMedia.fetchForSending(item: OnlineItem, kind: MediaKind): Triple<ByteArray, String, String> =
    Triple(download(item), OnlineMedia.fileName(item, kind), OnlineMedia.mime(item))

private fun Modifier.androidx_focus(requester: androidx.compose.ui.focus.FocusRequester): Modifier = this.focusRequester(requester)
