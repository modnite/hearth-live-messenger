package org.hearth.messenger.ui.settings

import org.hearth.messenger.ui.back
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.BatteryAlert
import androidx.compose.material.icons.filled.BatteryChargingFull
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.Backup
import androidx.compose.material.icons.filled.CameraAlt
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.DarkMode
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.MusicNote
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.WavingHand
import androidx.compose.material.icons.filled.Hearing
import androidx.compose.material.icons.filled.Keyboard
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.launch
import org.hearth.messenger.BuildConfig
import org.hearth.messenger.hearth
import org.hearth.messenger.notify.Delivery
import org.hearth.messenger.notify.ReceiverService
import org.hearth.messenger.ui.ThemeMode
import org.hearth.messenger.ui.components.UserAvatar
import org.hearth.messenger.ui.contacts.SectionLabel


@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsTab(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val me by app.repo.me.collectAsState()
    var signOutDialog by remember { mutableStateOf(false) }

    // The title scrolls away with the list: sideways there is hardly any height to spare, and the rows should have it.
    val hybridSkin = org.hearth.messenger.ui.theme.LocalAppSkin.current.skin == org.hearth.messenger.ui.theme.Skin.Hybrid
    Column(Modifier.fillMaxSize().then(if (hybridSkin) Modifier else Modifier.statusBarsPadding())) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
            if (hybridSkin) org.hearth.messenger.ui.components.SettingsHead { nav.navigate("profile") } else org.hearth.messenger.ui.components.SkyTop(onMeClick = { nav.navigate("profile") }) {
                TopAppBar(
                    title = { Text("Settings", fontWeight = FontWeight.Bold) },
                    colors = org.hearth.messenger.ui.components.skyBarColors(),
                    windowInsets = if (hybridSkin) TopAppBarDefaults.windowInsets else androidx.compose.foundation.layout.WindowInsets(0),
                )
            }
            val wide = androidx.compose.ui.platform.LocalConfiguration.current.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE
            if (!hybridSkin) Row(
                Modifier.fillMaxWidth().clickable { nav.navigate("profile") }.padding(horizontal = 20.dp, vertical = if (wide) 6.dp else 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                UserAvatar(me, if (wide) 48.dp else 64.dp)
                Spacer(Modifier.width(16.dp))
                Column(Modifier.weight(1f)) {
                    Text(me?.displayName ?: "", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                    Text(
                        me?.statusMessage?.ifBlank { null } ?: "@${me?.username ?: ""}",
                        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1,
                    )
                }
            }
            HorizontalDivider(Modifier.padding(vertical = 4.dp))

            // Two columns only when this page itself is wide (not merely when the phone is on its side): beside a chat the page is narrow and two
            // columns there made every row wrap a word to a line.
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth()) {
            if (maxWidth >= 640.dp) {
                Row(Modifier.fillMaxWidth()) {
                    Column(Modifier.weight(1f)) {
                SectionLabel("Preferences")
                ActionRow(Icons.Filled.Notifications, "Notifications and sounds", "Alerts, message sound, ringtone") { nav.navigate("settings/notifications") }
                ActionRow(Icons.Filled.DarkMode, "Appearance", if (hybridSkin) "Skin, theme, accent colour, chat wallpaper" else "Theme, accent colour, chat wallpaper") { nav.navigate("settings/appearance") }
                ActionRow(Icons.Filled.Keyboard, "Chats and calls", "Typing, photos, nudges, camera, echo") { nav.navigate("settings/chats") }
                ActionRow(Icons.Filled.Search, "Stickers", "Packs and favourites") { nav.navigate("settings/online") }
                    }
                    Column(Modifier.weight(1f)) {
                SectionLabel("Account and security")
                ActionRow(Icons.Filled.Person, "Username and password", "Change either one") { nav.navigate("settings/account") }
                ActionRow(Icons.Filled.Lock, "Two-step sign-in", "A code from an authenticator app") { nav.navigate("settings/twostep") }
                ActionRow(Icons.Filled.Backup, "Backup and encryption", "Automatic backups, restore, your key") { nav.navigate("settings/backup") }
                SectionLabel("About")
                ActionRow(Icons.Filled.Info, "About Hearth", "Version ${org.hearth.messenger.BuildConfig.VERSION_NAME}, the server, updates, source code") { nav.navigate("settings/about") }
                val crashReports by app.prefs.crashReports.collectAsState()
                ToggleRow(Icons.Filled.BugReport, "Send crash reports", "To your Hearth server, so a fix can be made", crashReports) { on -> app.prefs.setCrashReports(on) }
                HorizontalDivider(Modifier.padding(vertical = 4.dp))
                Text(
                    "Signed in to ${app.store.server.removePrefix("https://")}",
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                ActionRow(Icons.AutoMirrored.Filled.Logout, "Sign out", "Stops messages on this phone until you sign in again", danger = true) { signOutDialog = true }
                    }
                }
            } else {
              Column(Modifier.fillMaxWidth()) {
                SectionLabel("Preferences")
                ActionRow(Icons.Filled.Notifications, "Notifications and sounds", "Alerts, message sound, ringtone") { nav.navigate("settings/notifications") }
                ActionRow(Icons.Filled.DarkMode, "Appearance", if (hybridSkin) "Skin, theme, accent colour, chat wallpaper" else "Theme, accent colour, chat wallpaper") { nav.navigate("settings/appearance") }
                ActionRow(Icons.Filled.Keyboard, "Chats and calls", "Typing, photos, nudges, camera, echo") { nav.navigate("settings/chats") }
                ActionRow(Icons.Filled.Search, "Stickers", "Packs and favourites") { nav.navigate("settings/online") }
                SectionLabel("Account and security")
                ActionRow(Icons.Filled.Person, "Username and password", "Change either one") { nav.navigate("settings/account") }
                ActionRow(Icons.Filled.Lock, "Two-step sign-in", "A code from an authenticator app") { nav.navigate("settings/twostep") }
                ActionRow(Icons.Filled.Backup, "Backup and encryption", "Automatic backups, restore, your key") { nav.navigate("settings/backup") }
                SectionLabel("About")
                ActionRow(Icons.Filled.Info, "About Hearth", "Version ${org.hearth.messenger.BuildConfig.VERSION_NAME}, the server, updates, source code") { nav.navigate("settings/about") }
                val crashReports by app.prefs.crashReports.collectAsState()
                ToggleRow(Icons.Filled.BugReport, "Send crash reports", "To your Hearth server, so a fix can be made", crashReports) { on -> app.prefs.setCrashReports(on) }
                HorizontalDivider(Modifier.padding(vertical = 4.dp))
                Text(
                    "Signed in to ${app.store.server.removePrefix("https://")}",
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                ActionRow(Icons.AutoMirrored.Filled.Logout, "Sign out", "Stops messages on this phone until you sign in again", danger = true) { signOutDialog = true }
              }
            }
            }
            Spacer(Modifier.height(32.dp))
        }
    }

    if (signOutDialog) AlertDialog(
        onDismissRequest = { signOutDialog = false },
        title = { Text("Sign out?") },
        text = { Text("You will stop getting messages on this phone until you sign in again.") },
        confirmButton = {
            TextButton(onClick = {
                signOutDialog = false
                ReceiverService.stop(app)
                app.notifier.cancelAll()
                app.repo.signOut()
            }) { Text("Sign out", color = MaterialTheme.colorScheme.error) }
        },
        dismissButton = { TextButton(onClick = { signOutDialog = false }) { Text("Cancel") } },
    )
}

/** A settings page: its title, a way back, and its rows. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsPage(nav: NavHostController, page: String) {
    val title = when (page) {
        "notifications", "sounds" -> "Notifications and sounds"
        "appearance" -> "Appearance"
        "chats" -> "Chats and calls"
        "backup", "encryption" -> "Backup and encryption"
        "twostep" -> "Two-step sign-in"
        "account" -> "Username and password"
        "online" -> "Stickers"
        "about" -> "About Hearth"
        else -> "Settings"
    }
    Column(Modifier.fillMaxSize()) {
        org.hearth.messenger.ui.components.SkyBar {
            TopAppBar(
                navigationIcon = { IconButton(onClick = { nav.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                title = { Text(title, fontWeight = FontWeight.SemiBold) },
                colors = org.hearth.messenger.ui.components.skyBarColors(),
            )
        }
        // imePadding: the page ends above the keyboard, so a field being typed in is never behind it
        Column(Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState())) {
            when (page) {
                "notifications", "sounds" -> { NotificationsPage(); SoundsPage() }
                "appearance" -> AppearancePage()
                "chats" -> ChatsPage()
                "backup", "encryption" -> BackupRows()
                "twostep" -> TwoStepRows()
                "account" -> AccountRows()
                "online" -> org.hearth.messenger.ui.chat.StickerStore(onClose = { nav.back() })
                "about" -> AboutRows()
            }
            Spacer(Modifier.height(32.dp))
        }
    }
}

@Composable
private fun NotificationsPage() {
    val context = LocalContext.current
    val app = context.hearth
    val notifications by app.prefs.notificationsOn.collectAsState()
    val previews by app.prefs.previews.collectAsState()
            SectionLabel("Alerts")
            ToggleRow(Icons.Filled.Notifications, "Message and call alerts", "Stay connected in the background so they arrive on time", notifications) { on ->
                app.prefs.setNotifications(on)
                Delivery.apply(app)
            }
            val instant by app.prefs.instantDelivery.collectAsState()
            if (notifications) ToggleRow(
                Icons.Filled.Notifications, "Instant delivery",
                if (instant) "Stays connected; Android shows one small silent notification" else "Checks every 15 minutes, no notification; calls will not ring",
                instant,
            ) { app.prefs.setInstantDelivery(it); Delivery.apply(app) }
            if (notifications) ToggleRow(Icons.Filled.Visibility, "Show message text", "Off shows only “New message” on the lock screen", previews) { app.prefs.setPreviews(it) }
            UpdateNotifyRow()
            if (notifications) ActionRow(Icons.Filled.BatteryChargingFull, "Battery", "Let Hearth run without being put to sleep") {
                val pm = context.getSystemService(PowerManager::class.java)
                val intent = if (pm.isIgnoringBatteryOptimizations(context.packageName)) Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                else Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}"))
                runCatching { context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            val lowBattery by app.prefs.lowBatteryAlerts.collectAsState()
            SectionLabel("Calls")
            ToggleRow(Icons.Filled.BatteryAlert, "Low battery in calls", "Warns you and the others at 20, 15, 10 and 5 percent", lowBattery) { app.prefs.setLowBatteryAlerts(it) }
}

@Composable
private fun SoundsPage() {
    val context = LocalContext.current
    val app = context.hearth
            SectionLabel("Sounds")
            val soundsOn by app.prefs.soundsOn.collectAsState()
            ToggleRow(Icons.Filled.MusicNote, "Sounds in chats", "Messages arriving, sending and typing", soundsOn) { on -> app.prefs.setSoundsOn(on) }
            val messageSound by app.prefs.messageSound.collectAsState()
            val callSound by app.prefs.callSound.collectAsState()
            fun chosen(result: androidx.activity.result.ActivityResult): Pair<Boolean, String?> {
                if (result.resultCode != android.app.Activity.RESULT_OK) return false to null
                val uri = result.data?.getParcelableExtra<Uri>(android.media.RingtoneManager.EXTRA_RINGTONE_PICKED_URI)
                return true to (uri?.toString() ?: "silent")
            }
            val pickMessage = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()) { r ->
                val (ok, v) = chosen(r); if (ok) { app.prefs.setMessageSound(v); app.notifier.createChannels() }
            }
            val pickCall = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()) { r ->
                val (ok, v) = chosen(r); if (ok) { app.prefs.setCallSound(v); app.notifier.createChannels() }
            }
            fun picker(type: Int, title: String, current: String?) = Intent(android.media.RingtoneManager.ACTION_RINGTONE_PICKER)
                .putExtra(android.media.RingtoneManager.EXTRA_RINGTONE_TYPE, type).putExtra(android.media.RingtoneManager.EXTRA_RINGTONE_TITLE, title)
                .putExtra(android.media.RingtoneManager.EXTRA_RINGTONE_SHOW_SILENT, true).putExtra(android.media.RingtoneManager.EXTRA_RINGTONE_SHOW_DEFAULT, true)
                .putExtra(android.media.RingtoneManager.EXTRA_RINGTONE_EXISTING_URI, current?.takeIf { it != "silent" }?.let { Uri.parse(it) })
            fun soundName(choice: String?, type: Int): String = when (choice) {
                null -> "Hearth"
                "silent" -> "None"
                else -> runCatching { android.media.RingtoneManager.getRingtone(context, Uri.parse(choice)).getTitle(context) }.getOrNull() ?: "Custom sound"
            }
            ActionRow(Icons.Filled.MusicNote, "Message sound", soundName(messageSound, android.media.RingtoneManager.TYPE_NOTIFICATION)) {
                pickMessage.launch(picker(android.media.RingtoneManager.TYPE_NOTIFICATION, "Message sound", messageSound))
            }
            ActionRow(Icons.Filled.Call, "Ringtone", soundName(callSound, android.media.RingtoneManager.TYPE_RINGTONE)) {
                pickCall.launch(picker(android.media.RingtoneManager.TYPE_RINGTONE, "Call ringtone", callSound))
            }
            if (messageSound != null || callSound != null) ActionRow(Icons.Filled.Refresh, "Use Hearth's own sounds", "Go back to the default chime and ringtone") {
                app.prefs.setMessageSound(null); app.prefs.setCallSound(null); app.notifier.createChannels()
            }
            ActionRow(Icons.Filled.Notifications, "Try a message alert", "Shows one now, with your chosen sound") { app.notifier.test() }
}

@Composable
private fun AppearancePage() {
    SkinRows(true)
    val context = LocalContext.current
    val app = context.hearth
    val theme by app.prefs.theme.collectAsState()
    val dynamic by app.prefs.dynamicColor.collectAsState()
    var themeDialog by remember { mutableStateOf(false) }
            ActionRow(Icons.Filled.DarkMode, "Theme", when (theme) { ThemeMode.System -> "Same as the phone"; ThemeMode.Light -> "Light"; ThemeMode.Dark -> "Dark"; ThemeMode.Black -> "Black (saves power on OLED)" }) { themeDialog = true }
    AccentRow()
            if (Build.VERSION.SDK_INT >= 31) {
                ToggleRow(Icons.Filled.Palette, "Use phone colours", "Take colours from your phone instead of Hearth blue", dynamic) { app.prefs.setDynamicColor(it) }
            }
    SkinRows(false)
    var wallpaperDialog by remember { mutableStateOf(false) }
    val wallpaperChoice by app.prefs.wallpaper.collectAsState()
    val wallpaperDoodles by app.prefs.doodles.collectAsState()
    val pickWallpaper = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null && org.hearth.messenger.ui.chat.Wallpapers.savePhoto(context, uri)) { app.prefs.photoChanged(); app.prefs.setWallpaper(org.hearth.messenger.ui.chat.Wallpapers.PHOTO) }
    }
    ActionRow(Icons.Filled.PhotoLibrary, "Chat wallpaper", org.hearth.messenger.ui.chat.Wallpapers.label(wallpaperChoice, wallpaperDoodles)) { wallpaperDialog = true }
    if (wallpaperDialog) org.hearth.messenger.ui.chat.WallpaperDialog(
        onPickPhoto = { pickWallpaper.launch(androidx.activity.result.PickVisualMediaRequest(androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly)) },
        onDismiss = { wallpaperDialog = false },
    )
    if (themeDialog) AlertDialog(
        onDismissRequest = { themeDialog = false },
        title = { Text("Theme") },
        text = {
            Column {
                for ((mode, label) in listOf(ThemeMode.System to "Same as the phone", ThemeMode.Light to "Light", ThemeMode.Dark to "Dark", ThemeMode.Black to "Black (pure black, saves power on OLED)")) {
                    Row(
                        Modifier.fillMaxWidth().clickable { app.prefs.setTheme(mode); themeDialog = false }.padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = theme == mode, onClick = { app.prefs.setTheme(mode); themeDialog = false })
                        Text(label)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { themeDialog = false }) { Text("Close") } },
    )
}

@Composable
private fun ChatsPage() {
    val context = LocalContext.current
    val app = context.hearth
    val enterSends by app.prefs.enterSends.collectAsState()
            SectionLabel("Typing")
            ToggleRow(Icons.Filled.Keyboard, "Enter sends", "Off: Enter adds a new line", enterSends) { app.prefs.setEnterSends(it) }
    val readAloud by app.prefs.readAloud.collectAsState()
    ToggleRow(Icons.Filled.PlayArrow, "Read messages aloud", "In the chat you have open, one at a time. New ones wait their turn.", readAloud) { app.prefs.setReadAloud(it) }
    val spellCheck by app.prefs.spellCheck.collectAsState()
    val spellAvailable = remember { val c = org.hearth.messenger.ui.chat.SpellChecker(app); val ok = c.available(); c.close(); ok }
    ToggleRow(Icons.Filled.Keyboard, "Check spelling", if (spellAvailable) "Underline misspelt words in the message box" else "Switch on a spell checker in Android Settings, General management, Keyboard list and defaults, Spell checker", spellCheck) { on -> app.prefs.setSpellCheck(on) }
    var spellReport by remember { mutableStateOf<SpellReport?>(null) }
    val spellScope = rememberCoroutineScope()
    ActionRow(Icons.Filled.Keyboard, "Test spell checking", "See what your spell checker finds") {
        spellScope.launch {
            val sample = "this is a tesst of spelllcheck"
            val checker = org.hearth.messenger.ui.chat.SpellChecker(app)
            val found = if (checker.available()) checker.check(sample) else null
            checker.close()
            val id = android.provider.Settings.Secure.getString(app.contentResolver, "selected_spell_checker").orEmpty()
            val pkg = id.substringBefore('/')
            val label = runCatching { app.packageManager.getApplicationLabel(app.packageManager.getApplicationInfo(pkg, 0)).toString() }
                .getOrDefault(pkg.ifBlank { "none selected" })
            spellReport = SpellReport(
                checker = label, sample = sample,
                marks = found?.map { SpellMark(it.start, it.end, it.suggestions) },
            )
        }
    }
    spellReport?.let { report -> SpellReportDialog(report) { spellReport = null } }
    SectionLabel("Photos and nudges")
    val sendHd by app.prefs.sendHd.collectAsState()
    ToggleRow(Icons.Filled.PhotoLibrary, "Send photos and videos in HD", "Sharper and larger. Off sends a smaller copy that arrives faster.", sendHd) { on -> app.prefs.setSendHd(on) }
    val nudgeButton by app.prefs.nudgeButton.collectAsState()
    ToggleRow(org.hearth.messenger.ui.hearth.NudgeIcon, "Nudge button", "In the top bar of every chat. Off puts it in the paperclip menu.", nudgeButton) { on -> app.prefs.setNudgeButton(on) }
    SectionLabel("Calls")
    val mirrorSelf by app.prefs.mirrorSelfPicture.collectAsState()
    ToggleRow(Icons.Filled.Cameraswitch, "Mirror my own picture", "You see yourself like in a mirror. Others see you as you are.", mirrorSelf) { on -> app.prefs.setMirrorSelfPicture(on) }
    val flipFront by app.prefs.flipFrontCamera.collectAsState()
    ToggleRow(Icons.Filled.Cameraswitch, "Flip front camera for others", "On if people see you mirrored, with writing backwards", flipFront) { on -> app.prefs.setFlipFrontCamera(on) }
    val softwareEcho by app.prefs.softwareEcho.collectAsState()
            ToggleRow(
                Icons.Filled.Hearing, "Extra echo cancelling",
                if (app.prefs.softwareEchoByDefault) "Switched on for this phone, whose own does badly. Applies from the next call." else "On if the other person hears themselves back. Applies from the next call.",
                softwareEcho,
            ) { app.prefs.setSoftwareEcho(it) }
}

@Composable
internal fun EncryptionRows() {
    val context = LocalContext.current
    val app = context.hearth
            val e2ee by app.e2ee.status.collectAsState()
            val scope = rememberCoroutineScope()
            ActionRow(
                Icons.Filled.Lock, "End-to-end encryption",
                when (e2ee) {
                    org.hearth.messenger.data.E2eeStatus.Ready -> "This phone can read encrypted chats (key ${app.e2ee.latestKeyId})"
                    org.hearth.messenger.data.E2eeStatus.Waiting -> "Waiting to be let in from another device. Tap to check again."
                    org.hearth.messenger.data.E2eeStatus.None -> "Not set up yet. Tap to set up on this phone."
                    else -> "Checking…"
                },
            ) { scope.launch { runCatching { app.e2ee.init(createIfMissing = e2ee == org.hearth.messenger.data.E2eeStatus.None) } } }
}

@Composable
internal fun ToggleRow(icon: ImageVector, title: String, subtitle: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable { onChange(!checked) }.padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(20.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Spacer(Modifier.width(12.dp))
        Switch(checked = checked, onCheckedChange = onChange)
    }
}

@Composable
internal fun ActionRow(icon: ImageVector, title: String, subtitle: String, danger: Boolean = false, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, tint = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(20.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = if (danger) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Your name, your picture and the line under your name that your contacts see. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProfileScreen(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val me by app.repo.me.collectAsState()
    val scope = rememberCoroutineScope()
    var name by remember(me?.id) { mutableStateOf(me?.displayName ?: "") }
    var about by remember(me?.id) { mutableStateOf(me?.statusMessage ?: "") }
    var saving by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    val pick = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            runCatching {
                val bytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: return@runCatching
                app.repo.updateAvatar(bytes, context.contentResolver.getType(uri) ?: "image/jpeg")
            }.onFailure { error = it.message }
        }
    }

    Scaffold(
        topBar = {
            org.hearth.messenger.ui.components.SkyBar {
                TopAppBar(
                    title = { Text("Profile") },
                    navigationIcon = { IconButton(onClick = { nav.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                    colors = org.hearth.messenger.ui.components.skyBarColors(),
                )
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Box(Modifier.clickable { pick.launch("image/*") }) {
                UserAvatar(me, 110.dp)
                Box(
                    Modifier.align(Alignment.BottomEnd).size(36.dp)
                        .background(MaterialTheme.colorScheme.primary, androidx.compose.foundation.shape.CircleShape),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Filled.CameraAlt, "Change picture", tint = MaterialTheme.colorScheme.onPrimary, modifier = Modifier.size(20.dp)) }
            }
            Spacer(Modifier.height(24.dp))
            OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("Name") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(value = about, onValueChange = { about = it }, label = { Text("About") }, singleLine = true, modifier = Modifier.fillMaxWidth())
            Spacer(Modifier.height(8.dp))
            Text(me?.username ?: "", color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (error != null) Text(error!!, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 8.dp))
            Spacer(Modifier.height(20.dp))
            androidx.compose.material3.Button(
                onClick = {
                    saving = true
                    scope.launch {
                        runCatching { app.repo.updateProfile(name.trim().ifBlank { null }, about.trim()) }
                            .onSuccess { nav.back() }
                            .onFailure { error = it.message }
                        saving = false
                    }
                },
                enabled = !saving && name.isNotBlank(),
                modifier = Modifier.fillMaxWidth().height(50.dp),
            ) { Text("Save") }
        }
    }
}

/** What the spell check test found: null [marks] means the phone gave no spell checker, an empty list means it flagged nothing. */
private class SpellReport(val checker: String, val sample: String, val marks: List<SpellMark>?)

private class SpellMark(val start: Int, val end: Int, val suggestions: List<String>)

@Composable
private fun SpellReportDialog(report: SpellReport, onClose: () -> Unit) {
    val marks = report.marks
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Spell check test") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    when {
                        marks == null -> "No spell checker"
                        marks.isEmpty() -> "Nothing was marked"
                        else -> "Working: ${marks.size} ${if (marks.size == 1) "word" else "words"} marked"
                    },
                    style = MaterialTheme.typography.titleSmall,
                    color = if (marks.isNullOrEmpty()) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
                )
                val flagged = SpanStyle(color = MaterialTheme.colorScheme.error, textDecoration = androidx.compose.ui.text.style.TextDecoration.Underline, fontWeight = FontWeight.SemiBold)
                Text(
                    buildAnnotatedString {
                        append(report.sample)
                        for (m in marks.orEmpty()) addStyle(flagged, m.start.coerceIn(0, report.sample.length), m.end.coerceIn(0, report.sample.length))
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.surfaceVariant).padding(12.dp),
                )
                when {
                    marks == null -> Text("Switch one on in Android Settings, General management, Keyboard list and defaults.", style = MaterialTheme.typography.bodyMedium)
                    marks.isEmpty() -> Text("The checker did not flag the sample for this language.", style = MaterialTheme.typography.bodyMedium)
                    else -> Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        for (m in marks) {
                            Text(
                                buildAnnotatedString {
                                    withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(report.sample.substring(m.start.coerceIn(0, report.sample.length), m.end.coerceIn(0, report.sample.length))) }
                                    if (m.suggestions.isNotEmpty()) append("  \u2192  " + m.suggestions.take(4).joinToString(", "))
                                },
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        }
                    }
                }
                Text("Checker: ${report.checker}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Close") } },
    )
}


