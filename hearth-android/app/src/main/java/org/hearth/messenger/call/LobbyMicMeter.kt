package org.hearth.messenger.call

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlin.math.log10
import kotlin.math.sqrt

/**
 * The microphone level before joining a call. Until the call connects there is no call audio track to measure, so the pre-call
 * screen listens on its own for a moment: 16 kHz mono, about 20 readings a second, nothing kept or sent. It must be stopped
 * before joining, so the call gets the microphone to itself.
 */
class LobbyMicMeter(private val scope: CoroutineScope) {
    private val _level = MutableStateFlow(0f)
    /** 0..1: quiet room about 0.1, speaking about 0.5 to 0.8. */
    val level: StateFlow<Float> = _level
    private var job: Job? = null
    private var record: AudioRecord? = null

    /** Starts listening; needs RECORD_AUDIO (the call screen asked for it before the lobby opened). */
    @SuppressLint("MissingPermission")
    fun start() {
        if (job != null) return
        val rate = 16_000
        val min = AudioRecord.getMinBufferSize(rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        if (min <= 0) return
        val r = runCatching { AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, maxOf(min, rate / 10 * 2)) }.getOrNull() ?: return
        if (r.state != AudioRecord.STATE_INITIALIZED) { r.release(); return }
        record = r
        runCatching { r.startRecording() }.onFailure { stop(); return }
        job = scope.launch(Dispatchers.IO) {
            val buf = ShortArray(rate / 20)
            var shown = 0f
            while (isActive) {
                val n = r.read(buf, 0, buf.size)
                if (n < 0) break // the microphone was taken away: asking again would go round without a pause
                if (n == 0) { kotlinx.coroutines.delay(50); continue }
                shown = smooth(shown, levelOf(buf, n))
                _level.value = shown
            }
        }
    }

    fun stop() {
        job?.cancel(); job = null
        record?.let { runCatching { it.stop() }; it.release() }
        record = null
        _level.value = 0f
    }

    companion object {
        /** RMS of 16-bit samples as 0..1 on a decibel scale: -60 dBFS and below is 0, 0 dBFS is 1. */
        fun levelOf(samples: ShortArray, n: Int): Float {
            if (n <= 0) return 0f
            var sum = 0.0
            for (i in 0 until n) { val s = samples[i] / 32768.0; sum += s * s }
            val rms = sqrt(sum / n)
            if (rms <= 1e-6) return 0f
            val db = 20 * log10(rms)
            return ((db + 60) / 60).toFloat().coerceIn(0f, 1f)
        }

        /** Rises at once, falls gently, so the bar reads like a meter rather than flickering. */
        fun smooth(previous: Float, now: Float): Float = if (now >= previous) now else previous * 0.8f + now * 0.2f
    }
}
