package org.hearth.messenger.data

import java.io.File
import java.io.IOException
import java.io.InputStream

/** Smaller files go in one request, as they always did. */
const val PIECES_FROM = 8L * 1024 * 1024

/** The biggest file for an encrypted chat: a phone has to hold all of it in memory to seal or open it. */
const val SEALED_MAX = 200L * 1024 * 1024

/** What is sent, read a piece at a time: only the piece on its way is in memory. */
class PieceSource(val size: Long, private val open: () -> InputStream) : AutoCloseable {
    constructor(bytes: ByteArray) : this(bytes.size.toLong(), { bytes.inputStream() })
    constructor(file: File) : this(file.length(), { file.inputStream() })

    private var stream: InputStream? = null
    private var at = 0L
    private var last = ByteArray(0)
    private var lastFrom = -1L

    /** The bytes from [from] on, at most [most] of them. The piece before can be asked for again; further back starts the file over. */
    fun piece(from: Long, most: Int): ByteArray {
        val want = minOf(most.toLong(), size - from).toInt()
        if (from == lastFrom && last.size == want) return last
        if (stream == null || from < at) {
            close()
            stream = open()
            at = 0
        }
        val s = stream!!
        while (at < from) {
            val n = s.skip(from - at)
            // skip may give up early without being at the end; reading a byte tells.
            if (n > 0) at += n else if (s.read() >= 0) at++ else throw IOException(SHORT)
        }
        val out = ByteArray(want)
        var have = 0
        while (have < want) {
            val n = s.read(out, have, want - have)
            if (n < 0) throw IOException(SHORT)
            have += n
        }
        at += want
        last = out
        lastFrom = from
        return out
    }

    override fun close() {
        runCatching { stream?.close() }
        stream = null
    }

    private companion object {
        const val SHORT = "The file is shorter than it said."
    }
}
