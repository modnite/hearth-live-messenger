package org.hearth.messenger.ui

import androidx.compose.ui.graphics.toArgb
import org.hearth.messenger.ui.hearth.HearthLook
import org.hearth.messenger.ui.settings.Accents
import org.hearth.messenger.ui.settings.accentNow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class AccentTest {
    private fun hex(argb: Int) = "%06x".format(argb and 0xFFFFFF)

    /** The web client's theme.test.ts expects the same colours. */
    @Test
    fun theColoursAreTheWebClientsToo() {
        assertEquals("7d57c9", hex(HearthLook.paletteFor(dark = false, black = false, accent = 0xFF7A35E8.toInt()).Accent.toArgb()))
        assertEquals("776412", hex(HearthLook.paletteFor(dark = true, black = false, accent = 0xFFFFBE00.toInt()).Sky2.toArgb()))
        assertEquals("282000", hex(HearthLook.paletteFor(dark = true, black = false, accent = 0xFFFFBE00.toInt()).OnBar.toArgb()))
        assertEquals("ffffff", hex(HearthLook.paletteFor(dark = false, black = false, accent = 0xFFF4600C.toInt()).OnBar.toArgb()))
    }

    /** The words on the bars and badges, and the green "In a call", in every theme and accent. */
    @Test
    fun barWordsAndGreenTextAreReadable() {
        for ((name, accent) in Accents) for ((dark, black) in listOf(false to false, true to false, true to true)) {
            val p = HearthLook.paletteFor(dark, black, accent)
            for ((words, back) in listOf(p.OnBar to p.BarBottom, p.OnBar to p.Badge, p.GreenText to p.Surface, p.GreenText to p.SelBottom)) {
                val ratio = androidx.core.graphics.ColorUtils.calculateContrast(words.toArgb(), back.toArgb())
                assertTrue("$name dark=$dark black=$black: $ratio", ratio >= 4.0)
            }
        }
    }

    @Test
    fun aColourFromTheOldListIsStillInTheList() {
        val offered = Accents.mapNotNull { it.second }
        for (old in listOf(0xFF2F6FED, 0xFF0F9D8A, 0xFF2E9E4F, 0xFFE0A100, 0xFFD93025, 0xFFD6336C, 0xFF7048E8, 0xFF607D8B)) {
            assertTrue(hex(old.toInt()), accentNow(old.toInt()) in offered)
        }
        assertEquals(0xFF123456.toInt(), accentNow(0xFF123456.toInt()))
    }
}
