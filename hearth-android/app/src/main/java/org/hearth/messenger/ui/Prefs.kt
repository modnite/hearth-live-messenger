package org.hearth.messenger.ui

import android.os.Build
import org.hearth.messenger.ui.chat.Wallpapers
import org.hearth.messenger.ui.theme.Skin

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.put

enum class ThemeMode { System, Light, Dark, Black }

/** Small settings that belong to this phone: how it looks, how loud notifications are. */
class Prefs(context: Context) {
    private val p = context.getSharedPreferences(org.hearth.messenger.data.StoredNames.PREFS, Context.MODE_PRIVATE)

    /** Reads every [setting] again, for when a backup's were just written under them. */
    private val rereads = mutableListOf<() -> Unit>()

    /** What the screens follow for one saved setting. */
    private fun <T> setting(read: () -> T): MutableStateFlow<T> = MutableStateFlow(read()).also { flow -> rereads += { flow.value = read() } }

    private val _appearanceSetup = MutableStateFlow(p.getBoolean("appearanceSetupPending", p.all.isEmpty()))
    val appearanceSetup: StateFlow<Boolean> = _appearanceSetup.asStateFlow()
    init { if (_appearanceSetup.value) p.edit().putBoolean("appearanceSetupPending", true).apply() }
    fun finishAppearanceSetup() {
        p.edit().putBoolean("appearanceSetupPending", false).apply()
        _appearanceSetup.value = false
    }

    // Skin: Hybrid is the default look for everyone. Anyone who has chosen a skin keeps their choice; the Classic skin stays one tap away.
    private val _skin = setting { Skin.entries.getOrElse(p.getInt("skin", Skin.Hybrid.ordinal)) { Skin.Hybrid } }
    val skin: StateFlow<Skin> = _skin.asStateFlow()
    fun setSkin(s: Skin) { p.edit().putInt("skin", s.ordinal).apply(); _skin.value = s }

    /** "Name says:" above a run of messages. Null means follow the skin. */
    private val _saysCue = setting { if (p.contains("saysCue")) p.getBoolean("saysCue", false) else null }
    val saysCue: StateFlow<Boolean?> = _saysCue.asStateFlow()
    fun setSaysCue(v: Boolean?) { if (v == null) p.edit().remove("saysCue").apply() else p.edit().putBoolean("saysCue", v).apply(); _saysCue.value = v }

    /** Framed square picture tiles instead of round pictures. Null means follow the skin. */
    /** Row height in lists of people: compact (the skin's own, 20 dp) or comfortable. Null follows the skin. */
    private val _compact = setting { if (p.contains("compactRows")) p.getBoolean("compactRows", true) else null }
    val compactRows: StateFlow<Boolean?> = _compact.asStateFlow()
    fun setCompactRows(v: Boolean?) { if (v == null) p.edit().remove("compactRows").apply() else p.edit().putBoolean("compactRows", v).apply(); _compact.value = v }

    private val _tiles = setting { if (p.contains("pictureTiles")) p.getBoolean("pictureTiles", false) else null }
    val pictureTiles: StateFlow<Boolean?> = _tiles.asStateFlow()
    fun setPictureTiles(v: Boolean?) { if (v == null) p.edit().remove("pictureTiles").apply() else p.edit().putBoolean("pictureTiles", v).apply(); _tiles.value = v }

    private val _theme = setting { ThemeMode.entries.getOrElse(p.getInt("theme", 0)) { ThemeMode.System } }
    val theme: StateFlow<ThemeMode> = _theme.asStateFlow()
    fun setTheme(mode: ThemeMode) {
        p.edit().putInt("theme", mode.ordinal).apply()
        _theme.value = mode
    }

    // Which emoji get used for reactions, and how often: the quick bar always shows the six used most (the usual ones fill the gaps).
    private val usage = LinkedHashMap<String, Int>().also { m ->
        p.getString("emojiUse", "")?.lineSequence()?.forEach { line ->
            val parts = line.split('\t')
            if (parts.size == 2) parts[1].toIntOrNull()?.let { m[parts[0]] = it }
        }
    }
    private fun topSix(): List<String> {
        val used = usage.entries.sortedByDescending { it.value }.map { it.key }.take(6)
        return (used + listOf("👍", "❤️", "😂", "😮", "😢", "🙏")).distinct().take(6)
    }
    private val _quick = MutableStateFlow(topSix())
    val quickReactions: StateFlow<List<String>> = _quick.asStateFlow()
    fun useEmoji(emoji: String) {
        usage[emoji] = (usage[emoji] ?: 0) + 1
        // Keep the list from growing for ever: the 60 most used.
        if (usage.size > 60) usage.entries.sortedBy { it.value }.take(usage.size - 60).forEach { usage.remove(it.key) }
        p.edit().putString("emojiUse", usage.entries.joinToString("\n") { it.key + "\t" + it.value }).apply()
        _quick.value = topSix()
    }

