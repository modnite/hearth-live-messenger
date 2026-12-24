package org.hearth.messenger

import org.hearth.messenger.data.HearthJson
import org.hearth.messenger.data.GifPage
import org.hearth.messenger.data.MediaKind
import org.hearth.messenger.data.OnlineMedia
import org.hearth.messenger.data.OnlineParsing
import org.hearth.messenger.data.ServerStickers
import org.hearth.messenger.data.StickerState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OnlineParsingTest {
    private val page = HearthJson.decodeFromString<GifPage>(
        """{"items":[
            {"id":"cat-wave","title":"Cat wave","preview":{"url":"https://static.klipy.com/a-sm.webp","width":100,"height":75},"full":{"url":"https://static.klipy.com/a.gif","width":200,"height":150,"mime":"image/gif"}},
            {"id":"sticker","preview":{"url":"https://static.klipy.com/s.webp"},"full":{"url":"https://static.klipy.com/s.webp","mime":"image/webp"}},
            {"id":"bad","preview":{"url":"http://insecure/x.gif"},"full":{"url":"http://insecure/x.gif"}}
        ],"page":1,"hasNext":true}""",
    )

    @Test fun serverResultsBecomeItems() {
        val items = OnlineParsing.hearth(page, MediaKind.Gif)
        assertEquals(listOf("cat-wave", "sticker"), items.map { it.id })
        assertEquals("gif", items[0].ext)
        assertEquals("webp", items[1].ext)
        assertEquals("sticker-sticker.webp", OnlineMedia.fileName(items[1], MediaKind.Sticker))
        assertEquals("image/webp", OnlineMedia.mime(items[1]))
    }

    @Test fun stickerStateReadsSignalReferences() {
        val s = HearthJson.decodeFromString<StickerState>(
            """{"rev":3,"packs":[{"id":"noto-faces","title":"Animated faces","count":1,"stickers":[{"id":"abcdefghijklmn","emoji":"😀","url":"/api/stickers/files/abcdefghijklmn","thumb":"/api/stickers/files/abcdefghijklmn?size=160"}]}],
               "favourites":[],"recents":[],"mine":[],"signalPacks":[{"id":"${"a".repeat(32)}","key":"${"b".repeat(64)}","title":"Cats"}],
               "signalFavourites":[{"packId":"${"a".repeat(32)}","key":"${"b".repeat(64)}","stickerId":3,"emoji":"🐱"}]}""",
        )
        assertEquals(3L, s.rev)
        assertEquals("sticker-abcdefghijklmn.webp", s.packs[0].stickers[0].fileName)
        assertEquals(3, s.signalFavourites[0].stickerId)
    }

    @Test fun stickerNamesLeadBackToTheServer() {
        assertEquals("abcdefghijklmn", ServerStickers.STICKER_NAME.matchEntire("sticker-abcdefghijklmn.webp")?.groupValues?.get(1))
        assertNull(ServerStickers.STICKER_NAME.matchEntire("sticker-signal-1234abcd-3.webp.png"))
    }
}
