package org.hearth.messenger.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * A transfer bar drawn here rather than by a Material control, because Material 3's
 * determinate indicator draws a minimum segment at the start and a stop dot at the end:
 * at nought percent that reads as a filled tip on an empty track.
 *
 * A track across the width, a fill anchored at the left edge, nothing drawn at the right
 * end and no marker of any kind. At zero the track is empty. A full bar only means the
 * bytes are gone; the caller says what is still in flight.
 */
@Composable
fun TransferBar(
    fraction: Float?,
    modifier: Modifier = Modifier,
    thickness: Dp = 3.dp,
    track: Color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.15f),
    fill: Color = MaterialTheme.colorScheme.primary,
) {
    val shape = RoundedCornerShape(thickness / 2)
    Box(modifier.height(thickness).fillMaxWidth().clip(shape).background(track)) {
        val done = fraction?.coerceIn(0f, 1f) ?: 0f
        if (done > 0f) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(done).clip(shape).background(fill))
        }
    }
}
