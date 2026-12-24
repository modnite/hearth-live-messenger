package org.hearth.messenger

import okio.Buffer
import org.hearth.messenger.data.ApngDecoder
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ApngDetectTest {
    private fun png(vararg chunks: Pair<String, Int>): Buffer {
        val b = Buffer().write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
        for ((type, size) in chunks) b.writeInt(size).writeUtf8(type).write(ByteArray(size)).writeInt(0)
        return b
    }

    @Test fun findsTheAnimationChunk() {
        assertTrue(ApngDecoder.isApng(png("IHDR" to 13, "acTL" to 8, "IDAT" to 20)))
        assertFalse(ApngDecoder.isApng(png("IHDR" to 13, "IDAT" to 20, "acTL" to 8)))
        assertFalse(ApngDecoder.isApng(png("IHDR" to 13, "IDAT" to 20)))
        assertFalse(ApngDecoder.isApng(Buffer().writeUtf8("GIF89a nothing here")))
    }
}
