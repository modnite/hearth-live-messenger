package org.hearth.messenger

import org.hearth.messenger.call.LobbyMicMeter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.PI
import kotlin.math.sin

class LobbyMicMeterTest {
    private fun tone(amplitude: Double) = ShortArray(800) { (amplitude * 32767 * sin(2 * PI * 440 * it / 16000.0)).toInt().toShort() }

    @Test fun silenceIsZero() = assertEquals(0f, LobbyMicMeter.levelOf(ShortArray(800), 800), 0f)

    @Test fun loudnessMapsOntoTheBar() {
        val full = LobbyMicMeter.levelOf(tone(1.0), 800)   // -3 dBFS RMS
        val speech = LobbyMicMeter.levelOf(tone(0.1), 800) // -23 dBFS
        val quiet = LobbyMicMeter.levelOf(tone(0.003), 800) // about -53 dBFS
        assertEquals(0.95f, full, 0.02f)
        assertEquals(0.61f, speech, 0.02f)
        assertTrue(quiet < 0.15f)
    }

    @Test fun barRisesAtOnceAndFallsGently() {
        assertEquals(0.8f, LobbyMicMeter.smooth(0.2f, 0.8f), 0f)
        assertEquals(0.64f, LobbyMicMeter.smooth(0.8f, 0f), 0.001f)
    }
}