    // Sounds: null is the phone's default; "silent" is none; otherwise the chosen sound's address.
    private val _messageSound = setting { p.getString("messageSound", null) }
    val messageSound: StateFlow<String?> = _messageSound.asStateFlow()
    fun setMessageSound(uri: String?) { p.edit().putString("messageSound", uri).apply(); _messageSound.value = uri }
    private val _callSound = setting { p.getString("callSound", null) }
    val callSound: StateFlow<String?> = _callSound.asStateFlow()
    fun setCallSound(uri: String?) { p.edit().putString("callSound", uri).apply(); _callSound.value = uri }

    /**
     * The account these settings were last backed up from or restored for. Kept beside them: the encrypted store that also notes it can be lost
     * with the phone's keys, and the next sign-in would then put an older backup over what was chosen here.
     */
    var settingsOf: String?
        get() = p.getString(SETTINGS_OF, null)
        set(v) = p.edit().putString(SETTINGS_OF, v).apply()

    /** Everything on this page of settings, for a backup. */
    fun dump(): kotlinx.serialization.json.JsonObject = kotlinx.serialization.json.buildJsonObject {
        for ((k, v) in p.all) if (k != SETTINGS_OF) when (v) {
            is Boolean -> put(k, v)
            is Int -> put(k, v)
            is String -> put(k, v)
            is Long -> put(k, v)
        }
    }

    /** Put a backup's settings back, and tell the screens. */
    fun restore(json: kotlinx.serialization.json.JsonObject) {
        val e = p.edit()
        for ((k, v) in json) {
            if (k == SETTINGS_OF) continue
            val prim = (v as? kotlinx.serialization.json.JsonPrimitive) ?: continue
            when {
                prim.isString -> e.putString(k, prim.content)
                prim.content == "true" || prim.content == "false" -> e.putBoolean(k, prim.content == "true")
                else -> prim.content.toIntOrNull()?.let { e.putInt(k, it) }
            }
        }
        e.apply()
        rereads.forEach { it() }
        usage.clear()
        p.getString("emojiUse", "")?.lineSequence()?.forEach { line ->
            val parts = line.split('\t')
            if (parts.size == 2) parts[1].toIntOrNull()?.let { usage[parts[0]] = it }
        }
        _quick.value = topSix()
    }

    /** One switch for the sounds inside a chat (a message arriving, one sent, someone typing). Notification sounds and the ringtone have their own settings. */
    private val _sounds = setting { p.getBoolean("sounds", true) }
    val soundsOn: StateFlow<Boolean> = _sounds.asStateFlow()
    fun setSoundsOn(on: Boolean) { p.edit().putBoolean("sounds", on).apply(); _sounds.value = on }

    /** Whether a photo or video is sent in HD unless you pick otherwise for that one (the preview before sending has the choice). */
    private val _sendHd = setting { p.getBoolean("sendHd", false) }
    val sendHd: StateFlow<Boolean> = _sendHd.asStateFlow()
    fun setSendHd(on: Boolean) { p.edit().putBoolean("sendHd", on).apply(); _sendHd.value = on }

    /** Underline misspelt words in the message box (through the phone's own spell checker). */
    private val _spellCheck = setting { p.getBoolean("spellCheck", true) }
    val spellCheck: StateFlow<Boolean> = _spellCheck.asStateFlow()
    fun setSpellCheck(on: Boolean) { p.edit().putBoolean("spellCheck", on).apply(); _spellCheck.value = on }

    /** In a call: warn me, and tell the others, when my battery falls to 20, 15, 10 and 5 percent. */
    private val _lowBattery = setting { p.getBoolean("lowBatteryAlerts", true) }
    val lowBatteryAlerts: StateFlow<Boolean> = _lowBattery.asStateFlow()
    fun setLowBatteryAlerts(on: Boolean) { p.edit().putBoolean("lowBatteryAlerts", on).apply(); _lowBattery.value = on }

