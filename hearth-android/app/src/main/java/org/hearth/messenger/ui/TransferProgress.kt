package org.hearth.messenger.ui

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.mutableStateMapOf

/**
 * Sends byte counts to the main thread at most every [intervalMs], so a transfer on a
 * socket thread never changes Compose state directly and never wakes the UI per write.
 * Counts only move forwards. [close] delivers whatever is still queued, because the last
 * chunk is the one a bar must not miss.
 */
class ProgressRelay(private val intervalMs: Long = 80L, private val onProgress: (done: Long, total: Long) -> Unit) {
    private val handler = Handler(Looper.getMainLooper())
    private val lock = Any()
    private var latestDone = 0L
    private var latestTotal = 0L
    private var queued = false
    private var lastPostedAt = 0L
    private val tick = Runnable { flush() }

    fun report(done: Long, total: Long) {
        val post: Boolean
        synchronized(lock) {
            latestDone = done
            latestTotal = total
            val now = SystemClock.uptimeMillis()
            post = !queued && now - lastPostedAt >= intervalMs
            if (post) {
                queued = true
                lastPostedAt = now
            }
        }
        if (post) handler.post(tick)
    }

    /** Delivers what is left, then stops. Safe to call when nothing was reported. */
    fun close() {
        handler.removeCallbacks(tick)
        synchronized(lock) {
            queued = false
            if (latestDone <= 0L && latestTotal <= 0L) return
        }
        flush()
    }

    private fun flush() {
        val done: Long
        val total: Long
        synchronized(lock) {
            queued = false
            done = latestDone
            total = latestTotal
        }
        onProgress(done, total)
    }
}

/**
 * Downloads in flight, by attachment id, so the bubble that started one can draw its own
 * bar. Only touched on the main thread: [start] and [finish] from a UI coroutine, counts
 * through a [ProgressRelay].
 */
object Transfers {
    /** [total] is 0 when the server did not say how large the file is. */
    data class Transfer(val done: Long, val total: Long)

    val downloads = mutableStateMapOf<String, Transfer>()

    fun start(id: String): ProgressRelay {
        downloads[id] = Transfer(0L, 0L)
        return ProgressRelay { done, total ->
            val current = downloads[id] ?: Transfer(0L, 0L)
            downloads[id] = Transfer(maxOf(current.done, done), if (total > 0L) total else current.total)
        }
    }

    fun finish(id: String) {
        downloads.remove(id)
    }
}
