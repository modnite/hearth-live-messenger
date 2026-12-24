package org.hearth.messenger.shots

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.R
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The status bar and notification icon (che, Dec 20): a rough picture of a phone's status bar and shade, not Android's real ones. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class NotifIconShotTest {
    @Test fun icons() = shot("n1-notification-icon", 360, 300) {
        val icon = painterResource(R.drawable.ic_stat_hearth)
        Column(Modifier.fillMaxSize().background(Color(0xFF15181C))) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("9:41", style = TextStyle(color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.Medium))
                Image(icon, null, Modifier.size(18.dp), colorFilter = ColorFilter.tint(Color.White))
            }
            for (dark in listOf(false, true)) {
                val card = if (dark) Color(0xFF2A2D31) else Color(0xFFF3F4F6); val ink = if (dark) Color.White else Color(0xFF1B1F24)
                Row(Modifier.padding(12.dp).fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(card).padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(36.dp).clip(CircleShape).background(Color(0xFF2F93C4)), contentAlignment = Alignment.Center) {
                        Image(icon, null, Modifier.size(22.dp), colorFilter = ColorFilter.tint(Color.White))
                    }
                    Column(Modifier.padding(start = 12.dp)) {
                        Text("mira", style = TextStyle(color = ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold))
                        Text("Send me a photo?", style = TextStyle(color = ink.copy(alpha = 0.7f), fontSize = 14.sp))
                    }
                }
            }
        }
    }
}
