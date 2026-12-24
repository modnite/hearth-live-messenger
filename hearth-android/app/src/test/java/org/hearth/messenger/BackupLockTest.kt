package org.hearth.messenger

import java.io.IOException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.hearth.messenger.data.blockingUnder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The media part of a backup blocks a thread under the backup's own job; the backup must still end when that part does. */
class BackupLockTest {
    @Test fun theBackupEndsWhenItsMediaPartEnds() = runBlocking {
        val sent = withTimeout(5_000) { withContext(Dispatchers.IO) { blockingUnder(currentCoroutineContext()[Job]) { 3 } } }
        assertEquals(3, sent)
    }

    @Test fun aFailureIsThrownToTheCallerAndTheBackupGoesOn() = runBlocking {
        val said = withTimeout(5_000) {
            withContext(Dispatchers.IO) {
                val first = try { blockingUnder<String>(currentCoroutineContext()[Job]) { throw IOException("no space") } } catch (e: IOException) { e.message }
                first + ", " + blockingUnder(currentCoroutineContext()[Job]) { "next place done" }
            }
        }
        assertEquals("no space, next place done", said)
    }

    @Test fun cancellingTheBackupStopsItsMediaPart() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val backup = launch(Dispatchers.IO) { blockingUnder<Unit>(currentCoroutineContext()[Job]) { started.complete(Unit); awaitCancellation() } }
        withTimeout(5_000) { started.await(); backup.cancel(); backup.join() }
        assertTrue(backup.isCancelled)
    }
}
