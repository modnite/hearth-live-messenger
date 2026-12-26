package org.hearth.messenger.call

import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.hearth.messenger.data.Api
import org.hearth.messenger.data.ApiException
import org.hearth.messenger.data.CallDevice
import org.hearth.messenger.data.CallEncryption
import org.hearth.messenger.data.E2ee
import org.hearth.messenger.data.HearthJson
import org.hearth.messenger.data.SessionStore
import org.hearth.messenger.data.WrapDto
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** Phones in one chat, against a server that keeps a call's key the way Hearth's does. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class CallKeysTest {
    private val server = MockWebServer()
    private val devices = ConcurrentHashMap<String, String>()
    private val wraps = ConcurrentHashMap<String, JsonObject>()
    @Volatile private var keyId: String? = null
    @Volatile private var beforeClaim: () -> Unit = {}
    @Volatile private var failPolls = 0
    private val asked = java.util.concurrent.CopyOnWriteArrayList<String>()

    private inner class Phone(val id: String, giveUp: Long = 5_000, listed: Boolean = true) {
        val store = SessionStore(RuntimeEnvironment.getApplication()).apply { e2eeSecret = ""; server = this@CallKeysTest.server.url("/").toString().trimEnd('/') }
        // Every phone here shares one preference file, so its private key is made and put back by hand.
        private val secret = Base64.getEncoder().encodeToString(com.google.crypto.tink.subtle.X25519.generatePrivateKey())
        val api = Api(store, OkHttpClient())
        val e2ee = E2ee(store, api)
        val keys = CallKeys(api, e2ee, { id }, pollMs = 20, giveUpMs = giveUp)
        val publicKey: String
        init { mine(); publicKey = e2ee.devicePublicKey; if (listed) devices[id] = publicKey }
        fun mine() { store.e2eeSecret = secret }
        suspend fun join(e: CallEncryption? = now(id), chat: Boolean = false): ByteArray? { mine(); return keys.mediaKey(ROOM, e, chat) }
    }

    private fun now(device: String) = CallEncryption("call", keyId, wraps["$keyId/$device"]?.let { HearthJson.decodeFromJsonElement(WrapDto.serializer(), it) })

    private fun answer(device: String): MockResponse {
        val body = JsonObject(mapOf("keyId" to (keyId?.let { kotlinx.serialization.json.JsonPrimitive(it) } ?: JsonNull), "wrap" to (wraps["$keyId/$device"] ?: JsonNull)))
        return MockResponse().setBody(body.toString())
    }

    @Before fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                asked += "${request.method} ${request.path}"
                if (request.path == "/api/rooms/$ROOM/call/devices")
                    return MockResponse().setBody("""{"devices":[${devices.entries.joinToString(",") { """{"id":"${it.key}","publicKey":"${it.value}"}""" }}]}""")
                if (request.method == "GET" && request.requestUrl!!.encodedPath == "/api/rooms/$ROOM/call/key") {
                    if (failPolls > 0) { failPolls--; return MockResponse().setResponseCode(502) }
                    return answer(request.requestUrl!!.queryParameter("keyDevice")!!)
                }
                if (request.method == "POST" && request.path == "/api/rooms/$ROOM/call/key") {
                    beforeClaim()
                    val body = HearthJson.parseToJsonElement(request.body.readUtf8()).jsonObject
                    val id = body["keyId"]!!.jsonPrimitive.content
                    if (keyId == null) keyId = id
                    if (keyId == id) for (w in body["wraps"]!!.jsonArray) wraps["$id/${w.jsonObject["device"]!!.jsonPrimitive.content}"] = w.jsonObject
                    return answer(body["keyDevice"]!!.jsonPrimitive.content)
                }
                return MockResponse().setResponseCode(404)
            }
        }
        server.start()
    }

    @After fun stop() = server.shutdown()

    @Test fun `opens what another client wrapped`() {
        // Made with other libraries (cryptography and libsodium), after the spec.
        val phone = Phone("a")
        phone.store.e2eeSecret = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA="
        assertEquals("B6N8vBQgk8i3VdwbEOhstCY3StFqqFPtC9/AsrhtHHw=", phone.e2ee.devicePublicKey)
        val wrap = WrapDto(eph = "WGmv9FBUlzLLqu1eXfmzCm2jHLDldCutWtShp2jxpns=", n = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYX", ct = "XPDIGuU9uvQA9GuNIUJdkndEd9avPMsyTMleTDXbd5FczgpzPtS+gWvxTD7huvHv")
        val key = phone.e2ee.openCallKey("room-1", wrap)
        assertArrayEquals(ByteArray(32) { (100 + it).toByte() }, key)
        assertEquals("e3e16780becf", phone.e2ee.keyId(key!!))
        assertNull("a wrap is good for its own chat only", phone.e2ee.openCallKey("room-2", wrap))
    }

    @Test fun `the first one in makes the key and the others open it`() = runBlocking {
        val a = Phone("a"); val b = Phone("b")
        val made = a.join(CallEncryption("call"))!!
        assertEquals(32, made.size)
        assertEquals(a.e2ee.keyId(made), keyId)
        val opened = b.join()
        assertArrayEquals(made, opened)
        assertFalse("nothing more to ask when the wrap came with the token", asked.any { it.startsWith("GET") && "/call/key" in it })
    }

    @Test fun `whoever is slower takes the key of whoever was faster`() = runBlocking {
        val a = Phone("a"); val b = Phone("b")
        var first: ByteArray? = null
        beforeClaim = { beforeClaim = {}; runBlocking { first = a.join(CallEncryption("call")) }; b.mine() }
        assertArrayEquals(b.join(CallEncryption("call")), first)
    }

    @Test fun `someone without a wrap gets one from whoever is in the call`() = runBlocking {
        val a = Phone("a")
        val made = a.join(CallEncryption("call"))
        val late = Phone("late", listed = false)
        a.keys.handOver(ROOM, "000000000000", CallDevice("late", late.publicKey))
        a.keys.handOver("elsewhere", keyId!!, CallDevice("late", late.publicKey))
        assertNull(now("late").wrap)
        failPolls = 1
        val missing = now("late")
        a.keys.handOver(ROOM, keyId!!, CallDevice("late", late.publicKey))
        assertArrayEquals(made, late.join(missing))
    }

    @Test fun `after leaving nothing is handed over`() = runBlocking {
        val a = Phone("a"); val late = Phone("late", listed = false)
        a.join(CallEncryption("call"))
        a.keys.drop()
        a.keys.handOver(ROOM, keyId!!, CallDevice("late", late.publicKey))
        assertNull(now("late").wrap)
    }

    @Test fun `joining again keeps the key, or takes the new one`() = runBlocking {
        val a = Phone("a"); val b = Phone("b")
        val made = a.join(CallEncryption("call"))
        assertArrayEquals(made, a.join(CallEncryption("call", keyId)))
        keyId = null
        val next = b.join(CallEncryption("call"))
        assertFalse(made!!.contentEquals(next))
        assertArrayEquals(next, a.join())
    }

    @Test fun `a wrap that does not match its key id is not used`() = runBlocking {
        val a = Phone("a", giveUp = 300)
        val other = a.e2ee.wrapCallKey(ROOM, a.publicKey, ByteArray(32) { 7 })!!
        keyId = "0123456789ab"
        assertEquals("Couldn't get the key for this call. Try again.", refused { a.join(CallEncryption("call", keyId, other)) })
        assertTrue("it asked on in the meantime", asked.count { "/call/key?keyDevice=a" in it } > 3)
    }

    @Test fun `with nobody left to hand it over, a new key is made`() = runBlocking {
        val a = Phone("a")
        val made = a.join(CallEncryption("call", "0123456789ab")) // the server says keyId null when asked
        assertEquals(a.e2ee.keyId(made!!), keyId)
        assertNotNull(now("a").wrap)
    }

    @Test fun `a new phone that is not listed yet, and a bad device, do not stop the claim`() = runBlocking {
        devices["broken"] = "AAAA"
        val a = Phone("a", listed = false)
        val list = CompletableDeferred<List<CallDevice>?>(listOf(CallDevice("broken", "AAAA")))
        val made = a.keys.mediaKey(ROOM, CallEncryption("call"), false, list)
        a.keys.drop()
        assertArrayEquals(made, a.join())
        assertNull(now("broken").wrap)
        assertFalse(asked.any { it.endsWith("/call/devices") })
    }

    @Test fun `the server says how, but cannot open the calls of an encrypted chat`() = runBlocking {
        val a = Phone("a")
        assertNull(a.join(CallEncryption("none"), chat = false))
        assertNull("an older server, a chat without encryption", a.join(null, chat = false))
        val locked = "This call is end-to-end encrypted. Unlock the key first in Settings."
        assertEquals(locked, refused { a.join(CallEncryption("chat"), chat = false) })
        assertEquals("an older server, an encrypted chat", locked, refused { a.join(null, chat = true) })
        assertEquals(locked, refused { a.join(CallEncryption("none"), chat = true) })
        assertEquals("Update Hearth to join this call.", refused { a.join(CallEncryption("later")) })
        assertTrue(asked.isEmpty())
    }

    @Test fun `the token is asked for with this phone's key`() = runBlocking {
        val a = Phone("a")
        val got = CompletableDeferred<String>()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (!got.isCompleted) { got.complete(request.body.readUtf8()); return MockResponse().setBody("""{"url":"u","token":"t","room":"r","encryption":{"mode":"call","keyId":null}}""") }
                return MockResponse().setResponseCode(426).setBody("""{"error":"Update Hearth."}""")
            }
        }
        val token = a.api.callToken(ROOM, "a", a.publicKey)
        assertEquals(CallEncryption("call"), token.encryption)
        assertEquals("""{"device":"a","callKeys":1,"keyDevice":"a","publicKey":"${a.publicKey}"}""", got.await())
        try { a.api.callToken(ROOM, "a", a.publicKey); fail() } catch (e: ApiException) { assertEquals(426, e.status); assertEquals("Update Hearth.", e.message) }
    }

    private suspend fun refused(what: suspend () -> Any?): String? = try { what(); null } catch (e: IllegalStateException) { e.message }

    private companion object { const val ROOM = "room-1" }
}
