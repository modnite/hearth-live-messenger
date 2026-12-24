package org.hearth.messenger.ui.chat

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material3.TextButton
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import java.nio.ByteBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import org.hearth.messenger.data.SignalFormat
import org.hearth.messenger.data.SignalManifest
import org.hearth.messenger.data.SignalPack
import org.hearth.messenger.data.SignalStickers

private sealed interface Packs {
    data object Loading : Packs
    data class Failed(val message: String) : Packs
    data class Found(val packs: List<SignalPack>) : Packs
}

@Composable
private fun Picture(bytes: ByteArray?, modifier: Modifier) {
    val context = LocalContext.current
    if (bytes == null) Box(modifier.background(org.hearth.messenger.ui.hearth.H.Sky3), contentAlignment = Alignment.Center) { org.hearth.messenger.ui.hearth.HearthSpinner(size = 20.dp) }
    else AsyncImage(
        model = remember(bytes) { coil.request.ImageRequest.Builder(context).data(ByteBuffer.wrap(bytes)).build() },
        contentDescription = "Sticker", contentScale = ContentScale.Fit, modifier = modifier.background(org.hearth.messenger.ui.hearth.H.Sky3),
    )
}

/**
 * Signal's public sticker packs: search by what they are about (cat, meme, hello…), open a pack, tap a sticker to send it, press and hold to keep it.
 * The packs are community made; nothing about you is sent to find or fetch them.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun SignalPicker(
    signal: SignalStickers, query: String, tile: Dp, gridMax: Dp, onSend: (ByteArray, String, String) -> Unit, onKeep: (ByteArray) -> Unit,
    /** With these the open pack has an Add / Remove button and press-and-hold favourites go to the account (by reference). */
    followed: ((String) -> Boolean)? = null, onFollow: ((SignalPack, String, Boolean) -> Unit)? = null,
    onFavourite: ((SignalPack, Int, String) -> Unit)? = null,
) {
    var open by remember { mutableStateOf<SignalPack?>(null) }
    var packs by remember { mutableStateOf<Packs>(Packs.Loading) }
    LaunchedEffect(query) {
        packs = Packs.Loading
        if (query.isNotBlank()) delay(400)
        packs = try {
            Packs.Found(signal.search(query))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Packs.Failed(e.message ?: "The search failed.")
        }
    }
    val pack = open
    if (pack != null) {
        // A failed load shows what went wrong and a retry, never an endless spinner.
        var attempt by remember(pack.id) { mutableStateOf(0) }
        val loaded by produceState<Result<SignalManifest>?>(null, pack.id, attempt) { value = null; value = runCatching { signal.manifest(pack) } }
        val manifest = loaded?.getOrNull()
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            org.hearth.messenger.ui.hearth.HearthIconButton({ open = null }) { Text("‹", style = org.hearth.messenger.ui.hearth.H.body.copy(fontSize = 24.sp, lineHeight = 24.sp, color = org.hearth.messenger.ui.hearth.H.Section)) }
            Column(Modifier.weight(1f)) {
                Text(manifest?.title?.ifBlank { null } ?: "Sticker pack", style = org.hearth.messenger.ui.hearth.H.bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                manifest?.author?.takeIf { it.isNotBlank() }?.let { Text(it, style = org.hearth.messenger.ui.hearth.H.small, maxLines = 1) }
            }
            if (followed != null && onFollow != null && manifest != null) {
                val on = followed(pack.id)
                org.hearth.messenger.ui.hearth.PillButton(if (on) "Remove" else "Add", if (on) org.hearth.messenger.ui.hearth.ButtonKind.Plain else org.hearth.messenger.ui.hearth.ButtonKind.Primary, Modifier.padding(end = 8.dp)) {
                    onFollow(pack, manifest.title, !on)
                }
            }
        }
        val stickers = manifest?.stickers
        val failed = loaded?.exceptionOrNull()
        if (failed != null) org.hearth.messenger.ui.hearth.HearthError(failed.message ?: "Could not open that pack.", { attempt++ })
        else if (stickers == null) org.hearth.messenger.ui.hearth.HearthLoading()
        else LazyVerticalGrid(
            columns = GridCells.Adaptive(tile), modifier = Modifier.fillMaxWidth().heightIn(max = gridMax).padding(horizontal = 12.dp),
            contentPadding = PaddingValues(bottom = 16.dp, top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            items(stickers.size, key = { stickers[it].id }) { i ->
                val s = stickers[i]
                var tries by remember(pack.id, s.id) { mutableStateOf(0) }
                val got by produceState<Result<ByteArray>?>(null, pack.id, s.id, tries) { value = null; value = runCatching { signal.sticker(pack, s.id) } }
                val b = got?.getOrNull()
                if (got?.isFailure == true) Box(
                    Modifier.size(tile).clip(RoundedCornerShape(14.dp)).background(org.hearth.messenger.ui.hearth.H.Sky3).clickable { tries++ },
                    contentAlignment = Alignment.Center,
                ) { Text("↻", style = org.hearth.messenger.ui.hearth.H.section) }
                else Picture(b, Modifier.size(tile).clip(RoundedCornerShape(14.dp)).combinedClickable(
                    enabled = b != null,
                    onClick = { if (b != null) onSend(b, "sticker-signal-${pack.id.take(8)}-${s.id}.${SignalFormat.extension(b)}", if (SignalFormat.extension(b) == "png") "image/png" else "image/webp") },
                    onLongClick = { if (onFavourite != null) onFavourite(pack, s.id, s.emoji) else if (b != null) onKeep(b) },
                ))
            }
        }
        return
    }
    when (val r = packs) {
        Packs.Loading -> org.hearth.messenger.ui.hearth.HearthLoading()
        is Packs.Failed -> org.hearth.messenger.ui.hearth.HearthError(r.message)
        is Packs.Found -> if (r.packs.isEmpty()) org.hearth.messenger.ui.hearth.HearthEmpty("Nothing found")
        else LazyVerticalGrid(
            columns = GridCells.Adaptive(tile), modifier = Modifier.fillMaxWidth().heightIn(max = gridMax).padding(horizontal = 12.dp),
            contentPadding = PaddingValues(bottom = 16.dp, top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            items(r.packs.size, key = { r.packs[it].id }) { i ->
                val p = r.packs[i]
                val manifest by produceState<SignalManifest?>(null, p.id) { value = runCatching { signal.manifest(p) }.getOrNull() }
                val cover by produceState<ByteArray?>(null, p.id, manifest) { value = manifest?.let { m -> runCatching { signal.sticker(p, m.cover) }.getOrNull() } }
                Column(Modifier.clip(RoundedCornerShape(14.dp)).clickable { open = p }, horizontalAlignment = Alignment.CenterHorizontally) {
                    Picture(cover, Modifier.size(tile).clip(RoundedCornerShape(14.dp)))
                    Text(
                        manifest?.title.orEmpty(), style = org.hearth.messenger.ui.hearth.H.tiny, maxLines = 2, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.width(tile).padding(top = 2.dp, bottom = 4.dp),
                    )
                }
            }
        }
    }
}
