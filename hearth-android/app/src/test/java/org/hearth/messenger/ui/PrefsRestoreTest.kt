package org.hearth.messenger.ui

import android.content.Context
import org.hearth.messenger.data.StoredNames
import org.hearth.messenger.ui.chat.Wallpapers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class PrefsRestoreTest {
    private val context = RuntimeEnvironment.getApplication()

    private fun empty() { context.getSharedPreferences(StoredNames.PREFS, Context.MODE_PRIVATE).edit().clear().commit() }

    @Test
    fun aRestoredBackupShowsAtOnceAndAfterARestart() {
        val backup = Prefs(context).run {
            setDoodles(false); setSendHd(true); setWallpaper(Wallpapers.ACCENT); setWallpaperDim(30); setTheme(ThemeMode.Dark); setCrashReports(false)
            settingsOf = "me"
            dump()
        }
        empty()
        val fresh = Prefs(context)
        assertTrue(fresh.doodles.value)
        fresh.restore(backup)
        for (p in listOf(fresh, Prefs(context))) {
            assertFalse(p.doodles.value)
            assertTrue(p.sendHd.value)
            assertEquals(Wallpapers.ACCENT, p.wallpaper.value)
            assertEquals(30, p.wallpaperDim.value)
            assertEquals(ThemeMode.Dark, p.theme.value)
            assertFalse(p.crashReports.value)
            // Whose settings are on a phone is that phone's own note.
            assertNull(p.settingsOf)
        }
    }
}
