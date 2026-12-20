package org.hearth.ember.data

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.CookieJar
import okhttp3.OkHttpClient
import okhttp3.Request

enum class MediaKind { Gif, Sticker }

/**
 * One result of an online search. [previewUrl] is what the grid draws (small, may be null when [glyph] is drawn instead), [sendUrl] the
 * file that is downloaded and sent when it is picked. [ext] says what that file is (gif or webp).
 */
data class OnlineItem(val id: String, val previewUrl: String?, val sendUrl: String, val ext: String, val title: String = "", val glyph: String? = null)

class OnlineException(message: String) : Exception(message)

/** A place to search for GIFs or stickers. */
interface OnlineSource {
    val id: String
    val label: String
    val kinds: Set<MediaKind>

    /** False while a key is missing: the picker then explains where to get one. */
    fun ready(): Boolean

    /** An empty [query] gives what is popular. */
    suspend fun search(kind: MediaKind, query: String): List<OnlineItem>
}

/** Turns what the Hearth server's GIF search answers into [OnlineItem]s. Free of Android, so tested on its own. */
object OnlineParsing {
    fun hearth(page: GifPage, kind: MediaKind): List<OnlineItem> = page.items.mapNotNull { g ->
        if (!g.full.url.startsWith("https://") || !g.preview.url.startsWith("https://")) return@mapNotNull null
        val ext = when {
            g.full.mime == "image/webp" -> "webp"
            g.full.mime == "image/png" -> "png"
            else -> "gif"
        }
        OnlineItem(g.id, g.preview.url, g.full.url, ext, g.title)
    }
}

/**
 * What the server searches GIFs with: KLIPY (its key, and then the box must read "Search KLIPY") or the web through its own SearXNG.
 * Compose state, so the picker's words follow once the server has said.
 */
object GifSearch {
    var label by androidx.compose.runtime.mutableStateOf("KLIPY")
        private set
    suspend fun refresh(api: Api) {
        runCatching { api.gifStatus() }.onSuccess { label = if (it.provider == "web") "GIFs" else "KLIPY" }
    }
}

/** GIFs and stickers searched by the Hearth server (Klipy with its key, or SearXNG): nobody needs a key on the phone. */
class HearthSearchSource(private val api: () -> Api) : OnlineSource {
    override val id = "klipy"
    override val label get() = GifSearch.label
    override val kinds = setOf(MediaKind.Gif, MediaKind.Sticker)
    override fun ready() = true

    override suspend fun search(kind: MediaKind, query: String): List<OnlineItem> {
        val page = try {
            api().gifs(if (kind == MediaKind.Sticker) "sticker" else "gif", query)
        } catch (e: ApiException) {
            throw OnlineException(if (e.status == 503) "GIF search is off on this server." else e.message ?: "The search failed.")
        }
        return OnlineParsing.hearth(page, kind)
    }
}

/** Signal's public sticker packs. The picker draws these itself (packs, then the stickers in one), so there is nothing to list here. */
class SignalSource(val signal: SignalStickers) : OnlineSource {
    override val id = "signal"
    override val label = "Signal packs"
    override val kinds = setOf(MediaKind.Sticker)
    override fun ready() = true
    override suspend fun search(kind: MediaKind, query: String): List<OnlineItem> = emptyList()
}

/** Every place that can be searched, and the download of a chosen result. */
class OnlineMedia(private val context: Context, private val client: OkHttpClient) {
    val signal = SignalStickers(context, client)

    /** The Hearth server's search (GIFs and stickers), and Signal's public sticker packs. */
    val sources: List<OnlineSource> = listOf(
        HearthSearchSource { (context.applicationContext as org.hearth.ember.EmberApp).repo.api }, SignalSource(signal),
    )

    fun sourcesFor(kind: MediaKind) = sources.filter { kind in it.kinds }

    /** The picture to send or keep, as bytes. Refuses anything bigger than a chat should carry. */
    suspend fun download(item: OnlineItem, maxBytes: Long = 12L * 1024 * 1024): ByteArray = withContext(Dispatchers.IO) {
        client.newBuilder().cookieJar(CookieJar.NO_COOKIES).build().newCall(Request.Builder().url(item.sendUrl).header("User-Agent", "Ember/0.2 (Hearth messenger)").build()).execute().use { r ->
            if (!r.isSuccessful) throw OnlineException("Could not download that (${r.code}).")
            val body = r.body ?: throw OnlineException("Could not download that.")
            if (body.contentLength() > maxBytes) throw OnlineException("That one is too big to send.")
            val bytes = body.bytes()
            if (bytes.size > maxBytes) throw OnlineException("That one is too big to send.")
            bytes
        }
    }

    companion object {
        /** What the sent file is called: a sticker keeps the sticker- prefix every client knows. */
        fun fileName(item: OnlineItem, kind: MediaKind): String {
            val safe = item.id.filter { it.isLetterOrDigit() || it == '_' || it == '-' }.take(40).ifEmpty { "x" }
            return (if (kind == MediaKind.Sticker) "sticker-" else "gif-") + safe + "." + item.ext
        }

        fun mime(item: OnlineItem) = when (item.ext) { "webp" -> "image/webp"; "png" -> "image/png"; else -> "image/gif" }
    }
}
