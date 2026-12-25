package org.hearth.messenger.media

import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

private const val RATE = 48000
/** Two hours, about 1.4 GB: more would fill the phone. */
private const val MOST = 2L * 60 * 60 * RATE * 4

/** Decodes a sound file the phone can't play into a WAV it can. False when the library can't open it either, or it is too long. */
fun toWav(from: File, to: File): Boolean {
    val track = Track.open(ChannelIo.of(from), sound = true) ?: return false
    var ok = false
    try {
        if (track.length * RATE * 4 > MOST) return false
        RandomAccessFile(to, "rw").use { out ->
            out.setLength(0)
            out.write(ByteArray(44))
            val sound = ShortArray(16384)
            val bytes = ByteBuffer.allocate(sound.size * 2).order(ByteOrder.LITTLE_ENDIAN)
            var size = 0L
            while (size < MOST) {
                val n = track.sound(sound)
                if (n <= 0) break
                bytes.clear()
                bytes.asShortBuffer().put(sound, 0, n * 2)
                out.write(bytes.array(), 0, n * 4)
                size += n * 4
            }
            out.seek(0)
            out.write(
                ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN)
                    .put("RIFF".toByteArray()).putInt((size + 36).toInt()).put("WAVEfmt ".toByteArray()).putInt(16)
                    .putShort(1).putShort(2).putInt(RATE).putInt(RATE * 4).putShort(4).putShort(16)
                    .put("data".toByteArray()).putInt(size.toInt()).array(),
            )
            ok = size > 0
        }
        return ok
    } finally {
        track.close()
        if (!ok) to.delete()
    }
}
