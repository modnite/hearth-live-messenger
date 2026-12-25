package org.hearth.messenger

import java.io.File
import kotlinx.coroutines.runBlocking
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.mockwebserver.SocketPolicy
import okio.Buffer
import org.hearth.messenger.data.ApiException
import org.hearth.messenger.data.PieceSource
import org.hearth.messenger.shots.TestHearthApp
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** Big files, sent in pieces to a server that is not always there. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = TestHearthApp::class)
class PiecesTest {
    private val film = ByteArray(200_000) { (it * 31 % 251).toByte() }
    private val kept = Buffer()
    private val asked = ArrayList<String>()
    private val server = MockWebServer()

    @After fun stop() = server.shutdown()

    private fun answer(body: String, status: Int = 200) = MockResponse().setResponseCode(status).setHeader("Content-Type", "application/json").setBody(body)

    /** [trouble] may answer instead of the server: a status, or 0 for an answer that gets lost after the bytes arrived. */
    private fun api(trouble: (what: String, n: Int) -> Int?) = (RuntimeEnvironment.getApplication() as TestHearthApp).let { app ->
        server.dispatcher = object : Dispatcher() {
            @Synchronized override fun dispatch(request: RecordedRequest): MockResponse {
                val what = "${request.method} ${request.path}"
                asked.add(what)
                val no = trouble(what, asked.size)
                if (no != null && no != 0) return answer("""{"error":"no"}""", no)
                val a = when {
                    what.startsWith("PUT") && what.endsWith("offset=${kept.size}") -> { kept.writeAll(request.body); answer("""{"received":${kept.size}}""") }
                    what.startsWith("PUT") -> answer("""{"error":"wrong place"}""", 409)
                    what == "POST /api/rooms/r/uploads" -> answer("""{"id":"u","chunk":65536}""")
                    what.endsWith("/finish") -> answer("""{"message":{"id":"m1","roomId":"r","userId":"a","body":"","createdAt":1}}""")
                    else -> answer("""{"received":${kept.size}}""")
                }
                return if (no == 0) a.setSocketPolicy(SocketPolicy.DISCONNECT_AFTER_REQUEST) else a
            }
        }
        server.start()
        app.store.server = server.url("/").toString().trimEnd('/')
        app.api.apply { retryStep = 1 }
    }

    @Test fun aFileArrivesWholeAndSaysHowFarItIs() = runBlocking {
        val seen = ArrayList<Long>()
        val file = File.createTempFile("film", ".mkv").apply { writeBytes(film) }
        assertEquals("m1", api { _, _ -> null }.uploadPieces("r", PieceSource(file), "film.mkv", "video/x-matroska") { done, total -> assertEquals(200_000L, total); seen.add(done) }!!.id)
        assertArrayEquals(film, kept.readByteArray())
        assertEquals(seen.sorted(), seen)
        assertEquals(200_000L, seen.last())
    }

    @Test fun itGoesOnAfterALostAnswerAndAServerThatWasAway() = runBlocking {
        val api = api { _, n -> mapOf(3 to 0, 5 to 503, 6 to 502)[n] }
        assertEquals("m1", api.uploadPieces("r", PieceSource(film), "film.mkv", "video/x-matroska")!!.id)
        assertArrayEquals(film, kept.readByteArray())
    }

    @Test fun anOldServerIsToldApart() = runBlocking {
        assertNull(api { what, _ -> if (what.endsWith("/uploads")) 404 else null }.uploadPieces("r", PieceSource(film), "f", "a/b"))
    }

    @Test fun aRefusalEndsIt() = runBlocking {
        val api = api { what, _ -> if (what.startsWith("PUT")) 403 else null }
        try { api.uploadPieces("r", PieceSource(film), "f", "a/b"); fail() } catch (e: ApiException) { assertEquals(403, e.status) }
        assertTrue(asked.last().startsWith("DELETE"))
    }

    @Test fun piecesCanBeAskedForAgain() {
        var opened = 0
        val s = PieceSource(film.size.toLong()) { opened++; film.inputStream() }
        assertArrayEquals(film.copyOfRange(0, 100), s.piece(0, 100))
        assertArrayEquals(film.copyOfRange(100, 200), s.piece(100, 100))
        assertArrayEquals(film.copyOfRange(100, 200), s.piece(100, 100))
        assertEquals(1, opened)
        assertArrayEquals(film.copyOfRange(50, 150), s.piece(50, 100))
        assertEquals(2, opened)
        assertArrayEquals(film.copyOfRange(199_950, 200_000), s.piece(199_950, 100))
    }
}
