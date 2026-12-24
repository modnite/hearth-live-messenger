package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthSlider
import org.hearth.messenger.ui.hearth.HearthTheme
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The wallpaper Dimming row as a slider. Run: ./gradlew :app:testDebugUnitTest --tests '*DimSliderShotTest*' → app/build/shots/dim-slider.png */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class DimSliderShotTest {
    @Test fun dim() = shot("dim-slider", 390, 160) {
        HearthTheme {
            Column(Modifier.fillMaxSize().background(H.Surface).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                for (v in listOf(0, 25)) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Dimming", style = H.body)
                    HearthSlider(v, {}, min = 0, max = 70, modifier = Modifier.weight(1f))
                    Text("$v%", style = H.body, modifier = Modifier.widthIn(min = 36.dp))
                }
            }
        }
    }
}
