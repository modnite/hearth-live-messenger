package org.hearth.messenger.ui.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.EmojiEmotions
import androidx.compose.material.icons.filled.Gif
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.PhotoCamera
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.Videocam
import androidx.compose.material.icons.filled.WavingHand
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.hearth

/**
 * The attach sheet as drawn in the mockups: eight tiles in a grid (photos, camera, video, file, voice note, nudge, GIFs, stickers) and, under
 * them, the choice between HD and standard for what is about to be sent.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AttachSheet(
    onDismiss: () -> Unit, onPhoto: () -> Unit, onCamera: (Boolean) -> Unit, onFile: () -> Unit, onVoice: () -> Unit, onNudge: () -> Unit, onEmoji: () -> Unit,
) {
    val prefs = LocalContext.current.hearth.prefs
    val hd by prefs.sendHd.collectAsState()
    val tiles: List<Triple<ImageVector, String, () -> Unit>> = listOf(
        Triple(Icons.Filled.PhotoLibrary, "Photos and videos", onPhoto),
        Triple(Icons.Filled.PhotoCamera, "Take a photo") { onDismiss(); onCamera(false) },
        Triple(Icons.Filled.Videocam, "Record a video") { onDismiss(); onCamera(true) },
        Triple(Icons.Filled.AttachFile, "File", onFile),
        Triple(Icons.Filled.Mic, "Voice note") { onDismiss(); onVoice() },
        Triple(org.hearth.messenger.ui.hearth.NudgeIcon, "Nudge") { onDismiss(); onNudge() },
        Triple(Icons.Filled.Gif, "GIFs") { onDismiss(); onEmoji() },
        Triple(Icons.Filled.EmojiEmotions, "Stickers") { onDismiss(); onEmoji() },
    )
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.navigationBarsPadding().padding(horizontal = 16.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            for (row in tiles.chunked(4)) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                for ((icon, label, action) in row) Column(Modifier.width(76.dp).clickable(onClick = action), horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.size(52.dp).clip(RoundedCornerShape(16.dp)).background(Color(0xFFE6F2F9)), contentAlignment = Alignment.Center) {
                        Icon(icon, label, tint = Color(0xFF2F93C4))
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(label, fontSize = 12.sp, textAlign = TextAlign.Center, maxLines = 2)
                }
            }
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(MaterialTheme.colorScheme.surface)
                    .border(1.dp, Color(0xFFD8E8F0), RoundedCornerShape(8.dp)).padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text("Preview before sending", color = Color(0xFF355A88), fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (hd) Button(onClick = {}, contentPadding = ButtonDefaults.ContentPadding) { Text("HD", fontSize = 13.sp) } else OutlinedButton(onClick = { prefs.setSendHd(true) }) { Text("HD", fontSize = 13.sp) }
                    if (!hd) Button(onClick = {}) { Text("Standard", fontSize = 13.sp) } else OutlinedButton(onClick = { prefs.setSendHd(false) }) { Text("Standard", fontSize = 13.sp) }
                    Text("Default follows Settings, Chats and calls", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f))
                }
                Text("One file per message, up to 200 MB. Add a caption and choose per file on the preview after you pick.", fontSize = 12.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Spacer(Modifier.height(8.dp))
        }
    }
}
