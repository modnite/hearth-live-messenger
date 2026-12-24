package org.hearth.messenger.ui.hearth.settings

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.BatteryAlert
import androidx.compose.material.icons.filled.BatteryChargingFull
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.NotificationsActive
import androidx.compose.material.icons.filled.PhoneInTalk
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Sms
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material.icons.filled.Vibration
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import org.hearth.messenger.ui.hearth.CapsTitle
import org.hearth.messenger.ui.hearth.SettingRow

@Immutable
data class NotificationState(
    val alerts: Boolean, val instantDelivery: Boolean, val showText: Boolean, val lowBatteryInCalls: Boolean, val inChatSounds: Boolean,
    val messageSound: String, val ringtone: String, val nudgeSound: String,
    val updateNotify: Boolean = true, val customSounds: Boolean = true,
)

@Composable
fun NotificationSettingsView(
    state: NotificationState, onBack: () -> Unit,
    onAlerts: (Boolean) -> Unit, onInstantDelivery: (Boolean) -> Unit, onShowText: (Boolean) -> Unit, onBatterySettings: () -> Unit,
    onLowBattery: (Boolean) -> Unit, onInChatSounds: (Boolean) -> Unit, onMessageSound: () -> Unit, onRingtone: () -> Unit,
    onNudgeSound: () -> Unit, onTryAlert: () -> Unit, onOwnSounds: () -> Unit,
    onUpdateNotify: (Boolean) -> Unit = {},
) {
    SettingsPage("Notifications and sounds", onBack) {
        CapsTitle("Message and call alerts")
        SwitchRow("Message and call alerts", state.alerts, onAlerts)
        if (state.alerts) SwitchRow("Instant delivery", state.instantDelivery, onInstantDelivery)
        if (state.alerts) SwitchRow("Show message text", state.showText, onShowText)
        SwitchRow("Tell me about updates", state.updateNotify, onUpdateNotify)
        if (state.alerts) SettingRow("Let Hearth run without being put to sleep", onClick = onBatterySettings)
        SwitchRow("Low battery in calls", state.lowBatteryInCalls, onLowBattery)
        CapsTitle("Sounds")
        SwitchRow("In-chat sounds", state.inChatSounds, onInChatSounds)
        SettingRow("Message sound", state.messageSound, onClick = onMessageSound)
        SettingRow("Call ringtone", state.ringtone, onClick = onRingtone)
        if (state.nudgeSound.isNotEmpty()) SettingRow("Nudge sound", state.nudgeSound, onClick = onNudgeSound)
        SettingRow("Try a message alert", onClick = onTryAlert)
        if (state.customSounds) SettingRow("Use Hearth's own sounds", onClick = onOwnSounds)
    }
}
