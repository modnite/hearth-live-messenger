package org.hearth.messenger.ui.hearth.entry

import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import org.hearth.messenger.hearth
import org.hearth.messenger.ui.ThemeMode
import org.hearth.messenger.ui.chat.Wallpapers
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.settings.Accents

/** The first look before signing in: theme, accent colour and chat wallpaper, as the old FirstLook set them. No skins: the Hearth look is the look. */
@Composable
fun HearthFirstLook() {
    val context = LocalContext.current
    val prefs = context.hearth.prefs
    val theme by prefs.theme.collectAsState()
    val accent by prefs.accent.collectAsState()
    val dynamic by prefs.dynamicColor.collectAsState()
    val wallpaper by prefs.wallpaper.collectAsState()
    val doodles by prefs.doodles.collectAsState()
    var menu by remember { mutableStateOf<String?>(null) }
    val pickWallpaper = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null && Wallpapers.savePhoto(context, uri)) { prefs.photoChanged(); prefs.setWallpaper(Wallpapers.PHOTO) }
    }

    fun themeName(m: ThemeMode) = when (m) { ThemeMode.System -> "Same as the phone"; ThemeMode.Light -> "Light"; ThemeMode.Dark -> "Dark"; ThemeMode.Black -> "Black" }
    fun accentName(v: Int?) = if (v == null) "Hearth blue" else Accents.firstOrNull { it.second == v }?.first ?: "Your colour"

    FirstLookView(
        state = FirstLookState(
            themeValue = themeName(theme),
            accentValue = if (dynamic) "Phone colours" else accentName(accent),
            wallpaperValue = Wallpapers.label(wallpaper, doodles),
        ),
        onTheme = { menu = "theme" },
        onAccent = { menu = "accent" },
        onWallpaper = { menu = "wallpaper" },
        onContinue = prefs::finishAppearanceSetup,
        onSkip = { prefs.setTheme(ThemeMode.System); prefs.setAccent(null); prefs.setDynamicColor(false); prefs.finishAppearanceSetup() },
    )

    when (menu) {
        "theme" -> HearthMenu("Theme", ThemeMode.entries.map { m -> MenuItem(themeName(m), checked = theme == m) { prefs.setTheme(m) } }) { menu = null }
        "accent" -> HearthMenu(
            "Accent colour",
            Accents.map { (_, v) -> MenuItem(accentName(v), checked = !dynamic && accent == v) { prefs.setDynamicColor(false); prefs.setAccent(v) } } +
                (if (Build.VERSION.SDK_INT >= 31) listOf(MenuItem("Phone colours", checked = dynamic) { prefs.setDynamicColor(!dynamic) }) else emptyList()),
        ) { menu = null }
        "wallpaper" -> HearthMenu(
            "Chat wallpaper",
            Wallpapers.presets.map { (id, label) -> MenuItem(label, checked = wallpaper == id) { prefs.setWallpaper(id) } } +
                MenuItem("Your photo", checked = wallpaper == Wallpapers.PHOTO) {
                    pickWallpaper.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                } +
                MenuItem("Doodles", checked = doodles) { prefs.setDoodles(!doodles) },
        ) { menu = null }
    }
}
