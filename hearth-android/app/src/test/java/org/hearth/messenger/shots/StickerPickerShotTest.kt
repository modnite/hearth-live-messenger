package org.hearth.messenger.shots

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.hearth.messenger.data.OnlineItem
import org.hearth.messenger.data.SignalManifest
import org.hearth.messenger.data.Sticker
import org.hearth.messenger.data.StickerPack
import org.hearth.messenger.data.StickerState
import org.hearth.messenger.ui.chat.LocalStickerPicture
import org.hearth.messenger.ui.chat.PackPreviewCard
import org.hearth.messenger.ui.chat.Shelf
import org.hearth.messenger.ui.chat.StickerShelves
import org.hearth.messenger.ui.chat.StorePackList
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.chat.EmojiPanel
import org.hearth.messenger.ui.hearth.wall
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The sticker picker with the server's packs, and the pack list. Pictures come from small PNGs in test resources (first frames). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h780dp-xhdpi", application = android.app.Application::class)
class StickerPickerShotTest {
    private val meta = Json.parseToJsonElement(javaClass.getResource("/stickers/packs.json")!!.readText()).jsonObject

    private fun pack(id: String, installed: Boolean = true): StickerPack {
        val m = meta[id] as JsonObject
        val emoji = m["emoji"]!!.jsonArray.map { it.jsonPrimitive.content }
        val stickers = emoji.mapIndexed { i, e -> Sticker(id = "$id-$i", packId = id, emoji = e, url = "$id/$i", thumb = "$id/$i") }
        return StickerPack(
            id, m["title"]!!.jsonPrimitive.content, m["author"]!!.jsonPrimitive.content, m["licence"]!!.jsonPrimitive.content,
            count = stickers.size, cover = stickers.first(), installed = installed, stickers = stickers,
        )
    }

    internal val picture: @Composable (String?, String?, Modifier) -> Unit = { url, _, modifier ->
        val bytes = url?.let { javaClass.getResource("/stickers/$it.png")?.readBytes() }
        if (bytes != null) Image(BitmapFactory.decodeByteArray(bytes, 0, bytes.size).asImageBitmap(), null, modifier, contentScale = ContentScale.Fit)
        else Box(modifier)
    }

    private val state by lazy {
        val faces = pack("noto-faces")
        StickerState(
            rev = 4,
            packs = listOf(faces, pack("noto-love"), pack("noto-animals"), pack("noto-party"), pack("neofox"), pack("bunhd")),
            favourites = listOf(pack("neofox").stickers[2], faces.stickers[5], pack("bunhd").stickers[0], pack("xenia").stickers[2], faces.stickers[11]),
            recents = faces.stickers.take(3) + pack("noto-love").stickers.take(2) + pack("neofox").stickers.take(3) + faces.stickers.drop(8).take(6),
        )
    }

    @Composable
    private fun Phone(tab: Int, picker: @Composable () -> Unit) {
        CompositionLocalProvider(LocalStickerPicture provides picture) {
            HearthTheme {
                Column(Modifier.fillMaxSize().background(H.Wall)) {
                    TitleBar("mira", onBack = {})
                    Box(Modifier.weight(1f).fillMaxWidth().wall())
                    Box(Modifier.fillMaxWidth().height(380.dp).background(H.composer)) {
                        EmojiPanel(listOf("Emoji", "GIFs", "Stickers"), tab, {}, "", {}, emptyList(), {}, Modifier.fillMaxSize(), body = picker)
                    }
                }
            }
        }
    }

    internal fun shelves(shelf: Shelf, query: String = "") = @Composable {
        StickerShelves(
            state = state, resolve = { it }, onSend = {}, onSendOnline = {}, onSendBytes = { _, _, _ -> }, onFavourite = {},
            onSignalFavourite = { _, _, _ -> }, onKeepOnline = {}, search = { _, _ -> emptyList<OnlineItem>() },
            signalSticker = { _, _ -> ByteArray(0) }, signalManifest = { SignalManifest("", "", 0, emptyList()) },
            onOpenStore = {}, availableHeight = 320.dp, initialShelf = shelf, initialQuery = query,
        )
    }

    @Test fun recent() = shot("stickers-1-recent", 390, 780) { Phone(2, shelves(Shelf.Recent)) }
    @Test fun pack() = shot("stickers-2-pack", 390, 780) { Phone(2, shelves(Shelf.Pack("noto-faces"))) }
    @Test fun favourites() = shot("stickers-3-favourites", 390, 780) { Phone(2, shelves(Shelf.Favourites)) }
    @Test fun search() = shot("stickers-4-search", 390, 780) { Phone(2, shelves(Shelf.Recent, "😂")) }

    @Test fun picked() = shot("stickers-7-picked", 390, 780) {
        Phone(2) {
            org.hearth.messenger.ui.hearth.chat.PickPreview(org.hearth.messenger.ui.hearth.chat.Picked({ m -> picture("neofox/2", null, m) }) {}, {}) { shelves(Shelf.Recent)() }
        }
    }

    @Test fun store() = shot("stickers-5-packs", 390, 780) {
        CompositionLocalProvider(LocalStickerPicture provides picture) {
            HearthTheme {
                Column(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.White)) {
                    TitleBar("Sticker packs", onBack = {})
                    PillTabs(listOf("Hearth", "Signal"), 0, {}, Modifier.fillMaxWidth().height(48.dp))
                    StorePackList(
                        installed = state.packs, others = listOf(pack("fluent-faces", false), pack("gophers", false), pack("xenia", false), pack("blob-faces", false)),
                        loading = false, resolve = { it }, onToggle = { _, _ -> }, onMove = { _, _ -> }, onOpen = {},
                    )
                }
            }
        }
    }

    @Test fun preview() = shot("stickers-6-preview", 390, 780) {
        CompositionLocalProvider(LocalStickerPicture provides picture) {
            HearthTheme { Box(Modifier.fillMaxSize().background(H.Wall)) { Box(Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.Center) { Box(Modifier.fillMaxWidth(0.9f)) { PackPreviewCard(pack("neofox", false), false, { it }, {}, {}) } } } }
        }
    }
}
