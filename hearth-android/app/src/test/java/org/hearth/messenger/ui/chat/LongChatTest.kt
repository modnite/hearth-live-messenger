package org.hearth.messenger.ui.chat

import org.hearth.messenger.HearthApp
import org.hearth.messenger.MissedNotificationsTest
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.test.swipe
import androidx.compose.ui.unit.dp
import androidx.navigation.compose.rememberNavController
import androidx.test.core.app.ApplicationProvider
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.hearth.messenger.data.Held
import org.hearth.messenger.data.Message
import org.hearth.messenger.ui.chat.ShowInChat
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.chat.HearthChatScreen
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Reading a chat of 2000 messages: a part of it is held, more comes in on the way, and nothing jumps when a part comes or goes. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = MissedNotificationsTest.App::class)
class LongChatTest {
    private val app = ApplicationProvider.getApplicationContext<HearthApp>()
    private val server = MockWebServer()
    private val all = 2000L

    private fun message(n: Long) = """{"id":"m$n","roomId":"a","userId":"mira","body":"#$n ${"early train ".repeat((n % 7).toInt())}","createdAt":${n * 1000}}"""

    @Before fun serve() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val url = request.requestUrl!!
                val json = { body: String -> MockResponse().setHeader("content-type", "application/json").setBody(body) }
                if (url.encodedPath == "/api/rooms") return json("""{"rooms":[{"id":"a","kind":"dm","members":[{"id":"mira","username":"mira","displayName":"Mira"}]}]}""")
                if (url.encodedPath != "/api/rooms/a/messages") return MockResponse().setResponseCode(404)
                val n = url.queryParameter("limit")?.toLong() ?: 50
                val after = url.queryParameter("after")?.toLong()
                val around = url.queryParameter("around")?.drop(1)?.toLong()
                val range = when {
                    after != null -> (after / 1000 + 1)..minOf(after / 1000 + n, all)
                    around != null -> maxOf(1, around - n / 2)..minOf(around + n / 2, all)
                    else -> minOf(all, ((url.queryParameter("before")?.toLong() ?: Long.MAX_VALUE) - 1) / 1000).let { maxOf(1, it - n + 1)..it }
                }
                return json("""{"messages":[${range.joinToString(",") { message(it) }}],"older":${range.first > 1},"newer":${range.last < all}}""")
            }
        }
        server.start()
        app.store.server = server.url("/").toString().trimEnd('/')
        app.store.userId = "me"
        app.client.cookieJar.saveFromResponse(
            server.url("/"), listOf(okhttp3.Cookie.Builder().name("hearth_session").value("s").domain(server.hostName).expiresAt(Long.MAX_VALUE).build()),
        )
        kotlinx.coroutines.runBlocking { app.repo.refreshAll() }
    }

    // Kept beside the other screen tests: run before the plain ones, it leaves the picture tests waiting for ever.
    @After fun stop() {
        app.realtime.stop(); app.repo.onBackground(); runCatching { server.shutdown() }
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
        androidx.compose.runtime.snapshots.Snapshot.sendApplyNotifications()
    }

    /** The numbers of the messages in view, and where each one is. */
    private fun ComposeUiTest.view(): Map<Long, Float> =
        onAllNodes(hasText("#", substring = true)).fetchSemanticsNodes().mapNotNull { node ->
            val text = node.config.getOrElseNullable(androidx.compose.ui.semantics.SemanticsProperties.Text) { null }?.firstOrNull()?.text ?: return@mapNotNull null
            Regex("#(\\d+)").find(text)?.let { it.groupValues[1].toLong() to node.positionInRoot.y }
        }.toMap()

    private fun held() = app.repo.heldFlow("a").value

    /** One finger's pull over [dy] without a fling, and what moved against it. Loads are given time to come in. */
    private fun ComposeUiTest.pull(dy: Float) {
        val before = view()
        onRoot().performTouchInput { swipe(Offset(centerX, centerY - dy / 2), Offset(centerX, centerY + dy / 2), 400) }
        repeat(6) { waitForIdle(); Thread.sleep(8) }
        val after = view()
        val both = before.keys intersect after.keys
        assertTrue("nothing that was in view still is: $before -> $after", both.isNotEmpty())
        for (n in both) assertTrue("#$n went the wrong way or too far: ${before[n]} -> ${after[n]} for $dy", ((after.getValue(n) - before.getValue(n)) / dy) in 0.0f..1.9f)
        assertTrue(held().shown.size <= Held.KEEP)
    }

    @Test fun `reading up and down a long chat`() = runComposeUiTest {
        setContent { Box(Modifier.size(360.dp, 780.dp)) { HearthTheme { HearthChatScreen(rememberNavController(), "a") } } }
        waitUntil(timeoutMillis = 10_000) { all in view() }
        var n = 0
        while (held().shown.first().createdAt > 1_500_000) { pull(700f); n += 1; assertTrue("stuck", 900 > n) }
        assertTrue(held().inPast)
        // one that comes now waits at the end
        val there = view()
        app.repo.applySent(Message(id = "m2001", roomId = "a", userId = "mira", body = "#2001", createdAt = 2_001_000))
        waitForIdle()
        assertEquals(there, view())
        n = 0
        while (held().inPast) { pull(-700f); n += 1; assertTrue("stuck", 900 > n) }
        // the arrow, from far back
        kotlinx.coroutines.runBlocking { repeat(6) { app.repo.loadOlder("a") } }
        ShowInChat.asked.value = ShowInChat.Ask("a", "m300")
        waitUntil(timeoutMillis = 10_000) { 300L in view() }
        assertTrue(held().inPast)
        onNodeWithText("↓").performClick()
        waitUntil(timeoutMillis = 10_000) { 2001L in view() }
        assertTrue(!held().inPast)
    }
}
