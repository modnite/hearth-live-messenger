package org.hearth.messenger.shots

import androidx.compose.ui.graphics.Color
import org.hearth.messenger.ui.hearth.HearthTheme
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.settings.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xhdpi", application = android.app.Application::class)
class SettingsPagesShotTest {
    private val n: () -> Unit = {}
    private val sw: (Boolean) -> Unit = {}

    @Test fun b1() = shot("b1-settings", 390, 844) {
        HearthTheme {
            SettingsHomeView(
                SettingsProfile("b", "@b", "Available", true, Picture(fallback = Color(0xFFFFA94D))), true, "1.15.0",
                n, n, n, n, n, n, n, n, n, n, sw, n, {},
            )
        }
    }

    @Test fun b2() = shot("b2-appearance", 390, 844) {
        HearthTheme {
            AppearanceSettingsView(
                AppearanceState(
                    "Same as the phone \u00B7 Light \u00B7 Dark \u00B7 Black (OLED)", "Sky blue (Hearth default)",
                    false, true, true, "Comfortable \u00B7 Compact (20 dp rows)", "Sky wash \u00B7 doodles on \u00B7 dim 0%",
                ),
                n, n, n, sw, sw, sw, n, n, n,
            )
        }
    }

    @Test fun b3() = shot("b3-notifications", 390, 844) {
        HearthTheme {
            NotificationSettingsView(
                NotificationState(true, true, true, true, true, "Phone default", "Phone default", "Classic nudge"),
                n, sw, sw, sw, n, sw, sw, n, n, n, n, n,
            )
        }
    }

    @Test fun b4() = shot("b4-chats-calls", 390, 844) {
        HearthTheme {
            ChatCallSettingsView(
                ChatCallState(false, false, true, false, true, true, true, false, "Key 7", voiceNotes = true),
                n, sw, sw, sw, n, sw, sw, sw, sw, sw, n,
            )
        }
    }

    @Test fun b5() = shot("b5-backup", 390, 844) {
        HearthTheme {
            BackupSettingsView(
                BackupState(4096, 1024, 903, true, "Daily at 03:00 \u00B7 only on Wi-Fi", true, true, 3, "AES-256-GCM"),
                n, n, n, n, n, n, n, sw, n, sw, sw, n, n, n,
                status = org.hearth.messenger.ui.settings.BackupStatus(org.hearth.messenger.ui.settings.BackupStatus.Kind.Ok, "Last backup finished", "Today at 3:02 AM to this server, took 41 s", "Next automatic backup tomorrow at 3:00 AM", false),
            )
        }
    }

    @Test fun b6() = shot("b6-two-step", 390, 844) {
        HearthTheme {
            TwoStepSettingsView(
                TwoStepState("JBSWY3DP\u2026 (copy)", "", listOf("K7Q4-MX2A", "9RTV-31HB", "LP0Z-88QW", "C5DD-ENF2")),
                n, {}, n, n, n, n,
            )
        }
    }
}
