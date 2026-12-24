package org.hearth.messenger.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.hearth.messenger.data.BackupActivity
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthDialogCard
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.HearthProgress
import org.hearth.messenger.ui.hearth.HearthSwitch
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.PillTabs
import org.hearth.messenger.ui.hearth.SearchPill
import org.hearth.messenger.ui.hearth.SectionTitle
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.ViewerButton
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.settings.BackupActivityBar
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The screens moved onto Hearth parts in the consistency pass, drawn with sample data. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w360dp-h780dp-xxhdpi", application = android.app.Application::class)
class ConsistencyShotTest {

    @Composable
    private fun Over(content: @Composable () -> Unit) {
        Box(Modifier.fillMaxSize().background(H.Surface)) {
            Box(Modifier.fillMaxSize().background(H.Scrim))
            Box(Modifier.fillMaxSize().padding(20.dp), contentAlignment = Alignment.Center) { content() }
        }
    }

    @Test fun dialogs() = shot("c1-dialogs", 360, 780) {
        HearthTheme {
            Over {
                Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    HearthDialogCard("Version 1.20.0 is ready", "Downloading…", {}, {}, cancel = "Later", busy = true) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("Drawers are one kind now, and every search looks the same.", style = H.body)
                            Text("38 MB", style = H.small)
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                HearthProgress(0.42f, Modifier.weight(1f)); Text("42%", style = H.small)
                            }
                        }
                    }
                    HearthDialogCard("FTP or FTPS", "Check and add", {}, {}, confirmEnabled = true) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            HearthField("files.example.org", {}, "Server")
                            HearthField("", {}, "Folder (optional)")
                            HearthField("che", {}, "Username")
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                                Text("Encrypt the connection (FTPS)", style = H.body); HearthSwitch(true, {})
                            }
                        }
                    }
                    HearthDialogCard("Restore from a backup", null, {}, {}) {
                        Column {
                            Text("A file", style = H.body, modifier = Modifier.padding(vertical = 12.dp))
                            Text("WebDAV or Nextcloud", style = H.body, modifier = Modifier.padding(vertical = 12.dp))
                            Text("Reading Kitchen (3 of 12)…", style = H.small)
                            HearthProgress(null, Modifier.padding(top = 6.dp))
                        }
                    }
                }
            }
        }
    }

    @Test fun share() = shot("c2-share", 360, 780) {
        HearthTheme {
            Row {
                // The backup strip over the share page.
                Column(Modifier.width(360.dp).fillMaxSize().background(H.Surface)) {
                    BackupActivityBar(BackupActivity(false, "Sending Kitchen (3 of 12)…", true), padStatusBar = false) {}
                    TitleBar("Send to", onBack = {})
                    Text("https://example.org/recipe", style = H.body, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
                    SearchPill("", {}, "Search chats", Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
                    listOf("Kitchen" to 0xFF5DB6DF, "Bryan" to 0xFF9C7BD6, "Family" to 0xFFE39B5A).forEach { (n, c) ->
                        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            FramedTile(44.dp, online = false) { PictureFill(Picture(fallback = Color(c), letter = n.take(1))) }
                            Box(Modifier.width(12.dp)); Text(n, style = H.bold)
                        }
                    }
                }
            }
        }
    }

    @Test fun media() = shot("c4-media", 360, 780) {
        HearthTheme {
            Row {
                Column(Modifier.width(360.dp).fillMaxSize().background(H.Surface)) {
                    TitleBar("Shared in this chat", onBack = {})
                    PillTabs(listOf("Pictures and videos", "Files and voice"), 0, {}, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
                    SectionTitle("December 2026", modifier = Modifier.padding(top = 8.dp))
                    for (r in 0 until 2) Row { for (c in 0 until 3) Box(Modifier.weight(1f).padding(1.dp).aspectRatio(1f).background(H.Sky3)) {
                        if ((r + c) % 2 == 0) Box(Modifier.align(Alignment.BottomEnd).padding(6.dp).size(26.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.5f)), contentAlignment = Alignment.Center) {
                            Icon(Icons.Filled.PlayArrow, null, Modifier.size(18.dp), tint = Color.White)
                        }
                    } }
                    SectionTitle("November 2026", modifier = Modifier.padding(top = 8.dp))
                    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Filled.AttachFile, null, tint = H.Section); Box(Modifier.width(16.dp))
                        Column { Text("menu.pdf", style = H.bold); Text("212 KB · Bryan · 28 Nov 2026", style = H.small) }
                    }
                    Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) { PillButton("Show older") {} }
                }
            }
        }
    }

    @Test fun viewer() = shot("c3-viewer", 360, 640) {
        HearthTheme {
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF2B4A63), Color(0xFF0E1A24))))) {
                ViewerButton({}, Modifier.align(Alignment.TopStart).padding(12.dp)) { Icon(Icons.Filled.Close, "Close") }
                ViewerButton({}, Modifier.align(Alignment.Center), size = 64.dp) { Icon(Icons.Filled.Pause, "Pause", Modifier.size(34.dp)) }
                Row(
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.55f))))
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text("0:12", style = H.small.copy(color = Color.White))
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        Box(Modifier.fillMaxWidth().padding(vertical = 12.dp).background(Color.White.copy(alpha = 0.3f), CircleShape).size(width = 0.dp, height = 4.dp))
                        Box(Modifier.fillMaxWidth(0.35f).background(H.Accent, CircleShape).size(width = 0.dp, height = 4.dp))
                    }
                    Text("0:34", style = H.small.copy(color = Color.White.copy(alpha = 0.75f)))
                }
            }
        }
    }
}
