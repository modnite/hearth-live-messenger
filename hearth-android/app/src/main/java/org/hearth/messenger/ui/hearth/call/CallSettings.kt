package org.hearth.messenger.ui.hearth.call

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import org.hearth.messenger.call.CallBackground
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.HearthSwitch
import org.hearth.messenger.ui.hearth.Palette

/** The call's settings, over the call. Tap outside or Back closes it. */
@Composable
fun CallSettings(
    state: CallSettingsState, onShareScreen: () -> Unit, onQuality: (Int) -> Unit, onLens: (String) -> Unit, onBackground: (CallBackground) -> Unit,
    onColour: (Int) -> Unit, onMirror: (Boolean) -> Unit, onFit: (Boolean) -> Unit, onExtraEcho: (Boolean) -> Unit, onGrid: (Boolean) -> Unit, onDismiss: () -> Unit,
    onLessNoise: (Boolean) -> Unit = {},
) = Dialog(onDismissRequest = onDismiss) {
    CallSettingsCard(state, onShareScreen, onQuality, onLens, onBackground, onColour, onMirror, onFit, onExtraEcho, onGrid, onLessNoise = onLessNoise)
}

// A call is always night sky, whatever the theme, and so is this card.
private val Night = Palette.Dark

@Composable
fun CallSettingsCard(
    state: CallSettingsState, onShareScreen: () -> Unit, onQuality: (Int) -> Unit, onLens: (String) -> Unit, onBackground: (CallBackground) -> Unit,
    onColour: (Int) -> Unit, onMirror: (Boolean) -> Unit, onFit: (Boolean) -> Unit, onExtraEcho: (Boolean) -> Unit, onGrid: (Boolean) -> Unit, modifier: Modifier = Modifier,
    onLessNoise: (Boolean) -> Unit = {},
) {
    var open by remember { mutableStateOf("") }
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier.widthIn(max = 400.dp).clip(shape).background(Night.Menu).border(1.dp, Night.MenuLine, shape)
            .verticalScroll(rememberScrollState()).padding(top = 14.dp, bottom = 8.dp),
    ) {
        Text("Call settings", style = H.bold.copy(color = Night.Section), modifier = Modifier.padding(start = 18.dp, end = 18.dp, bottom = 4.dp))
        Line(if (state.sharingScreen) "Share something else" else "Share screen", onClick = onShareScreen)
        Line("Screen sharing quality", state.qualityLabel, open == "quality", { open = if (open == "quality") "" else "quality" })
        if (open == "quality") Choices(state.qualities, state.quality) { onQuality(it); open = "" }
        Split()
        if (state.lenses.isNotEmpty()) {
            val picked = state.lenses.indexOfFirst { it.id == state.lensId }
            Line("Camera", state.lenses.getOrNull(picked)?.label ?: "", open == "camera", { open = if (open == "camera") "" else "camera" })
            if (open == "camera") Choices(state.lenses.map { it.label }, picked) { onLens(state.lenses[it].id); open = "" }
            Line("Background") { CallBackground.entries.forEach { b -> Pick(b.label, state.background == b) { onBackground(b) } } }
            if (state.background == CallBackground.Remove) Line("Colour") {
                CallBackground.Colours.forEachIndexed { i, c ->
                    Box(
                        Modifier.size(30.dp).clip(CircleShape).then(if (i == state.colour) Modifier.border(2.dp, Night.Accent, CircleShape) else Modifier).clickable { onColour(i) },
                        contentAlignment = Alignment.Center,
                    ) { Box(Modifier.size(22.dp).clip(CircleShape).background(Color(c))) }
                }
            }
            Line("Mirror my picture") { HearthSwitch(state.mirror, onMirror, offColour = Night.SwitchOff) }
            Split()
        }
        Line("Layout") { Pick("Grid", state.grid) { onGrid(true) }; Pick("Focus", !state.grid) { onGrid(false) } }
        Line("Video") { Pick("Fit", state.fitVideo) { onFit(true) }; Pick("Fill", !state.fitVideo) { onFit(false) } }
        Line("Noise cancelling") { HearthSwitch(state.lessNoise, onLessNoise, offColour = Night.SwitchOff) }
        Line("Extra echo cancelling") { HearthSwitch(state.extraEcho, onExtraEcho, offColour = Night.SwitchOff) }
    }
}

@Composable
private fun Line(text: String, value: String? = null, open: Boolean = false, onClick: (() -> Unit)? = null, end: @Composable () -> Unit = {}) {
    Row(
        Modifier.fillMaxWidth().then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier).heightIn(min = 44.dp).padding(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = H.body.copy(color = Night.Text), modifier = Modifier.weight(1f))
        if (value != null) Text(value + if (open) " \u25B4" else " \u25BE", style = H.body.copy(color = Night.TextSoft), maxLines = 1)
        end()
    }
}

@Composable
private fun Pick(text: String, on: Boolean, onClick: () -> Unit) = Text(
    text, style = H.body.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = if (on) Night.NavOnText else Night.Section), maxLines = 1,
    modifier = Modifier.clip(RoundedCornerShape(14.dp)).then(if (on) Modifier.background(Night.NavOn) else Modifier).clickable(onClick = onClick).padding(horizontal = 11.dp, vertical = 5.dp),
)

@Composable
private fun Choices(names: List<String>, picked: Int, onPick: (Int) -> Unit) = names.forEachIndexed { i, name ->
    Row(
        Modifier.fillMaxWidth().clickable { onPick(i) }.heightIn(min = 38.dp).padding(start = 30.dp, end = 18.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(name, style = H.body.copy(color = Night.Text), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (i == picked) Text("\u2713", style = H.bold.copy(color = Night.Accent))
    }
}

@Composable
private fun Split() = Box(Modifier.padding(horizontal = 18.dp, vertical = 5.dp).fillMaxWidth().height(1.dp).background(Night.Line))
