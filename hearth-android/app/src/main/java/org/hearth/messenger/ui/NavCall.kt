package org.hearth.messenger.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.navigation.NavBackStackEntry
import androidx.navigation.NavController
import androidx.navigation.NavOptionsBuilder

/*
 * The call screen is only ever the top screen, and there is only one of it. A chat opened over it (a message notification during a call) used
 * to leave it underneath: once the call was over, Back landed on it, an empty dark screen for three seconds (che, 1.21.0, Dec 22). So every
 * way of opening something goes through here: whatever opens over the call screen takes its place, and the call bar leads back to the call.
 */

const val CALL_ROUTE = "call/{roomId}?video={video}&answer={answer}"

val NavBackStackEntry?.isCall: Boolean get() = this?.destination?.route == CALL_ROUTE

/** Take the call screen away as part of the same step, if it is the one showing. */
private fun NavOptionsBuilder.replaceCall(nav: NavController) {
    if (nav.currentBackStackEntry.isCall) popUpTo(CALL_ROUTE) { inclusive = true }
}

/** Open [route] on top, once, never over a call screen. */
fun NavController.openOnTop(route: String) = navigate(route) { launchSingleTop = true; replaceCall(this@openOnTop) }

/** Show the call in [roomId]: starting one, answering, or coming back to it. A second tap while it is showing changes nothing. */
fun NavController.openCall(roomId: String, video: Boolean = true, answer: Boolean = false) {
    val top = currentBackStackEntry
    if (!answer && top.isCall && top?.arguments?.getString("roomId") == roomId) return
    openOnTop("call/$roomId?video=$video&answer=$answer")
}

/**
 * Closes the call screen when its call is over. [settled]: the permission questions are answered and the call was opened. A screen that comes
 * back settled with no call (Android restored it after the call ended) has nothing to show and closes at once.
 */
@Composable
fun LeaveWhenCallOver(roomId: String, idle: Boolean, settled: Boolean, onLeave: () -> Unit) {
    val leave by rememberUpdatedState(onLeave)
    var started by remember(roomId) { mutableStateOf(false) }
    LaunchedEffect(roomId, idle, settled) {
        if (!idle) started = true
        else if (started || settled) leave()
    }
}
