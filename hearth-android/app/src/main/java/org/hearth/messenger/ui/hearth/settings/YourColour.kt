package org.hearth.messenger.ui.hearth.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.graphics.ColorUtils
import org.hearth.messenger.ui.hearth.*

/**
 * "Your colour": an accent of the person's own, the same model as the desktop app so a colour looks alike everywhere. The hex is what is
 * stored; the two sliders are a way of reaching it: hue 0-359 and strength 0-100, giving HSL(hue, 0.15 + 0.6 x strength, 0.47).
 */
object YourColour {
    fun fromSliders(hue: Int, strength: Int): Int =
        ColorUtils.HSLToColor(floatArrayOf(hue.coerceIn(0, 359).toFloat(), 0.15f + 0.6f * strength.coerceIn(0, 100) / 100f, 0.47f))

    /** Hue and strength for a typed colour: its hue, and its saturation read back onto the strength scale. */
    fun toSliders(argb: Int): Pair<Int, Int> {
        val hsl = FloatArray(3)
        ColorUtils.colorToHSL(argb, hsl)
        return Math.round(hsl[0]).coerceIn(0, 359) to Math.round(((hsl[1] - 0.15f) / 0.6f).coerceIn(0f, 1f) * 100f)
    }

    fun hex(argb: Int): String = "#%06X".format(argb and 0xFFFFFF)

    fun parse(text: String): Int? {
        val t = text.trim().removePrefix("#")
        if (t.length != 6) return null
        return t.toIntOrNull(16)?.let { 0xFF000000.toInt() or it }
    }

    /** The rainbow under the Colour slider. */
    val rainbow: Brush = Brush.horizontalGradient((0..6).map { Color(ColorUtils.HSLToColor(floatArrayOf(it * 60f % 360f, 0.75f, 0.5f))) })
}

/**
 * The picker. Every change is applied at once through [onLive] (the whole app retints while dragging); Cancel puts [previous] back.
 * A bottom sheet on a phone; a centred card, like the desktop app's, in DeX or desktop windows.
 */
@Composable
fun YourColourPicker(previous: Int?, onLive: (Int?) -> Unit, onDismiss: () -> Unit) {
    val desktop = LocalContext.current.inDesktopWindows()
    val start = previous ?: YourColour.fromSliders(28, 75)
    var hue by remember { mutableIntStateOf(YourColour.toSliders(start).first) }
    var strength by remember { mutableIntStateOf(YourColour.toSliders(start).second) }
    var code by remember { mutableStateOf(YourColour.hex(start)) }
    var colour by remember { mutableIntStateOf(start) }
    fun set(c: Int, fromCode: Boolean = false) {
        colour = c
        if (!fromCode) code = YourColour.hex(c)
        onLive(c)
    }
    val cancel = { onLive(previous); onDismiss() }
    val card: @Composable (Modifier, Boolean) -> Unit = { m, sheet ->
        YourColourCard(
            colour, hue, strength, code,
            onHue = { hue = it; set(YourColour.fromSliders(it, strength)) },
            onStrength = { strength = it; set(YourColour.fromSliders(hue, it)) },
            onCode = { t ->
                code = t
                YourColour.parse(t)?.let { c -> val (h, s) = YourColour.toSliders(c); hue = h; strength = s; set(c, fromCode = true) }
            },
            onCancel = cancel, onUse = onDismiss, modifier = m, sheet = sheet,
        )
    }
    Dialog(onDismissRequest = cancel, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize(), contentAlignment = if (desktop) Alignment.Center else Alignment.BottomCenter) {
            if (desktop) card(Modifier.width(420.dp), false) else card(Modifier.fillMaxWidth(), true)
        }
    }
}

/** The card itself, also drawn in place by the renders. [modifier] sets its width; a full-width card gets the sheet's rounded top. */
@Composable
fun YourColourCard(
    colour: Int, hue: Int, strength: Int, code: String,
    onHue: (Int) -> Unit, onStrength: (Int) -> Unit, onCode: (String) -> Unit, onCancel: () -> Unit, onUse: () -> Unit,
    modifier: Modifier = Modifier, sheet: Boolean = false,
) {
    val shape = if (sheet) RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp) else RoundedCornerShape(14.dp)
    val c = Color(colour)
    val grey = Color(YourColour.fromSliders(hue, 0))
    val full = Color(YourColour.fromSliders(hue, 100))
    Column(
        modifier.clip(shape).background(H.Surface).border(1.dp, H.Line, shape).then(if (sheet) Modifier.navigationBarsPadding() else Modifier).padding(start = 18.dp, end = 18.dp, top = if (sheet) 8.dp else 18.dp, bottom = 18.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (sheet) Box(Modifier.align(Alignment.CenterHorizontally).size(36.dp, 4.dp).clip(RoundedCornerShape(2.dp)).background(H.Line))
        Text("Your colour", style = H.section.copy(fontSize = 18.sp))
        // A live preview: a header strip in the colour with a sender, one message in and one of your own.
        val pshape = RoundedCornerShape(10.dp)
        Column(Modifier.fillMaxWidth().clip(pshape).border(1.dp, H.Line, pshape).background(H.Sky3.copy(alpha = 0.35f))) {
            Row(
                Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(c.copy(alpha = 0.82f).compositeOverWhite(), c))).padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(Modifier.size(20.dp).clip(RoundedCornerShape(5.dp)).background(Color.White.copy(alpha = 0.75f)))
                Text("Sam", style = H.bold.copy(color = Color.White))
            }
            Column(Modifier.fillMaxWidth().padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val b = RoundedCornerShape(12.dp)
                Text("see you at eight?", style = H.body.copy(fontSize = 13.sp), modifier = Modifier.clip(b).background(H.BubbleIn).border(1.dp, H.Line, b).padding(horizontal = 10.dp, vertical = 6.dp))
                Text(
                    "yes, on my way", style = H.body.copy(fontSize = 13.sp),
                    modifier = Modifier.align(Alignment.End).clip(b).background(c.copy(alpha = 0.22f).compositeOverWhite()).padding(horizontal = 10.dp, vertical = 6.dp),
                )
            }
        }
        Text("Colour", style = H.body)
        HearthSlider(hue, onHue, min = 0, max = 359, track = YourColour.rainbow)
        Text("Strength", style = H.body)
        HearthSlider(strength, onStrength, min = 0, max = 100, track = Brush.horizontalGradient(listOf(grey, full)))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text("Code", style = H.body)
            HearthField(code, onCode, "#C2571F", Modifier.width(130.dp))
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End)) {
            PillButton("Cancel", ButtonKind.Plain, onClick = onCancel)
            PillButton("Use", ButtonKind.Primary, onClick = onUse)
        }
    }
}

private fun Color.compositeOverWhite(): Color = Color(ColorUtils.compositeColors(
    android.graphics.Color.argb((alpha * 255).toInt(), (red * 255).toInt(), (green * 255).toInt(), (blue * 255).toInt()), android.graphics.Color.WHITE,
))
