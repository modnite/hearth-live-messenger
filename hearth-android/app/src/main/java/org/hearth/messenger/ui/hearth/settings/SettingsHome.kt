package org.hearth.messenger.ui.hearth.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.Chat
import androidx.compose.material.icons.filled.Backup
import androidx.compose.material.icons.filled.Gif
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Logout
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Pin
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.CapsTitle
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.SettingRow
import org.hearth.messenger.ui.hearth.Tag
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.hearth.sky

@Immutable
data class SettingsProfile(val name: String, val handle: String, val statusWord: String, val online: Boolean, val picture: Picture)

/** The Settings tab: profile on the sky, then the grouped rows. */
@Composable
fun SettingsHomeView(
    profile: SettingsProfile, sendCrashReports: Boolean, version: String,
    onEditProfile: () -> Unit, onStatus: () -> Unit,
    onNotifications: () -> Unit, onAppearance: () -> Unit, onChatsAndCalls: () -> Unit, onGifs: () -> Unit,
    onAccount: () -> Unit, onTwoStep: () -> Unit, onBackup: () -> Unit,
    onAbout: () -> Unit, onSendCrashReports: (Boolean) -> Unit, onSignOut: () -> Unit,
    onTab: (Int) -> Unit, tabs: List<String> = listOf("Chats", "Contacts", "Settings"),
    /** Phone on its side: the one-row home header above carries the profile and tabs, so leave them out. */
    compact: Boolean = false,
) {
    Column(Modifier.fillMaxSize().background(H.Surface)) {
        val dense = org.hearth.messenger.ui.hearth.HearthLook.compact
        if (!compact) Column(Modifier.fillMaxWidth().sky().statusBarsPadding().padding(horizontal = 16.dp, vertical = if (dense) 8.dp else 16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                FramedTile(if (dense) 38.dp else 60.dp, profile.online) { PictureFill(profile.picture) }
                Column(Modifier.weight(1f)) {
                    Text(profile.name, style = H.body.copy(fontSize = if (dense) 17.sp else 20.sp, lineHeight = if (dense) 22.sp else 26.sp), maxLines = 1)
                    Text("${profile.handle} · ${profile.statusWord} ▾", style = H.body.copy(fontSize = 12.5.sp, lineHeight = 17.sp), modifier = Modifier.clickable(onClick = onStatus), maxLines = 1)
                }
                PillButton("Edit profile", ButtonKind.Plain, onClick = onEditProfile)
            }
            org.hearth.messenger.ui.hearth.HeaderTabs(tabs, 2, onTab, Modifier.padding(top = if (dense) 6.dp else 12.dp))
        }
        Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState())) {
            CapsTitle("Preferences")
            SettingRow("Notifications and sounds", onClick = onNotifications)
            SettingRow("Appearance", onClick = onAppearance)
            SettingRow("Chats and calls", onClick = onChatsAndCalls)
            SettingRow("Stickers", onClick = onGifs)
            CapsTitle("Account and security")
            SettingRow("Username and password", onClick = onAccount)
            SettingRow("Two-step sign-in", onClick = onTwoStep)
            SettingRow("Backup and encryption", onClick = onBackup)
            CapsTitle("About")
            SettingRow("About Hearth Live Messenger", "Version $version", onClick = onAbout)
            SwitchRow("Send crash reports", sendCrashReports, onSendCrashReports)
            SettingRow("Sign out", danger = true, onClick = onSignOut)
        }
    }
}
