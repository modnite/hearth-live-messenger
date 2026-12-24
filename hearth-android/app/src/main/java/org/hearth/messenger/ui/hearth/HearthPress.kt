package org.hearth.messenger.ui.hearth

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.interaction.HoverInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch

/**
 * How a Hearth control answers a press (che, Dec 19: no generic grey ripple): a soft rounded glow of the accent that
 * fades in at once and eases out, over the control's own bounds. Given to every clickable through HearthTheme.
 * With a mouse (DeX, desktop windows) a pointer over a control gives it a fainter wash of the same accent, as on desktop.
 */
object HearthPress : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = PressNode(interactionSource)
    override fun equals(other: Any?) = other === this
    override fun hashCode() = 7

    private class PressNode(private val source: InteractionSource) : Modifier.Node(), DrawModifierNode {
        private val glow = Animatable(0f)
        private var hovered = false

        override fun onAttach() {
            coroutineScope.launch {
                var pressed = 0
                source.interactions.collect { i ->
                    if (i is HoverInteraction.Enter || i is HoverInteraction.Exit) { hovered = i is HoverInteraction.Enter; invalidateDraw(); return@collect }
                    when (i) {
                        is PressInteraction.Press -> pressed++
                        is PressInteraction.Release, is PressInteraction.Cancel -> pressed = (pressed - 1).coerceAtLeast(0)
                    }
                    coroutineScope.launch {
                        if (pressed > 0) glow.animateTo(1f, tween(70)) { invalidateDraw() }
                        else glow.animateTo(0f, tween(260)) { invalidateDraw() }
                    }
                }
            }
        }

        override fun ContentDrawScope.draw() {
            drawContent()
            // Over the control, so a filled button glows too; light enough that its words stay crisp.
            val a = maxOf(glow.value, if (hovered) 0.5f else 0f)
            if (a > 0f) {
                val r = minOf(10.dp.toPx(), size.minDimension / 2f)
                drawRoundRect(H.Accent.copy(alpha = 0.14f * a), cornerRadius = CornerRadius(r, r))
            }
        }
    }
}
