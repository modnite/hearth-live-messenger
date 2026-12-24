package org.hearth.messenger.ui.chat

import org.junit.Assert.assertEquals
import org.junit.Test

/** Which tab a shared thing is in, and whether the viewer opens it. */
class MediaKindTest {
    private fun is_(kind: MediaKind, name: String, mime: String) = assertEquals("$name ($mime)", kind, MediaKind.of(name, mime))

    @Test fun sorted() {
        is_(MediaKind.Photo, "a.jpg", "image/jpeg")
        is_(MediaKind.Photo, "party.gif", "image/gif")
        is_(MediaKind.Video, "clip.mp4", "video/mp4")
        is_(MediaKind.Voice, "voice-1.m4a", "audio/mp4")
        is_(MediaKind.Pdf, "Menu.PDF", "application/octet-stream")
        is_(MediaKind.Text, "list.txt", "application/octet-stream")
        is_(MediaKind.File, "photos.zip", "application/zip")
    }

    @Test fun drawingsWithScriptsAreOnlySaved() = is_(MediaKind.File, "logo.svg", "image/svg+xml")

    @Test fun stickersAreNotSharedPhotos() = is_(MediaKind.Sticker, "sticker-wave.webp", "image/webp")
}
