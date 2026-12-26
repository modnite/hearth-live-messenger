package org.hearth.messenger.ui.hearth.settings

import org.hearth.messenger.data.canSwitchVoiceNotes
import org.hearth.messenger.data.voiceNotesOff
import org.hearth.messenger.ui.back
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.widthIn
import org.hearth.messenger.ui.hearth.HearthSlider
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import org.hearth.messenger.BuildConfig
import org.hearth.messenger.data.E2eeStatus
import org.hearth.messenger.data.ServerInfo
import org.hearth.messenger.data.TwoStepStatus
import org.hearth.messenger.hearth
import org.hearth.messenger.notify.Delivery
import org.hearth.messenger.ui.ThemeMode
import org.hearth.messenger.ui.chat.SpellChecker
import org.hearth.messenger.ui.chat.Wallpapers
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.CapsTitle
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthCard
import org.hearth.messenger.ui.hearth.HearthDialog
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.HearthMenu
import org.hearth.messenger.ui.hearth.HearthSwitch
import org.hearth.messenger.ui.hearth.MenuItem
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.SettingRow
import org.hearth.messenger.ui.settings.passwordProblem
import org.hearth.messenger.ui.settings.revealWhenFocused
import org.hearth.messenger.ui.settings.usernameProblem
import org.hearth.messenger.ui.theme.LocalAppSkin
import org.hearth.messenger.ui.theme.Skin

/**
 * The Hearth settings pages over Hearth Live Messenger's preferences, repository and API. [page] is the same key the old pages used
 * ("notifications", "appearance", "chats", "backup", "twostep", "account", "online", "about").
 */
@Composable
fun HearthSettingsPage(nav: NavHostController, page: String) {
    when (page) {
        "notifications", "sounds" -> NotificationsBinder(nav)
        "appearance" -> AppearanceBinder(nav)
        "chats" -> ChatsBinder(nav)
        "backup", "encryption" -> HearthBackupPage(nav)
        "twostep" -> TwoStepBinder(nav)
        "account" -> AccountBinder(nav)
        "online" -> OnlineBinder(nav)
        "about" -> AboutBinder(nav)
        else -> SettingsPage("Settings", { nav.back() }) {}
    }
}

private fun toast(context: android.content.Context, text: String) = Toast.makeText(context, text, Toast.LENGTH_LONG).show()

private fun open(context: android.content.Context, url: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}

// ---------------------------------------------------------------------------------------------------------------- notifications

