package org.hearth.messenger.ui

import android.content.Context
import android.speech.tts.TextToSpeech
import java.util.Locale

/**
 * Reads messages through the phone's own speech engine.
 *
 * QUEUE_ADD is the rule the owner asked for: the sentence being spoken finishes, everything that
 * arrives meanwhile waits behind it in order, and nothing is cut off.
 */
class Reader(context: Context) {
    private var engine: TextToSpeech? = null
    private var ready = false
    private var waiting: String? = null
    private var seq = 0

    init {
        engine = TextToSpeech(context.applicationContext) { status ->
            if (status == TextToSpeech.SUCCESS) {
                engine?.language = Locale.getDefault()
                ready = true
                val queued = waiting
                waiting = null
                if (queued != null) say(queued)
            }
        }
    }

    fun say(text: String) {
        if (text.isBlank()) return
        val t = engine
        if (!ready || t == null) {
            waiting = text
            return
        }
        t.speak(text, TextToSpeech.QUEUE_ADD, null, "hearth-" + seq++)
    }

    fun hush() {
        waiting = null
        engine?.stop()
    }

    fun close() {
        engine?.stop()
        engine?.shutdown()
        engine = null
        ready = false
        waiting = null
    }
}
