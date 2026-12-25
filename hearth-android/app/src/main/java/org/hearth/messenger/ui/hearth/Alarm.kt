package org.hearth.messenger.ui.hearth

import android.media.AudioAttributes
import android.media.MediaPlayer
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import org.hearth.messenger.R
import org.hearth.messenger.hearth

/** Half a flash: two flashes a second. Never faster than three a second, which can set off a seizure. */
private const val HALF_FLASH_MS = 250L
/** How long Close waits: whatever is tapping away on its own should not be what closes it. */
private const val HOLD_MS = 5000L
private const val SOUND_MS = 20_000L

/** Fills the app, flashes and sounds the alarm until it is closed. */
@Composable
fun Alarm() {
    val app = LocalContext.current.hearth
    val text by app.repo.alarm.collectAsState()
    text?.let { AlarmScreen(it, sound = true) { app.repo.closeAlarm() } }
}

@Composable
fun AlarmScreen(text: String, sound: Boolean, onClose: () -> Unit) {
    val context = LocalContext.current
    var lit by remember { mutableStateOf(true) }
    var held by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) { while (true) { delay(HALF_FLASH_MS); lit = !lit } }
    LaunchedEffect(Unit) { delay(HOLD_MS); held = false }
    // As loud as the phone's media volume is set to.
    val player = remember {
        if (!sound) null else runCatching {
            MediaPlayer.create(context, R.raw.nudge_alarm, AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build(), 0)
                ?.apply { isLooping = true; start() }
        }.getOrNull()
    }
    LaunchedEffect(player) { delay(SOUND_MS); runCatching { player?.pause() } }
    DisposableEffect(player) { onDispose { runCatching { player?.release() } } }
    BackHandler { if (!held) onClose() }
    Box(
        Modifier.fillMaxSize().background(if (lit) Color(0xFFC4141C) else Color(0xFF1C0506))
            // Taps end here, not on the chat underneath.
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
        contentAlignment = Alignment.Center,
    ) {
        Column(
            Modifier.safeDrawingPadding().verticalScroll(rememberScrollState()).padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp), horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(Icons.Filled.Warning, null, tint = Color(0xFFFFD400), modifier = Modifier.size(120.dp))
            Text("WARNING", color = Color(0xFFFFD400), fontSize = 52.sp, lineHeight = 56.sp, fontWeight = FontWeight.Bold)
            Text(text, color = Color.White, fontSize = 22.sp, lineHeight = 30.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 480.dp))
            Box(
                Modifier.padding(top = 8.dp).alpha(if (held) 0.35f else 1f).clip(CircleShape).background(Color.Black).border(2.dp, Color.White, CircleShape)
                    .clickable(enabled = !held, onClick = onClose).padding(horizontal = 38.dp, vertical = 12.dp),
            ) { Text("Close", color = Color.White, fontSize = 18.sp) }
        }
    }
}