@Composable
private fun NotificationsBinder(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val notifications by app.prefs.notificationsOn.collectAsState()
    val instant by app.prefs.instantDelivery.collectAsState()
    val previews by app.prefs.previews.collectAsState()
    val lowBattery by app.prefs.lowBatteryAlerts.collectAsState()
    val soundsOn by app.prefs.soundsOn.collectAsState()
    val messageSound by app.prefs.messageSound.collectAsState()
    val callSound by app.prefs.callSound.collectAsState()
    var tell by remember { mutableStateOf(app.updater.notifyEnabled) }

    fun chosen(result: ActivityResult): Pair<Boolean, String?> {
        if (result.resultCode != Activity.RESULT_OK) return false to null
        val uri = result.data?.getParcelableExtra<Uri>(RingtoneManager.EXTRA_RINGTONE_PICKED_URI)
        return true to (uri?.toString() ?: "silent")
    }
    val pickMessage = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val (ok, v) = chosen(r); if (ok) { app.prefs.setMessageSound(v); app.notifier.createChannels() }
    }
    val pickCall = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val (ok, v) = chosen(r); if (ok) { app.prefs.setCallSound(v); app.notifier.createChannels() }
    }
    fun picker(type: Int, title: String, current: String?) = Intent(RingtoneManager.ACTION_RINGTONE_PICKER)
        .putExtra(RingtoneManager.EXTRA_RINGTONE_TYPE, type).putExtra(RingtoneManager.EXTRA_RINGTONE_TITLE, title)
        .putExtra(RingtoneManager.EXTRA_RINGTONE_SHOW_SILENT, true).putExtra(RingtoneManager.EXTRA_RINGTONE_SHOW_DEFAULT, true)
        .putExtra(RingtoneManager.EXTRA_RINGTONE_EXISTING_URI, current?.takeIf { it != "silent" }?.let { Uri.parse(it) })
    fun soundName(choice: String?): String = when (choice) {
        null -> "Hearth"
        "silent" -> "None"
        else -> runCatching { RingtoneManager.getRingtone(context, Uri.parse(choice)).getTitle(context) }.getOrNull() ?: "Custom sound"
    }

    NotificationSettingsView(
        state = NotificationState(
            alerts = notifications, instantDelivery = instant, showText = previews, lowBatteryInCalls = lowBattery, inChatSounds = soundsOn,
            messageSound = soundName(messageSound), ringtone = soundName(callSound), nudgeSound = "",
            updateNotify = tell, customSounds = messageSound != null || callSound != null,
        ),
        onBack = { nav.back() },
        onAlerts = { app.prefs.setNotifications(it); Delivery.apply(app) },
        onInstantDelivery = { app.prefs.setInstantDelivery(it); Delivery.apply(app) },
        onShowText = { app.prefs.setPreviews(it) },
        onBatterySettings = {
            val pm = context.getSystemService(PowerManager::class.java)
            val intent = if (pm.isIgnoringBatteryOptimizations(context.packageName)) Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
            else Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${context.packageName}"))
            runCatching { context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        },
        onLowBattery = { app.prefs.setLowBatteryAlerts(it) },
        onInChatSounds = { app.prefs.setSoundsOn(it) },
        onMessageSound = { pickMessage.launch(picker(RingtoneManager.TYPE_NOTIFICATION, "Message sound", messageSound)) },
        onRingtone = { pickCall.launch(picker(RingtoneManager.TYPE_RINGTONE, "Call ringtone", callSound)) },
        onNudgeSound = {},
        onTryAlert = { app.notifier.test() },
        onOwnSounds = { app.prefs.setMessageSound(null); app.prefs.setCallSound(null); app.notifier.createChannels() },
        onUpdateNotify = { tell = it; app.updater.notifyEnabled = it },
    )
}

// ---------------------------------------------------------------------------------------------------------------- appearance

/** The accent colours on offer, the same as before; null follows Hearth's own blue. */
private val Accents = listOf(
    "Hearth default" to null,
    "Blue" to 0xFF2F6FED.toInt(),
    "Teal" to 0xFF0F9D8A.toInt(),
    "Green" to 0xFF2E9E4F.toInt(),
    "Yellow" to 0xFFE0A100.toInt(),
    "Red" to 0xFFD93025.toInt(),
    "Pink" to 0xFFD6336C.toInt(),
    "Purple" to 0xFF7048E8.toInt(),
    "Graphite" to 0xFF607D8B.toInt(),
)

private fun parseHex(text: String): Int? {
    val t = text.trim().removePrefix("#")
    if (t.length != 6) return null
    return t.toIntOrNull(16)?.let { 0xFF000000.toInt() or it }
}

private val Themes = listOf(ThemeMode.System to "Same as the phone", ThemeMode.Light to "Light", ThemeMode.Dark to "Dark", ThemeMode.Black to "Black (OLED)")

private enum class Pick { Theme, Accent, Hex, Density, Wallpaper }

