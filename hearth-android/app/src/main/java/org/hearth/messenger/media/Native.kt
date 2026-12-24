package org.hearth.messenger.media

import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import java.io.Closeable
import java.io.File
import java.io.FileInputStream
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.util.LinkedHashMap
import okhttp3.OkHttpClient
import okhttp3.Request

/** Where the video library reads a file from. The library calls [read] and [seek] by name. */
interface MediaIo : Closeable {
    val size: Long
    /** Up to [n] bytes into [to]; 0 at the end. */
    fun read(to: ByteArray, n: Int): Int
    fun seek(to: Long): Long
}

/** hearthmedia, the small video library the desktop app uses too (desktop/media). It opens what the phone's own decoders can't. */
object Native {
    /** False on a phone it was not built for; then only the phone's own decoders are used. */
    val ready: Boolean by lazy { runCatching { System.loadLibrary("hearthmedia") }.isSuccess }

    external fun open(io: MediaIo, size: Long, sound: Boolean, threads: Int): Long
    external fun close(at: Long)
    external fun length(at: Long): Double
    external fun size(at: Long): Long
    external fun next(at: Long): Double
    external fun draw(at: Long, buffer: ByteBuffer, w: Int, h: Int): Long
    external fun hurry(at: Long, on: Boolean)
    external fun seek(at: Long, to: Double): Boolean
    external fun sound(at: Long, to: ShortArray): Int
}

/** A file on the phone. */
class ChannelIo(private val channel: FileChannel, private val also: Closeable? = null) : MediaIo {
    override val size = channel.size()
    override fun read(to: ByteArray, n: Int) = channel.read(ByteBuffer.wrap(to, 0, n)).coerceAtLeast(0)
    override fun seek(to: Long): Long { channel.position(to); return to }
    override fun close() { channel.close(); also?.close() }

    companion object {
        fun of(file: File) = ChannelIo(FileInputStream(file).channel)
        fun of(context: Context, uri: Uri): ChannelIo? {
            val fd = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
            return ChannelIo(FileInputStream(fd.fileDescriptor).channel, fd)
        }
    }
}

/** A file on the server, fetched in parts as they are needed. The picture and the sound of one video read through the same one. */
class WebFile(private val client: OkHttpClient, private val url: String, val size: Long) {
    private val parts = object : LinkedHashMap<Long, ByteArray>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Long, ByteArray>) = size > KEEP
    }

    @Synchronized
    private fun part(n: Long): ByteArray = parts[n] ?: run {
        val end = minOf((n + 1) * PART, size) - 1
        client.newCall(Request.Builder().url(url).header("Range", "bytes=${n * PART}-$end").build()).execute().use { r ->
            val b = if (r.code == 206) r.body?.bytes() else null
            if (b == null || b.size.toLong() != end + 1 - n * PART) throw IOException("The server did not send the part asked for (${r.code}).")
            parts[n] = b
            b
        }
    }

    fun open() = object : MediaIo {
        private var at = 0L
        override val size get() = this@WebFile.size
        override fun read(to: ByteArray, n: Int): Int {
            if (at >= size) return 0
            val b = part(at / PART)
            val from = (at % PART).toInt()
            val take = minOf(n, b.size - from)
            b.copyInto(to, 0, from, from + take)
            at += take
            return take
        }
        override fun seek(to: Long): Long { at = to; return to }
        override fun close() {}
    }

    private companion object {
        const val PART = 512L shl 10
        const val KEEP = 32
    }
}

/** One track of a video, opened by the library. Used by one thread at a time. */
class Track private constructor(private var at: Long, private val io: MediaIo) : Closeable {
    val length: Double get() = Native.length(at)
    private var buffer: ByteBuffer? = null

    fun next(): Double = Native.next(at)
    fun hurry(on: Boolean) = Native.hurry(at, on)
    fun seek(to: Double) = Native.seek(at, to)
    fun sound(to: ShortArray): Int = Native.sound(at, to)

    /** The newest decoded picture, upright and no larger than [side] each way. [into] gives a bitmap of the size it comes out at. */
    fun draw(side: Int, into: (Int, Int) -> Bitmap = { w, h -> Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888) }): Bitmap? {
        val shown = Native.size(at)
        val (w, h) = (shown shr 32).toInt() to shown.toInt()
        val k = minOf(1.0, side.toDouble() / maxOf(w, h, 1))
        val bw = Math.round(w * k).toInt().coerceAtLeast(1)
        val bh = Math.round(h * k).toInt().coerceAtLeast(1)
        val b = buffer?.takeIf { it.capacity() >= bw * bh * 4 } ?: ByteBuffer.allocateDirect(bw * bh * 4).also { buffer = it }
        val got = Native.draw(at, b, bw, bh)
        if (got == 0L) return null
        val (gw, gh) = (got shr 32).toInt() to got.toInt()
        val out = into(gw, gh)
        b.position(0).limit(gw * gh * 4)
        out.copyPixelsFromBuffer(b)
        b.clear()
        return out
    }

    override fun close() {
        if (at != 0L) Native.close(at)
        at = 0
        io.close()
    }

    companion object {
        /** Null when the library can't open it either. */
        fun open(io: MediaIo, sound: Boolean = false, threads: Int = 1): Track? {
            val at = if (Native.ready) Native.open(io, io.size, sound, threads) else 0L
            if (at == 0L) { io.close(); return null }
            return Track(at, io)
        }
    }
}

/** The first picture of a video and its length in milliseconds, for files the phone can't read itself. */
fun softStill(io: MediaIo, side: Int): Pair<Bitmap, Long>? = Track.open(io)?.use { t ->
    if (t.next() < 0) return null
    t.draw(side)?.let { it to (t.length * 1000).toLong() }
}
