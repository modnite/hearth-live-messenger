package org.hearth.messenger.ui.hearth.chat

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.SheetDrag
import org.hearth.messenger.ui.hearth.rememberSheetDrag

/**
 * The one place every drawer (emoji, GIFs, stickers, attach) opens in, laid over the chat inside its box. The drawer stands on the message box
 * and grows up from it; the chat behind stays exactly where it is, also while the drawer is dragged. The chat dims, the message box (which is
 * outside this box) does not (che, Dec 21).
 *
 * [kind] is the open drawer, 0 for none. Opening, closing and dragging only touch layout and drawing, so the chat is never composed again.
 */
@Composable
fun BoxScope.DrawerPlace(kind: Int, onClose: () -> Unit, drawer: @Composable (kind: Int, drag: SheetDrag) -> Unit) {
    val open = kind != 0
    // What it shows on the way down, and a fresh drag for every opening.
    var face by remember { mutableIntStateOf(kind) }
    var wasOpen by remember { mutableStateOf(false) }
    var opening by remember { mutableIntStateOf(0) }
    if (open && face != kind) face = kind
    if (open != wasOpen) { wasOpen = open; if (open) opening++ }

    val up = animateFloatAsState(if (open) 1f else 0f, spring(dampingRatio = 0.9f, stiffness = Spring.StiffnessMediumLow, visibilityThreshold = 0.002f), label = "drawer")
    val there by remember { derivedStateOf { up.value > 0f } }
    if (!open && !there) return

    val close by rememberUpdatedState(onClose)
    val drag = key(opening) { rememberSheetDrag { close() } }
    Box(
        Modifier.matchParentSize().graphicsLayer { alpha = (up.value * drag.shown).coerceIn(0f, 1f) }.background(H.Scrim)
            .then(if (open) Modifier.pointerInput(Unit) { detectTapGestures { close() } } else Modifier),
    )
    Box(
        Modifier.align(Alignment.BottomCenter).clipToBounds().layout { measurable, constraints ->
            val p = measurable.measure(constraints.copy(minHeight = 0))
            val shown = (p.height * up.value).toInt().coerceIn(0, p.height)
            layout(p.width, shown) { p.placeRelative(0, 0) }
        },
    ) {
        AnimatedContent(
            targetState = face, label = "drawer kind", contentAlignment = Alignment.BottomCenter,
            transitionSpec = {
                (fadeIn(tween(160)) togetherWith fadeOut(tween(120, delayMillis = 120))) using
                    SizeTransform(clip = true) { _, _ -> spring(dampingRatio = 0.86f, stiffness = Spring.StiffnessMediumLow) }
            },
        ) { k -> drawer(k, drag) }
    }
}
