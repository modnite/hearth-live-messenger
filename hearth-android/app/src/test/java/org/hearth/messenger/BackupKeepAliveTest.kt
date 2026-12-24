package org.hearth.messenger

import android.content.Intent
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.MutableStateFlow
import org.hearth.messenger.data.BackupActivity
import org.hearth.messenger.data.BackupKeepAlive
import org.hearth.messenger.data.BackupKeepAliveService
import org.hearth.messenger.shots.TestHearthApp
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config

/** Android ends the app when a service started for the foreground stops before it called startForeground (crash report of 1 December). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = TestHearthApp::class)
class BackupKeepAliveTest {
    private val app get() = ApplicationProvider.getApplicationContext<HearthApp>()
    private val started = mutableListOf<ServiceController<BackupKeepAliveService>>()

    @Suppress("UNCHECKED_CAST")
    private fun backup(now: BackupActivity?) {
        val f = app.backup.javaClass.getDeclaredField("_activity").apply { isAccessible = true }
        (f.get(app.backup) as MutableStateFlow<BackupActivity?>).value = now
        shadowOf(android.os.Looper.getMainLooper()).idle()
    }

    /** Android delivers the start the app asked for. */
    private fun deliver(): BackupKeepAliveService {
        val intent: Intent? = shadowOf(app).nextStartedService
        assertNotNull("a start was asked for", intent)
        return Robolectric.buildService(BackupKeepAliveService::class.java, intent).create().startCommand(0, 1).also { started += it }.get()
    }

    @After fun end() { backup(null); started.forEach { it.destroy() } }

    @Test fun reachesTheForegroundWhenTheBackupIsAlreadyOver() {
        backup(BackupActivity(false, "Sending", true))
        BackupKeepAlive.onLeft(app)
        backup(null)
        val s = shadowOf(deliver())
        assertEquals("in the foreground first", BackupKeepAliveService.ID, s.lastForegroundNotificationId)
        assertEquals("then gone", 1, s.stopSelfId)
    }

    @Test fun comingBackBeforeTheServiceIsThereDoesNotStopItTooEarly() {
        backup(BackupActivity(false, "Sending", true))
        BackupKeepAlive.onLeft(app)
        BackupKeepAlive.onReturned(app)
        assertNull("not stopped while Android still has to start it", shadowOf(app).nextStoppedService)
        val s = shadowOf(deliver())
        assertEquals(BackupKeepAliveService.ID, s.lastForegroundNotificationId)
        assertEquals(1, s.stopSelfId)
    }

    @Test fun staysWhileTheAppIsAwayAndGoesWhenItReturns() {
        backup(BackupActivity(false, "Sending", true))
        BackupKeepAlive.onLeft(app)
        BackupKeepAlive.onReturned(app)
        BackupKeepAlive.onLeft(app) // away again before the first start arrived
        assertFalse(stoppedOnArrival())
        assertFalse(stoppedOnArrival())
        BackupKeepAlive.onReturned(app)
        assertEquals(BackupKeepAliveService::class.java.name, shadowOf(app).nextStoppedService?.component?.className)
    }

    private fun stoppedOnArrival() = shadowOf(deliver()).stopSelfId != 0
}
