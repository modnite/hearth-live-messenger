package org.hearth.messenger.ui.hearth

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// On a 32 grid: the face and eyes of the emoji button (SentimentSatisfied), a wavy mouth and shake lines on both sides.
// The desktop has the same drawing in glyphs.slint.
private const val FACE = "M16,7 A9,9 0 1,0 16,25 A9,9 0 1,0 16,7 Z"
private const val EYES =
    "M12.5,12 A1.5,1.5 0 1,0 12.5,15 A1.5,1.5 0 1,0 12.5,12 Z M19.5,12 A1.5,1.5 0 1,0 19.5,15 A1.5,1.5 0 1,0 19.5,12 Z"
private const val MOUTH_AND_SHAKE =
    "M11,19 Q12.25,17 13.5,19 Q14.75,21 16,19 Q17.25,17 18.5,19 Q19.75,21 21,19" +
    " M4.76,11.00 A12.3,12.3 0 0,0 4.76,21.00 M27.24,11.00 A12.3,12.3 0 0,1 27.24,21.00 M2.84,9.00 A14.9,14.9 0 0,0 2.84,23.00 M29.16,9.00 A14.9,14.9 0 0,1 29.16,23.00"

/** Drawn at 4/3 of the emoji icon's size, the two faces are the same size: the shake lines stand outside. */
const val NUDGE_SCALE = 4f / 3f

/** The nudge face (che, Dec 21). */
val NudgeIcon: ImageVector by lazy {
    val ink = SolidColor(Color.Black)
    ImageVector.Builder("Nudge", 24.dp, 24.dp, 32f, 32f)
        .addPath(addPathNodes(FACE), stroke = ink, strokeLineWidth = 2f)
        .addPath(addPathNodes(EYES), fill = ink)
        .addPath(addPathNodes(MOUTH_AND_SHAKE), stroke = ink, strokeLineWidth = 1.5f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
        .build()
}
