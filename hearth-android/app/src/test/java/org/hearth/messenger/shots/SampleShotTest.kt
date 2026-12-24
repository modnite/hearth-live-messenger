package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class SampleShotTest {
    @Test
    fun sample() = shot("sample") {
        MaterialTheme {
            Surface {
                Column(Modifier.padding(16.dp)) {
                    Text("Hearth Live Messenger shot sample", style = MaterialTheme.typography.headlineMedium)
                    Text("Rendered on the JVM, no device.")
                    Modifier.fillMaxWidth()
                    Column(Modifier.fillMaxWidth().padding(top = 16.dp).height(120.dp).background(Color(0xFFE8590C))) {}
                }
            }
        }
    }
}
