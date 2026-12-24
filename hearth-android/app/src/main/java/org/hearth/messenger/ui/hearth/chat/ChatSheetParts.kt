package org.hearth.messenger.ui.hearth.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.clickable
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill

/** .chat: a person or chat row, 40 dp tile (or none), bold name over a soft line, then whatever trails. */
@Composable
fun PersonRow(
    name: String, line: String?, picture: Picture?, online: Boolean, modifier: Modifier = Modifier,
    tileSize: Dp = 40.dp, onClick: (() -> Unit)? = null, trailing: @Composable RowScope.() -> Unit = {},
) {
    Row(
        modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        if (picture != null) FramedTile(tileSize, online) { PictureFill(picture) }
        Column(Modifier.weight(1f)) {
            Text(name, style = H.bold, maxLines = 1)
            if (line != null) Text(line, style = H.small.copy(color = H.TextSoft), maxLines = 1)
        }
        trailing()
    }
}

/** A small glossy pill (Change picture, 3 dp / 12 dp padding on the board). */
@Composable
fun SmallPill(text: String, onClick: () -> Unit) {
    val shape = RoundedCornerShape(15.dp)
    Box(
        Modifier.clip(shape).background(H.plain).border(1.dp, H.PlainLine, shape)
            .clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = 3.dp),
    ) { Text(text, style = H.bold, maxLines = 1) }
}
