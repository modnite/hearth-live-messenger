package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.heightIn
import org.hearth.messenger.ui.hearth.drawerSheet
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.border
import org.hearth.messenger.ui.hearth.sideEdges

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.hearth.messenger.ui.hearth.*

enum class AttachKind(val label: String, val icon: ImageVector) {
    Photos("Photos and videos", Icons.Filled.PhotoLibrary), Camera("Take a photo", Icons.Filled.PhotoCamera),
    Video("Record a video", Icons.Filled.Videocam), File("File", Icons.Filled.InsertDriveFile),
    Nudge("Nudge", NudgeIcon),
    Gifs("GIFs", Icons.Filled.Gif), Stickers("Stickers", Icons.Filled.EmojiEmotions);

    companion object {
        /** What the attach drawer offers: GIFs and stickers live behind the emoji button with emoji (che, Dec 20), and a voice
         *  note is the round button in the message box. The nudge is
         *  here only for who took it out of the message box, never in both (che, Dec 30). */
        val shown = listOf(Photos, Camera, Video, File, Nudge)
    }
}

/** The attach drawer's full height; ChatSheetsShotTest checks that it still fits. */
val AttachDrawerHeight = 356.dp

@Immutable
data class SendPreview(val hd: Boolean, val caption: String)

/** The attach drawer, the same kind as the emoji, GIF and sticker drawer: it stands on the message box, over the chat. */
@Composable
fun AttachDrawer(
    preview: SendPreview, onPick: (AttachKind) -> Unit, onQuality: (Boolean) -> Unit, onCaption: (String) -> Unit, onDismiss: () -> Unit,
    modifier: Modifier = Modifier, maxHeight: androidx.compose.ui.unit.Dp = androidx.compose.ui.unit.Dp.Infinity,
    // The drawer follows the finger: drag it down to close it, let go early and it springs back.
    drag: SheetDrag = rememberSheetDrag(onDismiss), nudge: Boolean = false,
) {
    Box(modifier.fillMaxWidth().clipToBounds()) {
        Column(
            Modifier.fillMaxWidth().heightIn(max = maxHeight).sheetOffset(drag).drawerSheet()
                .padding(start = 16.dp + sideEdges().first, end = 16.dp + sideEdges().second, top = 14.dp, bottom = 14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Column(Modifier.fillMaxWidth().sheetHandle(drag), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                // The same top as the emoji, GIF and sticker drawer: grabber, then the title underlined in the accent like a picked tab.
                Box(Modifier.align(Alignment.CenterHorizontally).size(40.dp, 4.dp).clip(RoundedCornerShape(2.dp)).background(H.SwitchOff))
                Text(
                    "Attach", style = H.bold.copy(color = H.Section),
                    modifier = Modifier.drawBehind { drawLine(H.Accent, androidx.compose.ui.geometry.Offset(0f, size.height), androidx.compose.ui.geometry.Offset(size.width, size.height), 2.dp.toPx()) },
                )
            }
            // In landscape the drawer can be shorter than its buttons: the part under the title scrolls.
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    val kinds = AttachKind.shown.filter { nudge || it != AttachKind.Nudge }
                    val across = if (kinds.size == 4) 4 else 3   // four in one row, so that none stands alone
                    kinds.chunked(across).forEach { rowKinds ->
                        Row(horizontalArrangement = Arrangement.spacedBy(if (across == 4) 8.dp else 14.dp)) {
                            rowKinds.forEach { k ->
                                Column(Modifier.weight(1f).clickable { onPick(k) }, horizontalAlignment = Alignment.CenterHorizontally) {
                                    Box(Modifier.size(52.dp).clip(RoundedCornerShape(16.dp)).background(H.ChipFill), contentAlignment = Alignment.Center) {
                                        Icon(k.icon, null, tint = H.Accent, modifier = Modifier.size(if (k == AttachKind.Nudge) 26.dp * NUDGE_SCALE else 26.dp))
                                    }
                                    Text(k.label, style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp), textAlign = TextAlign.Center, modifier = Modifier.padding(top = 4.dp))
                                }
                            }
                            repeat(across - rowKinds.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                }
                HearthCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Preview before sending", style = H.bold.copy(color = H.Section), modifier = Modifier.weight(1f))
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        PillButton("HD", if (preview.hd) ButtonKind.Primary else ButtonKind.Plain) { onQuality(true) }
                        PillButton("Standard", if (preview.hd) ButtonKind.Plain else ButtonKind.Primary) { onQuality(false) }
                    }
                    HearthField(preview.caption, onCaption, "Add a caption…")
                }
            }
        }
    }
}

/** For renders: the conversation [behind], and the drawer over its lower part. */
@Composable
fun AttachSheet(
    preview: SendPreview, onPick: (AttachKind) -> Unit, onQuality: (Boolean) -> Unit, onCaption: (String) -> Unit, onDismiss: () -> Unit,
    modifier: Modifier = Modifier, behind: @Composable () -> Unit,
) {
    Box(modifier.fillMaxSize()) {
        behind()
        DrawerPlace(2, onDismiss) { _, drag -> AttachDrawer(preview, onPick, onQuality, onCaption, onDismiss, drag = drag) }
    }
}