/** The look of the app: a skin, plus two switches that start from the skin but are always yours to change. */
@Composable
private fun SkinCards() {
    val app = LocalContext.current.hearth
    val skin by app.prefs.skin.collectAsState()
    Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        for ((s, wash) in listOf(
            org.hearth.messenger.ui.theme.Skin.Hybrid to listOf(Color(0xFF49A9D6), Color(0xFFEAF5FB)),
            org.hearth.messenger.ui.theme.Skin.Classic to listOf(Color.White, Color(0xFFFFDBCB)),
        )) Column(
            Modifier.weight(1f).clip(RoundedCornerShape(8.dp)).background(MaterialTheme.colorScheme.surface)
                .border(if (skin == s) 2.dp else 1.dp, if (skin == s) Color(0xFF2F93C4) else Color(0xFFD8E8F0), RoundedCornerShape(8.dp))
                .clickable { app.prefs.setSkin(s) }.padding(10.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Box(Modifier.fillMaxWidth().height(70.dp).clip(RoundedCornerShape(8.dp)).background(androidx.compose.ui.graphics.Brush.verticalGradient(wash)))
            Text(s.label, fontWeight = FontWeight.SemiBold)
            Text(s.blurb, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** What goes with a skin when it is handed on: its name and the few choices on top of it, as one line of text a person can paste. */
private fun skinExport(app: org.hearth.messenger.HearthApp): String {
    val o = org.json.JSONObject().put("hearth-skin", 1).put("skin", app.prefs.skin.value.name)
    app.prefs.saysCue.value?.let { o.put("saysCue", it) }; app.prefs.pictureTiles.value?.let { o.put("tiles", it) }; app.prefs.compactRows.value?.let { o.put("compact", it) }
    return o.toString()
}

private fun skinImport(app: org.hearth.messenger.HearthApp, text: String): Boolean = runCatching {
    val o = org.json.JSONObject(text.trim())
    if (o.optInt("hearth-skin", 0) != 1) return false
    app.prefs.setSkin(org.hearth.messenger.ui.theme.Skin.valueOf(o.getString("skin")))
    app.prefs.setSaysCue(if (o.has("saysCue")) o.getBoolean("saysCue") else null)
    app.prefs.setPictureTiles(if (o.has("tiles")) o.getBoolean("tiles") else null)
    app.prefs.setCompactRows(if (o.has("compact")) o.getBoolean("compact") else null)
    true
}.getOrDefault(false)

@Composable
private fun SkinRows(top: Boolean) {
    val context = LocalContext.current
    val app = context.hearth
    val skin by app.prefs.skin.collectAsState()
    val saysCue by app.prefs.saysCue.collectAsState()
    val tiles by app.prefs.pictureTiles.collectAsState()
    val compact by app.prefs.compactRows.collectAsState()
    val spec = org.hearth.messenger.ui.theme.LocalAppSkin.current
    var dialog by remember { mutableStateOf(false) }
    var share by remember { mutableStateOf(false) }
    var importNote by remember { mutableStateOf<String?>(null) }
    if (top) { SkinCards(); ActionRow(Icons.Filled.Palette, "Skin", skin.label + " \u00B7 import or export a skin") { share = true } }
    if (!top) {
        ToggleRow(Icons.Filled.Palette, "\u201CName says:\u201D lines", "Who is speaking above a run of messages", saysCue ?: spec.saysCue) { app.prefs.setSaysCue(it) }
        ToggleRow(Icons.Filled.Palette, "Framed picture tiles", "Square pictures, green ring when online", tiles ?: spec.tiles) { app.prefs.setPictureTiles(it) }
        ToggleRow(Icons.Filled.Palette, "Compact rows", "Lists of people use 20 dp rows. Off gives roomier ones", compact ?: (skin == org.hearth.messenger.ui.theme.Skin.Hybrid)) { app.prefs.setCompactRows(it) }
    }
    if (top && share) AlertDialog(
        onDismissRequest = { share = false; importNote = null },
        title = { Text("Skin") },
        text = {
            Column {
                Text("Export puts this skin and your choices on top of it into a line of text you can send. Import takes one from the clipboard.", style = MaterialTheme.typography.bodySmall)
                importNote?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.primary) }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val clip = context.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
                val text = clip.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString().orEmpty()
                importNote = if (skinImport(app, text)) "Skin imported from the clipboard." else "The clipboard has no skin in it."
            }) { Text("Import from clipboard") }
        },
        dismissButton = {
            Row {
                TextButton(onClick = {
                    val send = android.content.Intent(android.content.Intent.ACTION_SEND).setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, skinExport(app))
                    context.startActivity(android.content.Intent.createChooser(send, "Export skin").addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
                }) { Text("Export") }
                TextButton(onClick = { share = false; importNote = null }) { Text("Close") }
            }
        },
    )
    if (!top && (saysCue != null || tiles != null || compact != null)) ActionRow(Icons.Filled.Refresh, "Follow the skin again", "Forget the choices above that you changed") {
        app.prefs.setSaysCue(null); app.prefs.setPictureTiles(null); app.prefs.setCompactRows(null)
    }
    if (!top) Text("Your choices always win over the skin. Switching skin never changes your accent, theme or wallpaper unless you ask.", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
}

