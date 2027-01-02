package org.hearth.messenger

import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.hearth.messenger.data.NativeEvent
import org.hearth.messenger.data.PushPayload
import org.hearth.messenger.notify.NotifyPump
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger

/** The message is there soon after its notification, also when the live connection has died without a word. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = MissedNotificationsTest.App::class)
class LateMessagesTest {
    private val app = ApplicationProvider.getApplicationContext<HearthApp>()
    private val server = MockWebServer()
    private val sockets = CopyOnWriteArrayList<WebSocket>()
    private val pings = AtomicInteger()
    private val roomsAnswered = AtomicInteger()
    @Volatile private var answersPings = false
    @Volatile private var roomsTakeMs = 0L
    @Volatile private var messages = ""

    private fun message(id: String, at: Long) =
        """{"id":"$id","roomId":"a","userId":"mira","body":"$id","createdAt":$at}"""

    @Before fun serve() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.path.orEmpty()
                val json = { body: String -> MockResponse().setHeader("content-type", "application/json").setBody(body) }
                return when {
                    path.startsWith("/ws") -> MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                        override fun onOpen(webSocket: WebSocket, response: Response) {
                            webSocket.send("""{"t":"ready","online":[],"calls":[]}""")
                            sockets.add(webSocket)
                        }
                        override fun onMessage(webSocket: WebSocket, text: String) {
                            if (""""ping"""" in text) { pings.incrementAndGet(); if (answersPings) webSocket.send("""{"t":"pong"}""") }
                        }
                    })
                    path.startsWith("/api/rooms/a/messages") -> json("""{"messages":[$messages]}""")
                    path == "/api/rooms" -> { Thread.sleep(roomsTakeMs); roomsAnswered.incrementAndGet(); json("""{"rooms":[{"id":"a"}]}""") }
                    else -> MockResponse().setResponseCode(404)
                }
            }
        }
        server.start()
        app.store.server = server.url("/").toString().trimEnd('/')
        app.store.userId = "me"
        app.client.cookieJar.saveFromResponse(
            server.url("/"), listOf(okhttp3.Cookie.Builder().name("hearth_session").value("s").domain(server.hostName).expiresAt(Long.MAX_VALUE).build()),
        )
        app.realtime.start()
        until("the first connection") { app.realtime.connected.value && sockets.size == 1 }
    }

    @After fun stop() { app.realtime.stop(); app.repo.onBackground(); runCatching { server.shutdown() } }

    /** Lets the app's clock and the real network both move on. */
    private fun until(what: String, seconds: Int = 15, done: () -> Boolean) {
        val end = System.nanoTime() + seconds * 1_000_000_000L
        while (!done()) {
            assertTrue("waited too long for $what", System.nanoTime() < end)
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(50))
            Thread.sleep(50)
        }
    }

    private fun shown() = app.repo.heldFlow("a").value.shown.map { it.id }
    private fun notified(at: Long) =
        NotifyPump.handle(app, NativeEvent(at, createdAt = at, payload = PushPayload(title = "Mira", body = "hi", roomId = "a", tag = "a")))

    @Test fun `a notification brings its message when the live connection is dead`() {
        messages = message("m1", 10_000)
        notified(10_001)
        until("the message") { shown() == listOf("m1") }
        until("a new connection") { sockets.size == 2 }
    }

    @Test fun `a working connection is left alone`() {
        messages = message("m1", 10_000)
        sockets[0].send("""{"t":"message","message":${message("m1", 10_000)}}""")
        until("the live message") { shown() == listOf("m1") }
        notified(10_001)
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(5)); Thread.sleep(500)
        assertEquals(1, sockets.size)
    }

    @Test fun `opening a chat again brings what it missed`() {
        sockets[0].send("""{"t":"message","message":${message("m1", 10_000)}}""")
        until("the live message") { shown() == listOf("m1") }
        messages = message("m1", 10_000) + "," + message("m2", 20_000)
        app.repo.enterRoom("a")
        until("the missed message") { shown() == listOf("m1", "m2") }
    }

    @Test fun `a slow list of chats does not hold up live messages`() {
        until("the chats") { app.repo.rooms.value.isNotEmpty() }
        roomsTakeMs = 5_000
        app.realtime.renew()
        until("the second connection") { sockets.size == 2 }
        sockets[1].send("""{"t":"message","message":${message("m1", 10_000)}}""")
        until("the live message", seconds = 3) { shown() == listOf("m1") }
        until("the slow list", seconds = 12) { roomsAnswered.get() == 2 }
        Thread.sleep(500); shadowOf(Looper.getMainLooper()).idle()
        assertEquals("m1", app.repo.room("a")?.lastMessage?.id)
    }

    @Test fun `coming back to the app finds out that the connection is dead`() {
        app.repo.onForeground()
        until("a new connection") { sockets.size == 2 }
        assertTrue(pings.get() >= 1)
    }

    @Test fun `coming back to the app keeps a connection that answers`() {
        answersPings = true
        app.repo.onForeground()
        until("the ping") { pings.get() == 1 }
        Thread.sleep(300)
        shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(6)); Thread.sleep(500)
        assertEquals(1, sockets.size)
    }
}