@Composable
private fun AppearanceBinder(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val theme by app.prefs.theme.collectAsState()
    val accent by app.prefs.accent.collectAsState()
    val dynamic by app.prefs.dynamicColor.collectAsState()
    val saysCue by app.prefs.saysCue.collectAsState()
    val tiles by app.prefs.pictureTiles.collectAsState()
    val compact by app.prefs.compactRows.collectAsState()
    val skin by app.prefs.skin.collectAsState()
    val wallpaper by app.prefs.wallpaper.collectAsState()
    val doodles by app.prefs.doodles.collectAsState()
    val spec = LocalAppSkin.current
    var pick by remember { mutableStateOf<Pick?>(null) }
    var hex by remember { mutableStateOf("") }

    val compactNow = compact ?: false
    val pickPhoto = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null && Wallpapers.savePhoto(context, uri)) { app.prefs.photoChanged(); app.prefs.setWallpaper(Wallpapers.PHOTO) }
    }

    AppearanceSettingsView(
        state = AppearanceState(
            themeOptions = Themes.first { it.first == theme }.second,
            accent = if (accent == null) "Hearth default" else Accents.firstOrNull { it.second == accent }?.first ?: "Your colour",
            usePhoneColours = dynamic, nameSays = saysCue ?: true, framedTiles = tiles ?: true,
            density = if (compactNow) "Compact" else "Comfortable", wallpaper = Wallpapers.label(wallpaper, doodles),
            showPhoneColours = Build.VERSION.SDK_INT >= 31,
        ),
        onBack = { nav.back() },
        onTheme = { pick = Pick.Theme },
        onAccent = { hex = ""; pick = Pick.Accent },
        onUsePhoneColours = { app.prefs.setDynamicColor(it) },
        onNameSays = { app.prefs.setSaysCue(it) },
        onFramedTiles = { app.prefs.setPictureTiles(it) },
        onDensity = { pick = Pick.Density },
        onWallpaper = { pick = Pick.Wallpaper },
        onReset = {
            app.prefs.setTheme(ThemeMode.System); app.prefs.setDynamicColor(false); app.prefs.setAccent(null)
            app.prefs.setSaysCue(null); app.prefs.setPictureTiles(null); app.prefs.setCompactRows(null)
            app.prefs.setWallpaper(Wallpapers.DEFAULT); app.prefs.setDoodles(true); app.prefs.setWallpaperDim(0)
        },
    )

    val close = { pick = null }
    when (pick) {
        null -> {}
        Pick.Theme -> HearthMenu("Theme", Themes.map { (mode, label) -> MenuItem(label, checked = theme == mode) { app.prefs.setTheme(mode) } }, close)
        Pick.Accent -> HearthMenu(
            "Accent colour",
            Accents.map { (label, argb) -> MenuItem(label, checked = argb == accent) { app.prefs.setAccent(argb) } } +
                MenuItem("Your colour", checked = accent != null && Accents.none { it.second == accent }) { pick = Pick.Hex },
            close,
        )
        Pick.Hex -> {
            // Opened from the menu: remember what was in use, so Cancel can put it back after a live preview.
            val previous = remember { accent }
            YourColourPicker(previous, onLive = { app.prefs.setAccent(it) }, onDismiss = close)
        }
        Pick.Density -> HearthMenu(
            "Density",
            listOf(
                MenuItem("Comfortable", checked = !compactNow) { app.prefs.setCompactRows(false) },
                MenuItem("Compact", checked = compactNow) { app.prefs.setCompactRows(true) },
            ),
            close,
        )
        Pick.Wallpaper -> WallpaperDialog(
            onPickPhoto = { pickPhoto.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            onDismiss = close,
        )
    }
}

