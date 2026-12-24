package org.hearth.messenger.ui.hearth

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.hearth.messenger.ui.openOnTop

/**
 * How much room the window has, decided the way WhatsApp and Signal decide it:
 * one screen at a time, at every size. No side-by-side panes (che, Dec 20): in DeX and other desktop
 * windowing each chat opens in a window of its own, like the desktop app (see [inDesktopWindows]).
 */
enum class Fit {
    /** Phone held upright, or any narrow window. Tall sky headers, tabs at the bottom. */
    Phone,
    /** Phone on its side (short window). One pane, one-row headers, tabs in the header. */
    PhoneLandscape,
}

fun fitFor(width: Dp, height: Dp): Fit = when {
    height < 480.dp && width > height -> Fit.PhoneLandscape
    else -> Fit.Phone
}

/**
 * The space that content must keep clear of at the window's edges: the camera cutout and the
 * system bars. Backgrounds (the sky, the blue bars, the chat wall) are drawn right through it,
 * so the cutout strip in landscape is never an empty band; only words and buttons step aside.
 * Tests set it by hand to show a punch-hole on the left.
 */
val LocalSafeEdges = compositionLocalOf<PaddingValues?> { null }

@Composable
fun safeEdges(): PaddingValues = LocalSafeEdges.current
    ?: WindowInsets.displayCutout.union(WindowInsets.systemBars).only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top).asPaddingValues()

/** Extra room at the start and end for the cutout and side bars (zero on a phone held upright). */
@Composable
fun sideEdges(): Pair<Dp, Dp> {
    val e = safeEdges()
    val dir = androidx.compose.ui.platform.LocalLayoutDirection.current
    // A side with a cutout or a side bar gets a little extra room, so words never sit right against the camera hole.
    val s = e.calculateStartPadding(dir); val t = e.calculateEndPadding(dir)
    return (if (s > 0.dp) s + CutoutGap else s) to (if (t > 0.dp) t + CutoutGap else t)
}

/** Breathing room beyond the cutout inset (che, Dec 19: chats in landscape were clipped by the camera hole). */
val CutoutGap = 12.dp

/**
 * Samsung DeX, or a desktop-windowing device (Chromebooks, Android desktop mode) running the app in a window:
 * chats then open in windows of their own beside the contact list, like the desktop app.
 */
fun android.content.Context.inDesktopWindows(): Boolean {
    val c = resources.configuration
    val dex = runCatching { val k = c.javaClass; k.getField("semDesktopModeEnabled").getInt(c) == k.getField("SEM_DESKTOP_MODE_ENABLED").getInt(c) }.getOrDefault(false)
    if (dex) return true
    var ctx: android.content.Context? = this
    while (ctx is android.content.ContextWrapper && ctx !is android.app.Activity) ctx = ctx.baseContext
    val inWindow = (ctx as? android.app.Activity)?.isInMultiWindowMode == true
    return inWindow && packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_FREEFORM_WINDOW_MANAGEMENT)
}

/** Open a chat: in its own window on DeX and desktop windowing, else as the next screen. */
fun androidx.navigation.NavController.openChat(id: String) {
    if (context.inDesktopWindows()) org.hearth.messenger.ChatWindowActivity.open(context, id) else openOnTop("chat/$id")
}
