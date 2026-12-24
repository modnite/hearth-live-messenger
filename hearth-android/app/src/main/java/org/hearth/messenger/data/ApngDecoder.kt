package org.hearth.messenger.data

import coil.ImageLoader
import coil.decode.DecodeResult
import coil.decode.Decoder
import coil.fetch.SourceResult
import coil.request.Options
import com.github.penfeizhou.animation.apng.APNGDrawable
import com.github.penfeizhou.animation.loader.ByteBufferLoader
import okio.ByteString.Companion.encodeUtf8
import java.nio.ByteBuffer

/**
 * Animated PNG for Coil, which Android's own decoders show as a still. Signal's animated stickers are APNG.
 * Only a PNG with an animation chunk (acTL, which must come before the first IDAT) is taken; every other picture goes on to the
 * usual decoders.
 */
class ApngDecoder(private val result: SourceResult) : Decoder {
    override suspend fun decode(): DecodeResult {
        val bytes = result.source.source().use { it.readByteArray() }
        val buffer = ByteBuffer.allocateDirect(bytes.size).put(bytes)
        buffer.flip()
        val drawable = APNGDrawable(object : ByteBufferLoader() {
            override fun getByteBuffer(): ByteBuffer {
                buffer.position(0)
                return buffer
            }
        })
        return DecodeResult(drawable, isSampled = false)
    }

    class Factory : Decoder.Factory {
        override fun create(result: SourceResult, options: Options, imageLoader: ImageLoader): Decoder? =
            if (isApng(result.source.source().peek())) ApngDecoder(result) else null
    }

    companion object {
        private val SIGNATURE = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
        private val ACTL = "acTL".encodeUtf8()
        private val IDAT = "IDAT".encodeUtf8()

        /** A PNG whose acTL chunk appears before its image data. Reads at most 64 KB ahead. */
        fun isApng(peek: okio.BufferedSource): Boolean = runCatching {
            if (!peek.request(8) || !peek.readByteArray(8).contentEquals(SIGNATURE)) return false
            var seen = 8L
            while (seen < 65_536 && peek.request(8)) {
                val length = peek.readInt().toLong() and 0xFFFFFFFFL
                val type = peek.readByteString(4)
                if (type == ACTL) return true
                if (type == IDAT) return false
                if (length > 65_536 || !peek.request(length + 4)) return false
                peek.skip(length + 4)
                seen += length + 12
            }
            false
        }.getOrDefault(false)
    }
}
