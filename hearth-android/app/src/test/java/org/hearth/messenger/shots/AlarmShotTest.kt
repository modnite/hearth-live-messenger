package org.hearth.messenger.shots

import org.hearth.messenger.ui.hearth.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The full-screen alarm, upright and on its side. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h720dp-xxhdpi", application = android.app.Application::class)
class AlarmShotTest {
    private val text = "Enough nudging for one day. Your friend has seen it."

    @Test fun upright() = shot("a1-alarm", 360, 720) { HearthTheme { AlarmScreen(text, sound = false) {} } }
}
