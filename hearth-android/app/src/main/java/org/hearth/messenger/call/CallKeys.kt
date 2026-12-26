package org.hearth.messenger.call

import java.security.SecureRandom
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.hearth.messenger.data.Api
import org.hearth.messenger.data.ApiException
import org.hearth.messenger.data.CallDevice
import org.hearth.messenger.data.CallEncryption
import org.hearth.messenger.data.CallKeyNow
import org.hearth.messenger.data.E2ee
import org.hearth.messenger.data.WrapDto

/**
 * The key a call is sealed with. Every call has its own, whether its chat is encrypted or not: the first device in makes it and wraps it to the
 * devices of everyone in the chat, and the server only ever holds those wraps. It lives in memory while I am in the call and is never logged.
 */
class CallKeys(
    private val api: Api,
    private val e2ee: E2ee,
    private val device: () -> String,
    private val pollMs: Long = 500,
    private val giveUpMs: Long = 10_000,
) {
    private class Held(val roomId: String, val keyId: String, val key: ByteArray)

    @Volatile private var held: Held? = null
    private val random = SecureRandom()

    fun drop() { held = null }

    /**
     * What to seal the call's media with, as the server said beside the token; null when the call is not sealed. Fails rather than going on without
     * a key. [chatEncrypted] counts only for a server that says nothing. [devices] may already be on their way, for whoever starts the call.
     */
    suspend fun mediaKey(roomId: String, encryption: CallEncryption?, chatEncrypted: Boolean, devices: Deferred<List<CallDevice>?>? = null): ByteArray? {
        // An encrypted chat's calls stay encrypted whatever the server says.
        val mode = (encryption?.mode ?: "none").let { if (it == "none" && chatEncrypted) "chat" else it }
        if (mode != "call") drop()
        return when (mode) {
            "none" -> null
            "chat" -> e2ee.mediaKey(roomId) ?: error("This call is end-to-end encrypted. Unlock the key first in Settings.")
            "call" -> callKey(roomId, CallKeyNow(encryption?.keyId, encryption?.wrap), devices)
            else -> error("Update Hearth to join this call.")
        }
    }

    private suspend fun callKey(roomId: String, first: CallKeyNow, devices: Deferred<List<CallDevice>?>?): ByteArray = withTimeoutOrNull(giveUpMs) {
        var now = first
        var early = devices
        var key = take(roomId, now)
        while (key == null) {
            if (now.keyId == null) {
                now = claim(roomId, early)
                early = null
            } else {
                delay(pollMs)
                now = ask(roomId) ?: continue
            }
            key = take(roomId, now)
            if (key == null && now.keyId == null) delay(pollMs)
        }
        key
    } ?: error("Couldn't get the key for this call. Try again.")

    /** The key that counts, when I hold it or can open its wrap. */
    private fun take(roomId: String, now: CallKeyNow): ByteArray? {
        val id = now.keyId ?: return null
        held?.let { if (it.roomId == roomId && it.keyId == id) return it.key }
        val key = now.wrap?.let { e2ee.openCallKey(roomId, it) } ?: return null
        if (key.size != 32 || e2ee.keyId(key) != id) return null
        held = Held(roomId, id, key)
        return key
    }

    /** Null when the server could not be reached this time. */
    private suspend fun ask(roomId: String): CallKeyNow? = try {
        api.callKey(roomId, device())
    } catch (e: ApiException) {
        if (e.status in 400..499) throw e
        null
    }

    private suspend fun claim(roomId: String, early: Deferred<List<CallDevice>?>?): CallKeyNow {
        val key = ByteArray(32).also { random.nextBytes(it) }
        val id = e2ee.keyId(key)
        val known = early?.await() ?: api.callDevices(roomId)
        // Asked for before the token, the list can miss this phone when it is new.
        val all = if (known.any { it.id == device() }) known else known + CallDevice(device(), e2ee.devicePublicKey)
        val wraps = withContext(Dispatchers.Default) { all.mapNotNull { d -> e2ee.wrapCallKey(roomId, d.publicKey, key)?.let { d.id to it } } }
        // Held from here on: someone may ask me for it before the answer is in.
        held = Held(roomId, id, key)
        val now = api.callKeyClaim(roomId, device(), id, wraps)
        if (now.keyId != id) drop() // someone was faster
        return now
    }

    /** A device in the call has no wrap of its key: it gets one from me, if that is the key I hold. */
    suspend fun handOver(roomId: String, keyId: String, to: CallDevice) {
        val mine = held?.takeIf { it.roomId == roomId && it.keyId == keyId } ?: return
        val wrap: WrapDto = withContext(Dispatchers.Default) { e2ee.wrapCallKey(roomId, to.publicKey, mine.key) } ?: return
        try {
            api.callKeyClaim(roomId, device(), keyId, listOf(to.id to wrap))
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            android.util.Log.w("Call", "the call's key could not be handed over (${e.status})")
        }
    }
}
