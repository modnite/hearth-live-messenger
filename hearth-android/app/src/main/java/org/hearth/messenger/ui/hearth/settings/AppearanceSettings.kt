package org.hearth.messenger.ui.hearth.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Contrast
import androidx.compose.material.icons.filled.Face
import androidx.compose.material.icons.filled.Colorize
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material.icons.filled.Smartphone
import androidx.compose.material.icons.filled.Style
import androidx.compose.material.icons.filled.TextFields
import androidx.compose.material.icons.filled.Wallpaper
import androidx.compose.material.icons.filled.ViewCompact
import androidx.compose.material.icons.filled.RecordVoiceOver
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.SettingRow
import org.hearth.messenger.ui.hearth.Tag

@Immutable
data class AppearanceState(
    val themeOptions: String, val accent: String,
    val usePhoneColours: Boolean, val nameSays: Boolean, val framedTiles: Boolean, val density: String, val wallpaper: String,
    val showPhoneColours: Boolean = true,
)

@Composable
fun AppearanceSettingsView(
    state: AppearanceState, onBack: () -> Unit, onTheme: () -> Unit, onAccent: () -> Unit,
    onUsePhoneColours: (Boolean) -> Unit, onNameSays: (Boolean) -> Unit, onFramedTiles: (Boolean) -> Unit,
    onDensity: () -> Unit, onWallpaper: () -> Unit, onReset: () -> Unit,
) {
    SettingsPage("Appearance", onBack) {
        SettingRow("Theme", state.themeOptions, onClick = onTheme)
        SettingRow("Accent colour", state.accent, onClick = onAccent)
        if (state.showPhoneColours) SwitchRow("Use phone colours", state.usePhoneColours, onUsePhoneColours)
        SwitchRow("\u201CName says:\u201D lines", state.nameSays, onNameSays)
        SwitchRow("Framed picture tiles", state.framedTiles, onFramedTiles)
        SettingRow("Density", state.density, onClick = onDensity)
        SettingRow("Chat wallpaper", state.wallpaper, onClick = onWallpaper)
        SettingRow("Reset to Hearth defaults", onClick = onReset)
    }
}
