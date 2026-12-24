package org.hearth.messenger.shots

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import org.hearth.messenger.R
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The launcher icon as a phone masks it (circle and rounded square), on a light and a dark wallpaper. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class AppIconShotTest {
    @Test fun icon() = shot("i1-app-icon", 360, 200) {
        val fg = painterResource(R.drawable.ic_launcher_foreground)
        Row(Modifier.fillMaxSize()) {
            for (wall in listOf(Color(0xFFEFF3F6), Color(0xFF1B1F24))) {
                Row(Modifier.weight(1f).fillMaxHeight().background(wall), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                    for (shape in listOf(CircleShape, RoundedCornerShape(22.dp))) {
                        Box(Modifier.size(72.dp).clip(shape).background(Color(0xFFD7E6F0))) {
                            Image(fg, null, Modifier.requiredSize(108.dp))
                        }
                    }
                }
            }
        }
    }
}
