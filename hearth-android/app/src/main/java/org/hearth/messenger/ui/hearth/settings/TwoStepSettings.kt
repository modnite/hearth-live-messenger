package org.hearth.messenger.ui.hearth.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthCard
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.PillButton

@Immutable
data class TwoStepState(val secret: String, val code: String, val recoveryCodes: List<String>)

/** Setting up two-step sign-in: the three cards, then the danger button. */
@Composable
fun TwoStepSettingsView(
    state: TwoStepState, onBack: () -> Unit, onCode: (String) -> Unit, onTurnOn: () -> Unit,
    onCopyCodes: () -> Unit, onSaveCodes: () -> Unit, onTurnOff: () -> Unit,
    showQr: Boolean = true, showCodes: Boolean = true, showOff: Boolean = true,
    onCopyKey: (() -> Unit)? = null, onOpenInApp: (() -> Unit)? = null, onCancel: (() -> Unit)? = null,
    error: String? = null,
) {
    SettingsPage("Two-step sign-in", onBack) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            HearthCard {
                Text("1 \u00B7 Add to your authenticator app", style = H.bold.copy(color = H.Section))
                if (showQr) QrPlaceholder(Modifier.align(Alignment.CenterHorizontally))
                HearthField(state.secret, {}, "")
                if (onCopyKey != null || onOpenInApp != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (onCopyKey != null) PillButton("Copy key", ButtonKind.Plain, onClick = onCopyKey)
                    if (onOpenInApp != null) PillButton("Open in app", ButtonKind.Plain, onClick = onOpenInApp)
                }
            }
            HearthCard {
                Text("2 \u00B7 Enter the 6-digit code", style = H.bold.copy(color = H.Section))
                HearthField(state.code, onCode, "123 456")
                if (error != null) Text(error, style = H.body.copy(color = H.Danger))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillButton("Turn on", ButtonKind.Primary, onClick = onTurnOn)
                    if (onCancel != null) PillButton("Cancel", ButtonKind.Plain, onClick = onCancel)
                }
            }
            if (showCodes) HearthCard {
                Text("Recovery codes", style = H.bold.copy(color = H.Section))
                Text(
                    state.recoveryCodes.chunked(2).joinToString("\n") { it.joinToString(" \u00B7 ") },
                    style = H.body.copy(fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 21.sp),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillButton("Copy", ButtonKind.Plain, onClick = onCopyCodes)
                    PillButton("Save as file", ButtonKind.Plain, onClick = onSaveCodes)
                }
            }
            if (showOff) PillButton("Turn off two-step", ButtonKind.Danger, onClick = onTurnOff)
        }
    }
}

/** The QR picture's stand-in: 130 dp of black and white stripes in a white ring. */
@Composable
private fun QrPlaceholder(modifier: Modifier) {
    Box(
        modifier.size(142.dp).border(1.dp, H.Line).background(Color.White).padding(6.dp).size(130.dp)
            .drawBehind {
                val w = 6.dp.toPx()
                var x = 0f
                while (x < size.width) { drawRect(Color(0xFF222222), Offset(x, 0f), Size(w, size.height)); x += 2 * w }
            },
    )
}
