package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.hearth.messenger.call.CallReturnBar
import org.hearth.messenger.call.CallState
import org.hearth.messenger.call.MiniCallCard
import org.hearth.messenger.call.Phase
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthTheme
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The call strip over other screens and the floating call picture, with sample data. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class CallStripShotTest {
    @Test fun strip() = shot("k1-call-strip", 360, 520) {
        HearthTheme {
            val st = CallState(phase = Phase.Connecting, roomId = "r", title = "Bryan", micOn = false)
            Column(Modifier.fillMaxSize().background(H.Surface)) {
                CallReturnBar(st) {}
                Box(Modifier.fillMaxSize().padding(16.dp), contentAlignment = Alignment.BottomEnd) {
                    MiniCallCard(st, 150.dp, Modifier.width(168.dp), "4:12", {}, {}, {}) {}
                }
            }
        }
    }
}
