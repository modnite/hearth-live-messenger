package org.hearth.messenger.ui

import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.runComposeUiTest
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import org.hearth.messenger.call.leaveCall
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The empty call background (1.21.0): Back after a call landed on a call screen left underneath a chat. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class NavCallTest {
    /** Which room's call is going, or null. */
    private var live by mutableStateOf<String?>(null)
    private lateinit var nav: NavHostController

    private fun app(body: ComposeUiTest.() -> Unit) = runComposeUiTest {
        setContent {
            nav = rememberNavController()
            NavHost(nav, startDestination = "home") {
                composable("home") { Text("home") }
                composable("chat/{roomId}") { Text("chat") }
                composable(
                    CALL_ROUTE,
                    arguments = listOf(
                        navArgument("video") { type = NavType.BoolType; defaultValue = true },
                        navArgument("answer") { type = NavType.BoolType; defaultValue = false },
                    ),
                ) { e ->
                    val room = e.arguments?.getString("roomId")!!
                    var settled by rememberSaveable(room) { mutableStateOf(false) }
                    LaunchedEffect(room) { if (!settled) { live = room; settled = true } }
                    LeaveWhenCallOver(room, idle = live == null, settled = settled) { nav.leaveCall() }
                    if (live != null) Text("in call $live")
                }
            }
        }
        body()
    }

    private fun ComposeUiTest.stack(): List<String> = runOnIdle {
        nav.currentBackStack.value.mapNotNull { e -> e.destination.route?.substringBefore('/') }
    }

    @Test fun aChatOpenedDuringACallTakesTheCallScreensPlace() = app {
        runOnIdle { nav.openCall("a", answer = true) }
        runOnIdle { nav.openOnTop("chat/b") } // a message notification
        assertEquals(listOf("home", "chat"), stack())
        runOnIdle { nav.openCall("a") } // the call bar
        onNodeWithText("in call a").assertExists()
        runOnIdle { live = null } // the other person hangs up
        assertEquals(listOf("home", "chat"), stack())
        runOnIdle { nav.back(); nav.back() }
        assertEquals(listOf("home"), stack())
        onNodeWithText("home").assertExists()
    }

    @Test fun theCallEndsWhileAChatIsOpenOverIt() = app {
        runOnIdle { nav.openCall("a") }
        runOnIdle { nav.openOnTop("chat/b") }
        runOnIdle { live = null }
        runOnIdle { nav.back() }
        assertEquals(listOf("home"), stack())
    }

    @Test fun twoQuickTapsOnCallOpenOneScreen() = app {
        runOnIdle { nav.openOnTop("chat/a") }
        runOnIdle { nav.openCall("a"); nav.openCall("a") }
        assertEquals(listOf("home", "chat", "call"), stack())
    }

    @Test fun hangUpAndTwoQuickBacksStopAtTheChatThenHome() = app {
        runOnIdle { nav.openOnTop("chat/a") }
        runOnIdle { nav.openCall("a") }
        runOnIdle { live = null; nav.leaveCall(); nav.leaveCall() }
        assertEquals(listOf("home", "chat"), stack())
        runOnIdle { nav.back(); nav.back(); nav.back() }
        assertEquals(listOf("home"), stack())
    }

    @Test fun answeringAnotherCallFromACallScreenStartsThatOne() = app {
        runOnIdle { nav.openCall("a") }
        runOnIdle { nav.openCall("b", answer = true) }
        onNodeWithText("in call b").assertExists()
        assertEquals(listOf("home", "call"), stack())
    }

    /** The old way, as a record of the fault: plain navigation leaves the call screen under the chat, and Back shows it with no call. */
    @Test fun plainNavigationLeavesTheCallScreenUnderneath() = app {
        runOnIdle { nav.navigate("call/a") }
        runOnIdle { nav.navigate("chat/b") { launchSingleTop = true } }
        runOnIdle { live = null }
        assertEquals(listOf("home", "call", "chat"), stack())
    }

    /** Even with one left underneath (or restored by Android), it closes at once instead of sitting there empty. */
    @Test fun aLeftoverCallScreenClosesAtOnce() = app {
        runOnIdle { nav.navigate("call/a") }
        runOnIdle { nav.navigate("chat/b") { launchSingleTop = true } }
        runOnIdle { live = null }
        runOnIdle { nav.back() }
        assertEquals(listOf("home"), stack())
    }
}
