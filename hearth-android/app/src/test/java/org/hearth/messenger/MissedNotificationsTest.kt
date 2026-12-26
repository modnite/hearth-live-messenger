package org.hearth.messenger

import android.Manifest
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import androidx.core.app.NotificationCompat
import androidx.test.core.app.ApplicationProvider
import org.hearth.messenger.data.NativeEvent
import org.hearth.messenger.data.PushPayload
import org.hearth.messenger.notify.NotifyPump
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Which messages end up in the notification shade (che, Dec 26: older ones showed, newer ones didn't). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = MissedNotificationsTest.App::class)
class MissedNotificationsTest {
    class App : HearthApp() {
        override fun onCreate() {
            runCatching { androidx.work.WorkManager.initialize(this, androidx.work.Configuration.Builder().build()) } // stays set up between tests
            super.onCreate()
        }
    }

    private val app = ApplicationProvider.getApplicationContext<HearthApp>()
    private val shade = app.getSystemService(NotificationManager::class.java)
    private var id = 0L

    private fun event(room: String, text: String) =
        NativeEvent(++id, createdAt = 1_000 * id, payload = PushPayload(title = "Mira", body = text, roomId = room, tag = room))
    private fun callOver(room: String) = NativeEvent(++id, kind = "cancel", payload = PushPayload(roomId = room, tag = "call-$room"))
    private fun posted(room: String): Notification? = shade.activeNotifications.firstOrNull { it.tag == room }?.notification
    private fun lines(room: String) =
        NotificationCompat.MessagingStyle.extractMessagingStyleFromNotification(posted(room)!!)!!.messages.map { it.text.toString() to it.timestamp }

    @Before fun allow() { shadowOf(app as Application).grantPermissions(Manifest.permission.POST_NOTIFICATIONS) }
    @After fun clean() { app.repo.onBackground(); app.notifier.cancelAll() }

    @Test fun `a message during a floating call joins the older one`() {
        NotifyPump.handle(app, event("a", "older"))
        app.repo.appVisible = true // what the floating call window does
        NotifyPump.handle(app, event("a", "newer"))
        assertEquals(listOf("older" to 1_000L, "newer" to 2_000L), lines("a"))
    }

    @Test fun `the end of a call leaves the chat's messages alone`() {
        NotifyPump.handle(app, event("a", "call me back"))
        app.callNotifier.ring("a", "Mira")
        NotifyPump.handle(app, callOver("a"))
        assertNotNull(posted("a"))
        assertNull(posted("call:a"))
    }

    @Test fun `the chat on the screen stays quiet, the others don't`() {
        app.repo.appVisible = true
        app.repo.shown("a")
        NotifyPump.handle(app, event("a", "seen"))
        NotifyPump.handle(app, event("b", "not seen"))
        assertNull(posted("a"))
        assertNotNull(posted("b"))
        app.repo.hidden("a")
        NotifyPump.handle(app, event("a", "put away"))
        assertNotNull(posted("a"))
    }

    @Test fun `swiped lines don't come back`() {
        NotifyPump.handle(app, event("a", "old"))
        posted("a")!!.deleteIntent.send()
        shadowOf(android.os.Looper.getMainLooper()).idle()
        NotifyPump.handle(app, event("a", "new"))
        assertEquals(listOf("new"), lines("a").map { it.first })
    }
}
