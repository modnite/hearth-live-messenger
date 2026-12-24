package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.settings.YourColour
import org.hearth.messenger.ui.hearth.settings.YourColourCard
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "Your colour": the sheet on a phone and the centred card for DeX. Run: --tests '*YourColourShotTest*' → app/build/shots/your-colour-*.png */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class YourColourShotTest {
    private val orange = YourColour.parse("#C2571F")!!

    @Test fun model() {
        // A colour made by the sliders reads back to the same sliders, as on desktop.
        val c = YourColour.fromSliders(20, 80)
        assertEquals(20 to 80, YourColour.toSliders(c).let { (h, s) -> h to s }.let { (h, s) -> Math.round(h / 1f) to s })
    }

    @Test fun sheet() = shot("your-colour-sheet", 390, 844) {
        HearthTheme {
            Box(Modifier.fillMaxSize().background(Color(0x66000000)), contentAlignment = Alignment.BottomCenter) {
                val (h, s) = YourColour.toSliders(orange)
                YourColourCard(orange, h, s, "#C2571F", {}, {}, {}, {}, {}, Modifier.fillMaxWidth(), sheet = true)
            }
        }
    }

    @Test fun card() = shot("your-colour-card", 600, 640) {
        HearthTheme {
            Box(Modifier.fillMaxSize().background(Color(0x66000000)), contentAlignment = Alignment.Center) {
                val (h, s) = YourColour.toSliders(orange)
                YourColourCard(orange, h, s, "#C2571F", {}, {}, {}, {}, {}, Modifier.width(420.dp))
            }
        }
    }
}
