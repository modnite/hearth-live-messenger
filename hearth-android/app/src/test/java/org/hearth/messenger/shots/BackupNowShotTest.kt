package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import org.hearth.messenger.data.BackupSync
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HeaderTabs
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.Presence
import org.hearth.messenger.ui.hearth.home.ChatsList
import org.hearth.messenger.ui.hearth.home.HomeStatusLine
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.SkyHeader
import org.hearth.messenger.ui.hearth.home.homeLine
import org.hearth.messenger.ui.hearth.settings.BackupSettingsView
import org.hearth.messenger.ui.hearth.settings.BackupState
import org.hearth.messenger.ui.settings.BackupStatus
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The line under the list and the backup page while a restore, a sync or a backup runs, and when one fails. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class BackupNowShotTest {
    private val n: () -> Unit = {}
    private val sw: (Boolean) -> Unit = {}

    @Test fun theLineSaysWhatMattersMost() {
        val at = "https://hearth.example/"
        assertEquals("Connected \u00B7 hearth.example", homeLine(true, true, BackupSync.Now.Idle, at).text)
        assertEquals("Connecting", homeLine(false, false, BackupSync.Now.Idle, at).text)
        assertEquals("Reconnecting", homeLine(false, true, BackupSync.Now.Syncing, at).text)
        assertEquals("Restoring your backup", homeLine(true, true, BackupSync.Now.Restoring, at).text)
        assertEquals(true, homeLine(false, true, BackupSync.Now.RestoreFailed, at).again)
    }

    @Composable
    private fun Home(connected: Boolean, sync: BackupSync.Now) = HearthTheme {
        Column(Modifier.fillMaxSize().background(H.Surface)) {
            SkyHeader(
                MeHeader("b", Presence.Online, "Available", "Writing the new skin spec", Picture(fallback = Color(0xFFFFA94D))), "", {}, "Search chats and messages", {}, {}, {},
                tabs = { HeaderTabs(listOf("Chats", "Contacts", "Settings"), 0, {}) },
            )
            ChatsList(SampleChats, archived = 2, onOpen = {}, onMenu = {}, onArchived = {}, onNewChat = {}, modifier = Modifier.weight(1f))
            HomeStatusLine(homeLine(connected, true, sync, "https://hearth.example"), {}, {})
        }
    }

    @Test fun connected() = shot("line-connected", 390, 844) { Home(true, BackupSync.Now.Idle) }
    @Test fun reconnecting() = shot("line-reconnecting", 390, 844) { Home(false, BackupSync.Now.Idle) }
    @Test fun restoring() = shot("line-restoring", 390, 844) { Home(true, BackupSync.Now.Restoring) }
    @Test fun restoreFailed() = shot("line-failed", 390, 844) { Home(true, BackupSync.Now.RestoreFailed) }

    @Composable
    private fun Page(status: BackupStatus, change: BackupState.() -> BackupState) = HearthTheme {
        BackupSettingsView(
            BackupState(4096, 1024, 903, true, "Daily at 3 AM", true, true, 3, "AES-256-GCM").change(), n, n, n, n, n, n, n, sw, n, sw, sw, n, n, n, status = status,
        )
    }

    private val good = BackupStatus(BackupStatus.Kind.Ok, "Backed up today at 3:02 AM", "Sent to this server in 41 s.", null, false)

    @Test fun syncing() = shot("backup-syncing", 390, 844) { Page(good) { copy(syncing = true) } }
    @Test fun running() = shot("backup-running", 390, 844) {
        Page(BackupStatus(BackupStatus.Kind.Running, "Backing up now", "Pictures, videos and files", null, false)) { copy(activity = "Pictures, videos and files", progress = 0.42f, canCancel = true) }
    }
    @Test fun failed() = shot("backup-failed", 390, 844) {
        Page(BackupStatus(BackupStatus.Kind.Failed, "Last backup failed, today at 3:02 AM", "Couldn't reach this server", null, false)) { copy(syncFailed = "Couldn't reach the server") }
    }
}
