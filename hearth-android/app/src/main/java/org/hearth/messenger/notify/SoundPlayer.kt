package org.hearth.messenger.notify

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.SoundPool
import org.hearth.messenger.R
import kotlinx.coroutines.launch
import org.hearth.messenger.hearth

/**
 * Hearth Live Messenger's small sounds inside a chat: a message coming in, one you send, someone starting to type. They follow the notification volume and
 * the phone's silent and vibrate modes, stay quiet during a call, and all go off together with the Sounds switch in the settings.
 */
class SoundPlayer(private val context: Context) {
    enum class Kind { In, Out, Typing, End }

    private val pool = SoundPool.Builder().setMaxStreams(2).setAudioAttributes(
        AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_COMMUNICATION_INSTANT).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build(),
    ).build()
    private val ids = mapOf(
        Kind.In to pool.load(context, R.raw.chat_in, 1),
        Kind.Out to pool.load(context, R.raw.chat_out, 1),
        Kind.Typing to pool.load(context, R.raw.chat_typing, 1),
        Kind.End to pool.load(context, R.raw.call_end, 1),
    )
    private var someoneTyping = false
    private var lastTyping = 0L

    /** Someone in the open chat started or stopped typing: one sound when they start, and none again until 10 s without typing. */
    fun typing(on: Boolean) {
        val now = System.currentTimeMillis()
        if (on && now - lastTyping >= 10_000) play(Kind.Typing)
        if (on || someoneTyping) lastTyping = now
        someoneTyping = on
    }

    fun play(kind: Kind) {
        val app = context.hearth
        if (!app.prefs.soundsOn.value) return
        val audio = context.getSystemService(AudioManager::class.java)
        if (audio.ringerMode != AudioManager.RINGER_MODE_NORMAL) return
        if (kind != Kind.End && app.callController?.state?.value?.phase.let { it != null && it != org.hearth.messenger.call.Phase.Idle }) return
        val stream = ids[kind]?.let { pool.play(it, 0.7f, 0.7f, 1, 0, 1f) }
        android.util.Log.d("ChatSound", "$kind stream=$stream")
    }

    // ------------------------------------------------------------------ the nudge: the classic sound, fetched from your own server once and kept
    // The file name carries a version: an older, much quieter nudge.mp3 may be sitting in the cache and would otherwise be kept for ever.
    private val nudgeFile = java.io.File(context.cacheDir, "nudge-v2.mp3").also { java.io.File(context.cacheDir, "nudge.mp3").delete() }
    /** The nudge sounds playing now, with when each started. A sound that never reports its end (cut off by a call's audio focus, say) must not count for ever. */
    private val nudgePlayers = java.util.concurrent.CopyOnWriteArrayList<Pair<android.media.MediaPlayer, Long>>()
    private var lastNudgeAt = 0L
    @Volatile private var fetching = false

    private fun dropNudge(player: android.media.MediaPlayer) {
        nudgePlayers.removeAll { it.first === player }
        runCatching { player.release() }
    }

    /** Play the nudge sound (the same file the web app plays). The first time it is downloaded; until then a nudge is silent. */
    fun nudge(loud: Boolean = false) {
        val app = context.hearth
        if (!app.prefs.soundsOn.value) return
        if (context.getSystemService(AudioManager::class.java).ringerMode != AudioManager.RINGER_MODE_NORMAL) return
        if (!nudgeFile.exists() || nudgeFile.length() == 0L) { fetchNudge(); return }
        val now = System.currentTimeMillis()
        // A flood of nudges (an autoclicker once sent thousands) is one sound at a time, not a wall of them; and a sound stuck for over three
        // seconds is let go, so a stuck one can never silence the next nudges.
        for ((p, started) in nudgePlayers) if (now - started > 3000) dropNudge(p)
        if (now - lastNudgeAt < 600 || nudgePlayers.size >= 3) return
        lastNudgeAt = now
        runCatching {
            val player = android.media.MediaPlayer()
            nudgePlayers.add(player to now)
            // Loud: in a call the nudge is how someone finds a phone put down in the house, so it is played as an alarm (the loudspeaker, over the call).
            player.setAudioAttributes(AudioAttributes.Builder().setUsage(if (loud) AudioAttributes.USAGE_ALARM else AudioAttributes.USAGE_NOTIFICATION_COMMUNICATION_INSTANT).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
            player.setDataSource(nudgeFile.absolutePath)
            player.setOnCompletionListener { dropNudge(it) }
            player.setOnErrorListener { mp, what, extra -> android.util.Log.w("NudgeSound", "player error $what/$extra"); dropNudge(mp); true }
            player.setVolume(1f, 1f)
            player.setOnPreparedListener { it.start() }
            player.prepareAsync()
        }.onFailure { android.util.Log.w("NudgeSound", "could not play: $it") }
    }

    /** Get the sound ready ahead of the first nudge (called once signed in). */
    fun fetchNudge() {
        if (fetching || nudgeFile.exists()) return
        fetching = true
        val app = context.hearth
        app.scope.launch(kotlinx.coroutines.Dispatchers.IO) {
            runCatching {
                val request = okhttp3.Request.Builder().url(app.store.server + "/assets/sounds/nudge.mp3").build()
                app.client.newCall(request).execute().use { r ->
                    if (r.isSuccessful) r.body?.bytes()?.takeIf { it.size > 1000 }?.let { nudgeFile.writeBytes(it) }
                    android.util.Log.d("NudgeSound", "fetch ${request.url} -> ${r.code}, saved=${nudgeFile.exists()}")
                }
            }.onFailure { android.util.Log.w("NudgeSound", "fetch failed: $it") }
            // Every nudge asks again while there is no sound: once a minute is enough.
            if (!nudgeFile.exists()) kotlinx.coroutines.delay(60_000)
            fetching = false
        }
    }
}