    /**
     * Some phones (Samsung's) hand the app a front camera picture that is already flipped like a selfie preview. Sent as it is, the people in
     * the call see a mirror image of you (writing backwards), and Hearth Live Messenger's own mirroring of your preview turns it back to normal. With this on,
     * the picture is flipped once before it is sent, so others see you as you are and your own preview still looks like a mirror.
     */
    private val _flipFront = setting {
        if (p.contains("flipFrontCamera")) p.getBoolean("flipFrontCamera", false) else android.os.Build.MANUFACTURER.equals("samsung", ignoreCase = true)
    }
    val flipFrontCamera: StateFlow<Boolean> = _flipFront.asStateFlow()
    fun setFlipFrontCamera(on: Boolean) { p.edit().putBoolean("flipFrontCamera", on).apply(); _flipFront.value = on }

    /** See my own front camera picture like a mirror (on unless switched off). Others always see me as I am. */
    private val _mirrorSelf = setting { p.getBoolean("mirrorSelfPicture", true) }
    val mirrorSelfPicture: StateFlow<Boolean> = _mirrorSelf.asStateFlow()
    fun setMirrorSelfPicture(on: Boolean) { p.edit().putBoolean("mirrorSelfPicture", on).apply(); _mirrorSelf.value = on }

    /** What stands behind me in calls: "off", "blur" or "remove" (then one of the plain colours). */
    private val _callBackground = setting { org.hearth.messenger.call.CallBackground.of(p.getString("callBackground", null)) }
    val callBackground: StateFlow<org.hearth.messenger.call.CallBackground> = _callBackground.asStateFlow()
    fun setCallBackground(b: org.hearth.messenger.call.CallBackground) { p.edit().putString("callBackground", b.key).apply(); _callBackground.value = b }
    private val _callColour = setting { p.getInt("callColour", 0).coerceIn(org.hearth.messenger.call.CallBackground.Colours.indices) }
    val callColour: StateFlow<Int> = _callColour.asStateFlow()
    fun setCallColour(i: Int) { p.edit().putInt("callColour", i).apply(); _callColour.value = i }

    /** Send crash reports to my Hearth server so they can be looked at and fixed. */
    private val _crashReports = setting { p.getBoolean("crashReports", true) }
    val crashReports: StateFlow<Boolean> = _crashReports.asStateFlow()
    fun setCrashReports(on: Boolean) { p.edit().putBoolean("crashReports", on).apply(); _crashReports.value = on }

    /** A small floating nudge button over the chat (the nudge is also in the paperclip menu). */
    private val _nudgeButton = setting { p.getBoolean("nudgeButton", true) }
    val nudgeButton: StateFlow<Boolean> = _nudgeButton.asStateFlow()
    fun setNudgeButton(on: Boolean) { p.edit().putBoolean("nudgeButton", on).apply(); _nudgeButton.value = on }

    /**
     * Echo cancelling in calls. Off: the phone's own canceller and noise suppressor, as calls always used. On: WebRTC's software ones, which
     * suit a phone whose own does badly on speakerphone (the other person hears themselves). Read when a call starts.
     * On from the start for the phones known to need it (the Pixel 3 family: a friend's Pixel 3 gave everyone on the call an echo of themselves);
     * a choice made in Settings always wins.
     */
    val softwareEchoByDefault: Boolean = Build.MODEL.lowercase().let { it == "pixel 3" || it == "pixel 3 xl" || it == "pixel 3a" || it == "pixel 3a xl" }
    private val _softwareEcho = setting { p.getBoolean("softwareEcho", softwareEchoByDefault) }
    val softwareEcho: StateFlow<Boolean> = _softwareEcho.asStateFlow()
    fun setSoftwareEcho(on: Boolean) { p.edit().putBoolean("softwareEcho", on).apply(); _softwareEcho.value = on }

    /** Background noise is taken out of my microphone in calls. */
    private val _lessNoise = setting { p.getBoolean("lessNoise", true) }
    val lessNoise: StateFlow<Boolean> = _lessNoise.asStateFlow()
    fun setLessNoise(on: Boolean) { p.edit().putBoolean("lessNoise", on).apply(); _lessNoise.value = on }

