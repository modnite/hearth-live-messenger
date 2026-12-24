package org.hearth.messenger.ui

import androidx.compose.material3.Text
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.runComposeUiTest
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The white screen (beta5): two quick Backs popped "home" too. back() must stop at home; plain popBackStack shows the old failure. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class NavBackTest {
    private fun twoQuickBacks(useGuard: Boolean): String? {
        var result: String? = "unset"
        runComposeUiTest {
            lateinit var nav: NavHostController
            setContent {
                nav = rememberNavController()
                NavHost(nav, startDestination = "home") {
                    composable("home") { Text("home") }
                    composable("chat") { Text("chat") }
                }
            }
            runOnIdle { nav.navigate("chat") }
            runOnIdle {
                if (useGuard) { nav.back(); nav.back() } else { nav.popBackStack(); nav.popBackStack() }
            }
            runOnIdle { result = nav.currentDestination?.route }
        }
        return result
    }

    @Test fun backStopsAtHome() = assertEquals("home", twoQuickBacks(useGuard = true))
    @Test fun plainPopEmptiesTheStack() = assertNull(twoQuickBacks(useGuard = false))
}
