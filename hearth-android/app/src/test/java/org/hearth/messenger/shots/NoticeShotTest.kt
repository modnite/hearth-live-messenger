package org.hearth.messenger.shots

import androidx.compose.foundation.layout.Column
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.NoticeStrip
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w780dp-h200dp-xhdpi", application = android.app.Application::class)
class NoticeShotTest {
    @Test fun pinnedBar() = shot("n1-pinned-bar", 780, 120) {
        HearthTheme {
            Column {
                NoticeStrip("📌 notification test", "Show", onClose = {})
                NoticeStrip("📌 Meet at the trailhead at nine, bring water and the map we printed last week", "Show", onClose = {})
            }
        }
    }
}