    /** The accent colour (an ARGB number), or null for Hearth's own blue. */
    private val _accent = setting { if (p.contains("accent")) org.hearth.messenger.ui.settings.accentNow(p.getInt("accent", 0)) else null }
    val accent: StateFlow<Int?> = _accent.asStateFlow()
    fun setAccent(argb: Int?) {
        if (argb == null) p.edit().remove("accent").apply() else p.edit().putInt("accent", argb).apply()
        _accent.value = argb
    }

    private val _notify = setting { p.getBoolean("notify", true) }
    val notificationsOn: StateFlow<Boolean> = _notify.asStateFlow()
    fun setNotifications(on: Boolean) {
        p.edit().putBoolean("notify", on).apply()
        _notify.value = on
    }

    /**
     * Instant (the default): a connection kept open in the background, which Android makes show one small silent notification. Off: Hearth Live Messenger
     * looks for new messages every 15 minutes and shows nothing while it waits (calls do not ring while the app is closed).
     */
    private val _instant = setting { p.getBoolean("instantDelivery", true) }
    val instantDelivery: StateFlow<Boolean> = _instant.asStateFlow()
    fun setInstantDelivery(on: Boolean) { p.edit().putBoolean("instantDelivery", on).apply(); _instant.value = on }

    /**
     * The picture behind chats (see Wallpapers): "default", "accent" or "photo", whether doodles are drawn on it, how much it is dimmed, and a
     * counter that changes when the photo does. Older versions stored doodle, plain, gradient and dots.
     */
    private val _wallpaper = setting {
        when (p.getString("wallpaper", null)) { Wallpapers.PHOTO -> Wallpapers.PHOTO; Wallpapers.ACCENT, "gradient" -> Wallpapers.ACCENT; else -> Wallpapers.DEFAULT }
    }
    val wallpaper: StateFlow<String> = _wallpaper.asStateFlow()
    fun setWallpaper(v: String) { p.edit().putString("wallpaper", v).apply(); _wallpaper.value = v }
    private val _doodles = setting { p.getBoolean("doodles", p.getString("wallpaper", null).let { it != "plain" && it != "gradient" }) }
    val doodles: StateFlow<Boolean> = _doodles.asStateFlow()
    fun setDoodles(on: Boolean) { p.edit().putBoolean("doodles", on).apply(); _doodles.value = on }
    private val _wallpaperDim = setting { p.getInt("wallpaperDim", 0) }
    val wallpaperDim: StateFlow<Int> = _wallpaperDim.asStateFlow()
    fun setWallpaperDim(v: Int) { p.edit().putInt("wallpaperDim", v.coerceIn(0, 70)).apply(); _wallpaperDim.value = v.coerceIn(0, 70) }
    private val _wallpaperVersion = MutableStateFlow(0)
    val wallpaperVersion: StateFlow<Int> = _wallpaperVersion.asStateFlow()
    fun photoChanged() { _wallpaperVersion.value++ }

    private val _preview = setting { p.getBoolean("preview", true) }

    /** Show the message text in notifications (off: just "New message"). */
    val previews: StateFlow<Boolean> = _preview.asStateFlow()
    fun setPreviews(on: Boolean) {
        p.edit().putBoolean("preview", on).apply()
        _preview.value = on
    }

    private val _enter = setting { p.getBoolean("enterSends", false) }
    val enterSends: StateFlow<Boolean> = _enter.asStateFlow()
    fun setEnterSends(on: Boolean) {
        p.edit().putBoolean("enterSends", on).apply()
        _enter.value = on
    }

    /** Read incoming messages aloud in the open chat, one at a time. Off by default. */
    private val _readAloud = setting { p.getBoolean("readAloud", false) }
    val readAloud: StateFlow<Boolean> = _readAloud.asStateFlow()
    fun setReadAloud(on: Boolean) {
        p.edit().putBoolean("readAloud", on).apply()
        _readAloud.value = on
    }

    private val _dynamic = setting { p.getBoolean("dynamic", false) }

    /** Use the phone's own wallpaper colours (Material You) instead of flame orange. */
    val dynamicColor: StateFlow<Boolean> = _dynamic.asStateFlow()
    fun setDynamicColor(on: Boolean) {
        p.edit().putBoolean("dynamic", on).apply()
        _dynamic.value = on
    }

    private companion object {
        const val SETTINGS_OF = "settingsOf"
    }
}
