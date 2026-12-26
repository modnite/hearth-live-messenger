package org.hearth.messenger.ui.hearth.settings

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Cameraswitch
import androidx.compose.material.icons.filled.Flip
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.Hd
import androidx.compose.material.icons.filled.Key
import androidx.compose.material.icons.filled.KeyboardReturn
import androidx.compose.material.icons.filled.RecordVoiceOver
import androidx.compose.material.icons.filled.Spellcheck
import androidx.compose.material.icons.filled.FactCheck
import androidx.compose.material.icons.filled.Vibration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import org.hearth.messenger.ui.hearth.CapsTitle
import org.hearth.messenger.ui.hearth.SettingRow

@Immutable
data class ChatCallState(
    val enterSends: Boolean, val readAloud: Boolean, val checkSpelling: Boolean, val hdMedia: Boolean, val nudgeButton: Boolean,
    val mirrorOwnPicture: Boolean, val flipFrontCamera: Boolean, val extraEchoCancelling: Boolean, val keyLine: String,
    /** Null: the server is too old to switch them off. */
    val voiceNotes: Boolean? = null,
    val lessNoise: Boolean = true,
)

@Composable
fun ChatCallSettingsView(
    state: ChatCallState, onBack: () -> Unit,
    onEnterSends: (Boolean) -> Unit, onReadAloud: (Boolean) -> Unit, onCheckSpelling: (Boolean) -> Unit, onTestSpelling: () -> Unit,
    onHdMedia: (Boolean) -> Unit, onNudgeButton: (Boolean) -> Unit, onMirror: (Boolean) -> Unit, onFlipFront: (Boolean) -> Unit,
    onExtraEcho: (Boolean) -> Unit, onCheckKey: () -> Unit, onClearPins: () -> Unit = {}, onVoiceNotes: (Boolean) -> Unit = {},
    onLessNoise: (Boolean) -> Unit = {},
) {
    SettingsPage("Chats and calls", onBack) {
        SwitchRow("Enter sends", state.enterSends, onEnterSends)
        if (state.voiceNotes != null) SwitchRow("Voice notes", state.voiceNotes, onVoiceNotes)
        SwitchRow("Read messages aloud", state.readAloud, onReadAloud)
        SwitchRow("Check spelling", state.checkSpelling, onCheckSpelling)
        SettingRow("Test spell checking", onClick = onTestSpelling)
        SettingRow("Clear pinned history", onClick = onClearPins)
        CapsTitle("Photos and nudges")
        SwitchRow("Send photos and videos in HD", state.hdMedia, onHdMedia)
        SwitchRow("Nudge button", state.nudgeButton, onNudgeButton)
        CapsTitle("Calls")
        SwitchRow("Mirror my own picture", state.mirrorOwnPicture, onMirror)
        SwitchRow("Flip front camera for others", state.flipFrontCamera, onFlipFront)
        SwitchRow("Noise cancelling", state.lessNoise, onLessNoise)
        SwitchRow("Extra echo cancelling", state.extraEchoCancelling, onExtraEcho)
        CapsTitle("End-to-end encryption")
        SettingRow("Encrypted chats on this phone", state.keyLine, onClick = onCheckKey)
    }
}
