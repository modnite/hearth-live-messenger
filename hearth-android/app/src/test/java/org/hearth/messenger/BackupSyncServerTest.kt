package org.hearth.messenger

import android.os.Looper
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.hearth.messenger.data.BackupSync
import org.hearth.messenger.data.E2eeStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The app without the manifest's startup providers, which Robolectric does not run. */
class ServerTestApp : HearthApp() {
    override fun onCreate() {
        if (!androidx.work.WorkManager.isInitialized()) androidx.work.WorkManager.initialize(this, androidx.work.Configuration.Builder().build())
        super.onCreate()
    }
}

/**
 * Against a real Hearth server, where the desktop has just left a backup (hearth-core's `the_phone_and_the_desktop_share_one_backup`, step
 * "leave"). Skipped without HEARTH_TEST_SERVER, HEARTH_TEST_USER, HEARTH_TEST_PASSWORD and HEARTH_TEST_FILE.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = ServerTestApp::class)
class BackupSyncServerTest {
    @Test
    fun aNewPhoneOpensWhatTheDesktopLeftAndPassesItOn() {
        val env = System.getenv()
        assumeTrue(env["HEARTH_TEST_FILE"] != null && env["HEARTH_TEST_SERVER"] != null)
        // The app's own work runs on the main thread, which is this one: it has to stay free while the steps wait for the server.
        val steps = CoroutineScope(Dispatchers.IO).async { steps(env) }
        val until = System.currentTimeMillis() + 60_000
        while (!steps.isCompleted && System.currentTimeMillis() < until) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(20) }
        assertTrue("finished within a minute", steps.isCompleted)
        runBlocking { steps.await() }
    }

    private suspend fun steps(env: Map<String, String>) {
        val password = env["HEARTH_TEST_PASSWORD"]!!
        val app = RuntimeEnvironment.getApplication() as HearthApp
        app.repo.signIn(env["HEARTH_TEST_SERVER"]!!, env["HEARTH_TEST_USER"]!!, password)
        val sync = app.backup.sync
        assertEquals(BackupSync.SignIn.NeedsEarlierPassword, sync.signedIn("not the password"))
        assertEquals(BackupSync.Saved.NoPassword, sync.save())

        val before = app.store.e2eeSecret
        assertEquals(BackupSync.SignIn.Restored, sync.signedIn(password))
        val sealed = File(env["HEARTH_TEST_FILE"]!!).readText()
        assertEquals("hello from the desktop", app.e2ee.decryptText("r", sealed))
        if (before.isNotEmpty()) assertEquals("the phone keeps its own private key", before, app.store.e2eeSecret)

        // Still open after a restart, from what the server holds for this phone.
        app.e2ee.clear()
        app.e2ee.init()
        assertEquals("hello from the desktop", app.e2ee.decryptText("r", sealed))

        assertNotNull("the desktop's part is carried", app.backup.sync.othersPart()["desktopSettings"])
        assertTrue(app.e2ee.status.value == E2eeStatus.Ready)
        assertEquals(BackupSync.Saved.Current, sync.save())
    }
}
