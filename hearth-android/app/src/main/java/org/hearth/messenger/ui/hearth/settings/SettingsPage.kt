package org.hearth.messenger.ui.hearth.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.Alignment
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.sideEdges
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import org.hearth.messenger.ui.hearth.HearthSwitch
import org.hearth.messenger.ui.hearth.SettingRow
import org.hearth.messenger.ui.hearth.Tag
import org.hearth.messenger.ui.hearth.TitleBar

/** The frame of every settings sub-page: the blue title bar with a back chevron, then a scrolling white body. */
@Composable
fun SettingsPage(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    // The bar and the words keep clear of the camera cutout and side bars; the colours run edge to edge.
    val (start, end) = sideEdges()
    Column(Modifier.fillMaxSize().background(H.Surface)) {
        Box(Modifier.fillMaxWidth().background(H.bar)) { TitleBar(title, onBack, Modifier.padding(start = start, end = end)) }
        Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = 720.dp).fillMaxWidth().fillMaxHeight().verticalScroll(rememberScrollState())
                    .padding(start = start, end = end).navigationBarsPadding().imePadding(),
                content = content,
            )
        }
    }
}

/** A settings row with a switch at the end, and an optional tag before it. */
@Composable
fun SwitchRow(title: String, on: Boolean, onChange: (Boolean) -> Unit, value: String? = null) {
    SettingRow(
        title, value,
        onClick = { onChange(!on) },
        trailing = { HearthSwitch(on, onChange) },
    )
}