/** The chat wallpaper: its kind, a photo from the gallery, the doodles and the dimming. */
@Composable
private fun WallpaperDialog(onPickPhoto: () -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val app = context.hearth
    val choice by app.prefs.wallpaper.collectAsState()
    val doodles by app.prefs.doodles.collectAsState()
    val dim by app.prefs.wallpaperDim.collectAsState()
    val version by app.prefs.wallpaperVersion.collectAsState()
    val hasPhoto = remember(version) { Wallpapers.photoFile(context).exists() }
    val options = Wallpapers.presets + (if (hasPhoto) listOf(Wallpapers.PHOTO to "Your photo") else emptyList())
    HearthDialog(
        "Chat wallpaper", "Done", onConfirm = {}, onDismiss = onDismiss, showCancel = false,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            options.forEach { (id, name) ->
                Row(Modifier.fillMaxWidth().clickable { app.prefs.setWallpaper(id) }.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(name, style = H.body, modifier = Modifier.weight(1f))
                    if (choice == id) Text("✓", style = H.bold.copy(color = H.Accent))
                }
            }
            Text(
                if (hasPhoto) "Choose another photo" else "Choose a photo", style = H.bold.copy(color = H.Accent),
                modifier = Modifier.fillMaxWidth().clickable(onClick = onPickPhoto).padding(vertical = 8.dp),
            )
            if (choice != Wallpapers.PHOTO) Row(
                Modifier.fillMaxWidth().clickable { app.prefs.setDoodles(!doodles) }.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Doodles", style = H.body, modifier = Modifier.weight(1f))
                HearthSwitch(doodles, { app.prefs.setDoodles(it) })
            }
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Dimming", style = H.body)
                HearthSlider(dim, { if (it != dim) app.prefs.setWallpaperDim(it) }, min = 0, max = 70, modifier = Modifier.weight(1f))
                Text("$dim%", style = H.body, modifier = Modifier.widthIn(min = 36.dp))
            }
            PillButton("Reset", ButtonKind.Plain) { app.prefs.setWallpaper(Wallpapers.DEFAULT); app.prefs.setDoodles(true); app.prefs.setWallpaperDim(0) }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- chats and calls

/** What the spell check test found: null [marks] means the phone gave no spell checker, an empty list means it flagged nothing. */
private class SpellReport(val checker: String, val sample: String, val marks: List<SpellMark>?)
private class SpellMark(val start: Int, val end: Int, val suggestions: List<String>)

@Composable
private fun ChatsBinder(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    val enterSends by app.prefs.enterSends.collectAsState()
    val readAloud by app.prefs.readAloud.collectAsState()
    val spellCheck by app.prefs.spellCheck.collectAsState()
    val sendHd by app.prefs.sendHd.collectAsState()
    val nudgeButton by app.prefs.nudgeButton.collectAsState()
    val mirrorSelf by app.prefs.mirrorSelfPicture.collectAsState()
    val flipFront by app.prefs.flipFrontCamera.collectAsState()
    val softwareEcho by app.prefs.softwareEcho.collectAsState()
    val lessNoise by app.prefs.lessNoise.collectAsState()
    val e2ee by app.e2ee.status.collectAsState()
    var spellReport by remember { mutableStateOf<SpellReport?>(null) }
    var clearPins by remember { mutableStateOf(false) }

    val myself by app.repo.me.collectAsState()
    ChatCallSettingsView(
        state = ChatCallState(
            enterSends = enterSends, readAloud = readAloud, checkSpelling = spellCheck, hdMedia = sendHd, nudgeButton = nudgeButton,
            mirrorOwnPicture = mirrorSelf, flipFrontCamera = flipFront, extraEchoCancelling = softwareEcho, lessNoise = lessNoise,
            keyLine = encryptionLine(app.e2ee.latestKeyId, e2ee),
            voiceNotes = myself?.takeIf { it.canSwitchVoiceNotes }?.let { !it.voiceNotesOff },
        ),
        onBack = { nav.back() },
        onEnterSends = { app.prefs.setEnterSends(it) },
        onReadAloud = { app.prefs.setReadAloud(it) },
        onCheckSpelling = { app.prefs.setSpellCheck(it) },
        onTestSpelling = {
            scope.launch {
                val sample = "this is a tesst of spelllcheck"
                val checker = SpellChecker(app)
                val found = if (checker.available()) checker.check(sample) else null
                checker.close()
                val id = Settings.Secure.getString(app.contentResolver, "selected_spell_checker").orEmpty()
                val pkg = id.substringBefore('/')
                val label = runCatching { app.packageManager.getApplicationLabel(app.packageManager.getApplicationInfo(pkg, 0)).toString() }
                    .getOrDefault(pkg.ifBlank { "none selected" })
                spellReport = SpellReport(label, sample, found?.map { SpellMark(it.start, it.end, it.suggestions) })
            }
        },
        onHdMedia = { app.prefs.setSendHd(it) },
        onNudgeButton = { app.prefs.setNudgeButton(it) },
        onMirror = { app.prefs.setMirrorSelfPicture(it) },
        onFlipFront = { app.prefs.setFlipFrontCamera(it) },
        onExtraEcho = { app.prefs.setSoftwareEcho(it) },
        onLessNoise = { app.prefs.setLessNoise(it) },
        onCheckKey = { scope.launch { runCatching { app.e2ee.init(createIfMissing = e2ee == E2eeStatus.None) } } },
        onClearPins = { clearPins = true },
        onVoiceNotes = { on -> scope.launch { runCatching { app.repo.setVoiceNotes(on) }.onFailure { toast(context, it.message ?: "Could not change that.") } } },
    )

    // Bulk purge of my pinned history in every chat (closed banners stay closed).
    if (clearPins) HearthDialog(
        "Clear pinned history in every chat?", "Clear", danger = true,
        onConfirm = { scope.launch { runCatching { app.repo.purgeAllPins() }.onFailure { toast(context, it.message ?: "Could not clear pinned history.") } } },
        onDismiss = { clearPins = false },
    )

    spellReport?.let { report ->
        val marks = report.marks
        HearthDialog("Spell check test", "Close", onConfirm = {}, onDismiss = { spellReport = null }, showCancel = false) {
            Column(Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    when {
                        marks == null -> "No spell checker"
                        marks.isEmpty() -> "Nothing was marked"
                        else -> "Working: ${marks.size} ${if (marks.size == 1) "word" else "words"} marked"
                    },
                    style = H.bold.copy(color = if (marks.isNullOrEmpty()) H.Danger else H.Accent),
                )
                val flagged = SpanStyle(color = H.Danger, textDecoration = TextDecoration.Underline, fontWeight = FontWeight.SemiBold)
                Text(
                    buildAnnotatedString {
                        append(report.sample)
                        for (m in marks.orEmpty()) addStyle(flagged, m.start.coerceIn(0, report.sample.length), m.end.coerceIn(0, report.sample.length))
                    },
                    style = H.body, modifier = Modifier.fillMaxWidth().clip(androidx.compose.foundation.shape.RoundedCornerShape(8.dp)).background(H.TagServer).padding(10.dp),
                )
                for (m in marks.orEmpty()) Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(report.sample.substring(m.start.coerceIn(0, report.sample.length), m.end.coerceIn(0, report.sample.length))) }
                        if (m.suggestions.isNotEmpty()) append("  \u2192  " + m.suggestions.take(4).joinToString(", "))
                    },
                    style = H.body,
                )
                Text("Checker: ${report.checker}", style = H.small)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- two-step

private fun groupedSecret(secret: String) = secret.chunked(4).joinToString(" ")

@Composable
private fun TwoStepBinder(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf<TwoStepStatus?>(null) }
    var setup by remember { mutableStateOf<Pair<String, String>?>(null) } // secret and the otpauth address
    var recovery by remember { mutableStateOf<List<String>?>(null) }
    var code by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var turningOff by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    suspend fun refresh() { runCatching { app.api.twoStep() }.onSuccess { status = it }.onFailure { error = it.message } }
    LaunchedEffect(Unit) { refresh() }
    fun run(block: suspend () -> Unit) {
        scope.launch {
            busy = true; error = null
            runCatching { block() }.onFailure { error = it.message ?: "Something went wrong." }
            busy = false
        }
    }
    fun copy(label: String, text: String) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(label, text))
        Toast.makeText(context, "Copied.", Toast.LENGTH_SHORT).show()
    }
    val saveCodes = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { uri: Uri? ->
        val codes = recovery
        if (uri != null && codes != null) scope.launch(Dispatchers.IO) {
            runCatching { context.contentResolver.openOutputStream(uri)?.use { it.write(codes.joinToString("\n").toByteArray()) } }
        }
    }

    val s = status
    val pending = setup
    if (s != null && !s.enabled && pending != null) {
        val (secret, uri) = pending
        TwoStepSettingsView(
            state = TwoStepState(groupedSecret(secret), code, emptyList()),
            onBack = { nav.back() }, onCode = { code = it },
            onTurnOn = {
                if (code.isNotBlank() && !busy) run { recovery = app.api.twoStepEnable(code.trim()).recovery; setup = null; code = ""; refresh() }
            },
            onCopyCodes = {}, onSaveCodes = {}, onTurnOff = {},
            showQr = false, showCodes = false, showOff = false,
            onCopyKey = { copy("Two-step key", secret) },
            onOpenInApp = {
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(uri)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    .onFailure { toast(context, "No authenticator app found. Type the key in by hand.") }
            },
            onCancel = { setup = null; code = ""; error = null },
            error = error,
        )
    } else SettingsPage("Two-step sign-in", { nav.back() }) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            HearthCard {
                when {
                    s == null -> Text(error ?: "Loading…", style = H.body)
                    s.enabled -> {
                        Text("Two-step sign-in is on", style = H.bold.copy(color = H.Section))
                        Text("${s.recoveryLeft} recovery ${if (s.recoveryLeft == 1) "code is" else "codes are"} left", style = H.body)
                        PillButton("Turn off two-step", ButtonKind.Danger) { turningOff = true }
                    }
                    else -> {
                        Text("Two-step sign-in is off", style = H.bold.copy(color = H.Section))
                        PillButton("Turn on", ButtonKind.Primary, enabled = !busy) { run { val r = app.api.twoStepSetup(); setup = r.secret to r.uri } }
                    }
                }
            }
            error?.let { if (s != null) Text(it, style = H.body.copy(color = H.Danger)) }
        }
    }

    recovery?.let { codes ->
        HearthDialog("Your recovery codes", "I have saved them", onConfirm = {}, onDismiss = { recovery = null }, showCancel = false, dismissOutside = false) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(codes.chunked(2).joinToString("\n") { it.joinToString(" \u00B7 ") }, style = H.body.copy(fontFamily = FontFamily.Monospace))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PillButton("Copy") { copy("Recovery codes", codes.joinToString("\n")) }
                    PillButton("Save as file") { saveCodes.launch("hearth-recovery-codes.txt") }
                }
            }
        }
    }

    if (turningOff) HearthDialog(
        "Turn off two-step sign-in", "Turn off",
        onConfirm = {
            // Read now: closing the dialog empties both boxes before the request starts.
            val (pw, c) = password to code.trim()
            run { app.api.twoStepDisable(pw, c); refresh() }
        },
        onDismiss = { turningOff = false; password = ""; code = "" },
        danger = true, confirmEnabled = password.isNotEmpty() && code.isNotBlank() && !busy,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            HearthField(password, { password = it }, "Password", visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(keyboardType = KeyboardType.Password))
            HearthField(code, { code = it }, "Code from the app, or a recovery code")
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- username and password

@Composable
private fun AccountBinder(nav: NavHostController) {
    val app = LocalContext.current.hearth
    val scope = rememberCoroutineScope()
    val me by app.repo.me.collectAsState()
    var name by remember { mutableStateOf("") }
    var namePassword by remember { mutableStateOf("") }
    var nameNote by remember { mutableStateOf<Pair<Boolean, String>?>(null) }
    var current by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var again by remember { mutableStateOf("") }
    var passNote by remember { mutableStateOf<Pair<Boolean, String>?>(null) }
    var busy by remember { mutableStateOf(false) }
    val password = PasswordVisualTransformation()
    val passwordKeys = KeyboardOptions(keyboardType = KeyboardType.Password)

    SettingsPage("Username and password", { nav.back() }) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            HearthCard {
                Text("Username \u00B7 ${me?.username.orEmpty()}", style = H.bold.copy(color = H.Section))
                HearthField(name, { name = it }, "New username", Modifier.revealWhenFocused())
                HearthField(namePassword, { namePassword = it }, "Password", Modifier.revealWhenFocused(), visual = password, keyboard = passwordKeys)
                PillButton("Change username", ButtonKind.Primary, enabled = !busy && name.isNotBlank() && namePassword.isNotEmpty()) {
                    val problem = usernameProblem(name.trim(), me?.username.orEmpty())
                    if (problem != null) { nameNote = false to problem; return@PillButton }
                    busy = true
                    scope.launch {
                        runCatching { app.repo.changeUsername(name, namePassword) }
                            .onSuccess { nameNote = true to "You are now ${name.trim()}."; name = ""; namePassword = "" }
                            .onFailure { nameNote = false to (it.message ?: "Something went wrong.") }
                        busy = false
                    }
                }
                nameNote?.let { (ok, text) -> Text(text, style = H.body.copy(color = if (ok) H.Accent else H.Danger)) }
            }
            HearthCard {
                Text("Password", style = H.bold.copy(color = H.Section))
                HearthField(current, { current = it }, "Current password", Modifier.revealWhenFocused(), visual = password, keyboard = passwordKeys)
                HearthField(next, { next = it }, "New password", Modifier.revealWhenFocused(), visual = password, keyboard = passwordKeys)
                HearthField(again, { again = it }, "New password again", Modifier.revealWhenFocused(), visual = password, keyboard = passwordKeys)
                PillButton("Change password", ButtonKind.Primary, enabled = !busy && current.isNotEmpty() && next.isNotEmpty() && again.isNotEmpty()) {
                    val problem = passwordProblem(next, again)
                    if (problem != null) { passNote = false to problem; return@PillButton }
                    busy = true
                    val newPassword = next
                    scope.launch {
                        runCatching { app.repo.changePassword(current, newPassword) }
                            .onSuccess {
                                // Backups carry the key under the account password, so the key is put under the new one.
                                app.scope.launch(Dispatchers.Default) { runCatching { app.backup.sync.passwordChanged(newPassword) } }
                                passNote = true to "Password changed."
                                current = ""; next = ""; again = ""
                            }
                            .onFailure { passNote = false to (it.message ?: "Something went wrong.") }
                        busy = false
                    }
                }
                passNote?.let { (ok, text) -> Text(text, style = H.body.copy(color = if (ok) H.Accent else H.Danger)) }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- GIFs and stickers

@Composable
private fun OnlineBinder(nav: NavHostController) {
    // Sticker packs: the server's (add, remove, order) and Signal's. GIF search needs nothing here: the server holds the key.
    org.hearth.messenger.ui.chat.StickerStore(onClose = { nav.back() })
}

// ---------------------------------------------------------------------------------------------------------------- about

/** Where the source of each part lives. */
private val Repos = listOf(
    "Hearth for Android" to "https://github.com/modnite/hearth-live-messenger",
    "Hearth web" to "https://github.com/modnite/ember-web",
    "Hearth for desktop" to "https://github.com/modnite/hearth-live-messenger",
    "Hearth server" to "https://github.com/modnite/hearth-server",
)

@Composable
private fun AboutBinder(nav: NavHostController) {
    val context = LocalContext.current
    val app = context.hearth
    val scope = rememberCoroutineScope()
    var info by remember { mutableStateOf<ServerInfo?>(null) }
    var failed by remember { mutableStateOf(false) }
    val available by app.updater.available.collectAsState()
    val crashReports by app.prefs.crashReports.collectAsState()
    var status by remember { mutableStateOf<String?>(null) }
    var show by remember { mutableStateOf(false) }
    var downloading by remember { mutableFloatStateOf(-1f) }

    LaunchedEffect(app.store.server) {
        runCatching { app.api.serverInfo() }.onSuccess { info = it; failed = false }.onFailure { failed = true }
    }
    val server = info
    val serverLine = when {
        server != null -> listOfNotNull(server.name?.takeIf { it.isNotBlank() }, server.version?.takeIf { it.isNotBlank() }?.let { "version $it" }).joinToString(", ").ifBlank { "Answers, no version given" }
        failed -> "Could not reach the server"
        else -> "Checking…"
    }

    SettingsPage("About", { nav.back() }) {
        CapsTitle("Versions")
        SettingRow("Hearth for Android", "Version ${BuildConfig.VERSION_NAME}")
        SettingRow(app.store.server.removePrefix("https://"), serverLine)
        CapsTitle("Updates")
        SettingRow(
            if (available != null) "Update available" else "Check for updates",
            if (downloading >= 0f) "Downloading ${(downloading * 100).toInt()}%"
            else status ?: available?.let { "Version ${it.version} is available" } ?: "You have ${BuildConfig.VERSION_NAME}",
            onClick = {
                if (downloading >= 0f) return@SettingRow
                if (available != null) show = true
                else scope.launch {
                    status = "Checking…"
                    app.updater.check().onSuccess { status = if (it == null) "You have the latest version." else null; if (it != null) show = true }
                        .onFailure { status = "Could not check: ${it.message ?: "no connection"}" }
                }
            },
        )
        CapsTitle("Source code")
        for ((title, url) in Repos) SettingRow(title, onClick = { open(context, url) })
        CapsTitle("Crash reports")
        SwitchRow("Send crash reports", crashReports, { app.prefs.setCrashReports(it) })
    }

    if (show) available?.let { u ->
        HearthDialog(
            "Hearth ${u.version} is available", "Update", onConfirm = {
                // Android only installs apps from sources the person has allowed; the first time it has to be allowed for Hearth.
                if (!context.packageManager.canRequestPackageInstalls()) {
                    toast(context, "Allow Hearth to install updates, then tap Update again.")
                    context.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                } else {
                    downloading = 0f
                    app.scope.launch {
                        runCatching { app.updater.download(u) { downloading = it } }
                            .onSuccess { app.updater.install(it) }
                            .onFailure { toast(context, it.message ?: "The download failed.") }
                        downloading = -1f
                    }
                }
            },
            onDismiss = { show = false },
            text = listOfNotNull(
                u.notes.takeIf { it.isNotBlank() }?.take(600),
                if (u.size > 0) "Download: ${"%.0f".format(u.size / 1048576.0)} MB" else null,
            ).joinToString("\n\n").ifBlank { null },
        )
    }
}
