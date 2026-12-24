package org.hearth.messenger.shots

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.runComposeUiTest
import androidx.compose.ui.unit.dp
import com.github.takahirom.roborazzi.captureRoboImage
import java.io.File

/**
 * Renders [content] on the JVM (Robolectric native graphics) and writes app/build/shots/<name>.png.
 * Call from a test class annotated with @RunWith(RobolectricTestRunner::class), @GraphicsMode(NATIVE)
 * and @Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
 * (the plain Application avoids running Hearth Live Messenger's own Application, which initialises WorkManager). See SampleShotTest.
 */
@OptIn(ExperimentalTestApi::class)
fun shot(name: String, widthDp: Int = 360, heightDp: Int = 780, content: @Composable () -> Unit) {
    val out = File("build/shots/$name.png").also { it.parentFile?.mkdirs() }
    runComposeUiTest {
        setContent { Box(Modifier.size(widthDp.dp, heightDp.dp)) { content() } }
        onRoot().captureRoboImage(out.path)
    }
}
