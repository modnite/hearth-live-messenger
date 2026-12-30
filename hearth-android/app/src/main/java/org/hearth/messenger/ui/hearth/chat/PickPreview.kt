package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import coil.request.ImageRequest
import java.nio.ByteBuffer
import kotlinx.coroutines.CancellationException
import org.hearth.messenger.data.MediaKind
import org.hearth.messenger.data.OnlineItem
import org.hearth.messenger.data.OnlineMedia
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.PillButton

/** A sticker or GIF tapped in the drawer: how it is drawn large, and what sends it. */
internal class Picked(val picture: @Composable (Modifier) -> Unit, val send: () -> Unit)

/** The drawer's [grid] with the picked sticker or GIF over it. The grid stays as it was, so Back returns to the same search and place. */
@Composable
internal fun PickPreview(picked: Picked?, onBack: () -> Unit, grid: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize()) {
        Box(if (picked != null) Modifier.alpha(0f).clearAndSetSemantics {} else Modifier) { grid() }
        // Takes every touch, so none reaches the grid behind it.
        if (picked != null) Column(
            Modifier.fillMaxSize().pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(Modifier.weight(1f).fillMaxWidth().padding(8.dp), contentAlignment = Alignment.Center) { picked.picture(Modifier.fillMaxSize()) }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                PillButton("Back", onClick = onBack)
                PillButton("Send", ButtonKind.Primary, onClick = picked.send)
            }
        }
    }
}

/** [full] as soon as it is in, [small] (the tile's own picture, already here) until then. */
@Composable
internal fun PickedPicture(small: Any?, full: Any?, modifier: Modifier) {
    val context = LocalContext.current
    var ready by remember(full) { mutableStateOf(false) }
    // Some hosts turn away a request that does not say who it is from.
    fun request(data: Any?) = ImageRequest.Builder(context).data(data).addHeader("User-Agent", "HearthLiveMessenger/0.2").build()
    Box(modifier) {
        if (small != null && !ready) AsyncImage(remember(small) { request(small) }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
        if (full != null) AsyncImage(remember(full) { request(full) }, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit, onSuccess = { ready = true })
    }
}

/** A search result, fetched once: the bytes shown here are the ones [onBytes] sends. [onOnline] fetches them itself when Send comes first. */
internal fun pickedOnline(
    item: OnlineItem, kind: MediaKind, download: suspend (OnlineItem) -> ByteArray,
    onBytes: (ByteArray, String, String) -> Unit, onOnline: (OnlineItem, MediaKind) -> Unit,
): Picked {
    var got: ByteArray? = null
    return Picked(
        picture = { m ->
            val bytes by produceState(got, item) {
                if (value == null) value = try { download(item).also { got = it } } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
            }
            PickedPicture(item.previewUrl, remember(bytes) { bytes?.let { ByteBuffer.wrap(it) } }, m)
        },
        send = { got?.let { onBytes(it, OnlineMedia.fileName(item, kind), OnlineMedia.mime(item)) } ?: onOnline(item, kind) },
    )
}
