package org.hearth.messenger.shots

import org.hearth.messenger.ui.hearth.call.CallSettingsState
import org.hearth.messenger.ui.hearth.call.CallSettingsCard
import androidx.compose.ui.unit.dp
import androidx.compose.ui.Modifier
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.Color
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.call.CallParticipant
import org.hearth.messenger.ui.hearth.call.CameraLens
import org.hearth.messenger.ui.hearth.call.InCallState
import org.hearth.messenger.ui.hearth.call.IncomingCallState
import org.hearth.messenger.ui.hearth.call.InCallView
import org.hearth.messenger.ui.hearth.call.IncomingCallView
import org.hearth.messenger.ui.hearth.call.PreCallState
import org.hearth.messenger.ui.hearth.call.PreCallView
import org.hearth.messenger.ui.hearth.entry.FirstLookState
import org.hearth.messenger.ui.hearth.entry.FirstLookView
import org.hearth.messenger.ui.hearth.entry.RestoreState
import org.hearth.messenger.ui.hearth.entry.RestoreView
import org.hearth.messenger.ui.hearth.entry.SignInState
import org.hearth.messenger.ui.hearth.entry.SignInView
import org.hearth.messenger.ui.hearth.home.Picture
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** MobileC panels 1 to 4 and MobileB panels 7 and 8 with the boards' sample data. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class EntryAndCallsShotTest {
    private val signIn = SignInState(
        server = "call.cdsrv.com", serverInfo = "Hearth 1.2.4 · calls, backups, two-step on",
        askTwoStep = true, inviteRequired = true, error = "The username or password is incorrect.",
    )

    @Test fun c1SignIn() = shot("c1-signin", 390, 844) {
        HearthTheme { SignInView(signIn, {}, {}, {}, {}, {}, {}, {}, {}) }
    }

    @Test fun c1bSignInPlain() = shot("c1b-signin-plain", 390, 844) {
        HearthTheme { SignInView(signIn.copy(askTwoStep = false, inviteRequired = false, error = null, serverInfo = null), {}, {}, {}, {}, {}, {}, {}, {}) }
    }

    @Test fun c2FirstLook() = shot("c2-firstlook", 390, 844) {
        HearthTheme {
            FirstLookView(
                FirstLookState(), {}, {}, {}, {},
            )
        }
    }

    @Test fun c3Restore() = shot("c3-restore", 390, 844) {
        HearthTheme {
            RestoreView(RestoreState("Newest: today 03:00 on your Hearth server · 128 MB"), {}, {}, {}, {}, {})
        }
    }

    @Test fun c4Incoming() = shot("c4-incoming", 390, 844) {
        HearthTheme {
            IncomingCallView(IncomingCallState("Weekend plans", "jonas", listOf("mira", "sam"), picture = Picture(fallback = Color(0xFFE0A96D))), {}, {})
        }
    }

    @Test fun b7PreCall() = shot("b7-precall", 390, 844) {
        HearthTheme {
            PreCallView(
                PreCallState("Weekend plans", listOf(CameraLens("front", "Front", true), CameraLens("main", "Main"), CameraLens("wide", "Wide")), "main", 0.55f),
                {}, {}, {}, {}, {},
            )
        }
    }

    @Test fun b8InCall() = shot("b8-incall", 390, 844) {
        HearthTheme {
            InCallView(
                InCallState(
                    "Weekend plans",
                    listOf(
                        CallParticipant("mira", "mira", speaking = true),
                        CallParticipant("jonas", "jonas", muted = true),
                        CallParticipant("me", "You", cameraOff = true, isLocal = true),
                    ),
                    elapsedSeconds = 252, notice = "jonas's battery is at 15%",
                ),
                {}, {}, {}, {}, {}, {}, {}, {},
            )
        }
    }

    private fun settings(name: String, state: CallSettingsState) = shot(name, 390, 844) {
        HearthTheme {
            Box(Modifier.fillMaxSize().background(Color.Black).padding(20.dp), contentAlignment = Alignment.Center) { CallSettingsCard(state, {}, {}, {}, {}, {}, {}, {}, {}) }
        }
    }

    private val some = CallSettingsState(
        qualities = listOf("Gaming", "Everyday", "Sharp"), quality = 1, lenses = listOf(CameraLens("front", "Front", true), CameraLens("main", "Main")), lensId = "front",
    )

    @Test fun b8Settings() = settings("b8-settings", some)
    @Test fun b8SettingsRemove() = settings("b8-settings-remove", some.copy(background = org.hearth.messenger.call.CallBackground.Remove))
}
