package org.hearth.messenger.ui.hearth.entry

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Contrast
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.Wallpaper
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.VisualTransformation
import org.hearth.messenger.ui.hearth.ButtonKind
import org.hearth.messenger.ui.hearth.FramedTile
import org.hearth.messenger.ui.hearth.H
import org.hearth.messenger.ui.hearth.sideEdges
import org.hearth.messenger.ui.hearth.HearthCard
import org.hearth.messenger.ui.hearth.HearthCheck
import org.hearth.messenger.ui.hearth.HearthField
import org.hearth.messenger.ui.hearth.PillButton
import org.hearth.messenger.ui.hearth.SettingRow
import org.hearth.messenger.ui.hearth.TitleBar
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PictureFill
import org.hearth.messenger.ui.hearth.sky

/* MobileC panels 1 to 3: sign in and create an account, first look, restore on a new phone. Stateless: plain data in, lambdas out. */

/** Everything the sign-in screen shows. [askTwoStep] is true once the server has said it wants a code. */
@Immutable
data class SignInState(
    val server: String = "",
    val username: String = "",
    val password: String = "",
    val twoStepCode: String = "",
    val remember: Boolean = false,
    /** Green line under the server field once it answered, e.g. "Hearth 1.2.4 · calls, backups, two-step on". */
    val serverInfo: String? = null,
    val askTwoStep: Boolean = false,
    /** True when this server wants an invite code or the house key to register. */
    val inviteRequired: Boolean = false,
    val invite: String = "",
    /** One real message ("The username or password is incorrect.", "Try again in 30 s.", "This account is switched off."). */
    val error: String? = null,
    val busy: Boolean = false,
    val logo: Picture = Picture(fallback = Color(0xFF9FB2C0)),
    /** Making a new account instead of signing in: the form asks for a display name too. */
    val creating: Boolean = false,
    val displayName: String = "",
    /** Whether the "Remember this device" box is offered at all. */
    val rememberShown: Boolean = true,
    val showPassword: Boolean = false,
)

@Composable
fun SignInView(
    state: SignInState,
    onServer: (String) -> Unit,
    onUsername: (String) -> Unit,
    onPassword: (String) -> Unit,
    onTwoStepCode: (String) -> Unit,
    onRemember: (Boolean) -> Unit,
    onSignIn: () -> Unit,
    onInvite: (String) -> Unit,
    onCreateAccount: () -> Unit,
    modifier: Modifier = Modifier,
    onDisplayName: (String) -> Unit = {},
    /** Back from making an account to signing in. */
    onHaveAccount: () -> Unit = {},
    /** Restore from a backup; null hides it. */
    onRestore: (() -> Unit)? = null,
    onShowPassword: ((Boolean) -> Unit)? = null,
) {
    val (s0, s1) = org.hearth.messenger.ui.hearth.sideEdges()
    val next = KeyboardActions.Default
    val send = KeyboardActions(onDone = { if (!state.busy) onSignIn() })
    BoxWithConstraints(modifier.fillMaxSize().sky().statusBarsPadding().imePadding()) {
    // A phone on its side: the mark on the left and the form on the right, so Sign in stays on screen.
    val side = maxWidth > maxHeight && maxHeight < 480.dp
    val brand: @Composable () -> Unit = {
            FramedTile(104.dp, online = false, frame = if (state.logo.url == null) appMarkFrame() else null) { if (state.logo.url != null) PictureFill(state.logo) else AppMark() }
            Text(if (state.creating) "Create an account" else "Sign in", style = H.body.copy(fontSize = 26.sp, lineHeight = 35.sp, color = H.Section), modifier = Modifier.padding(top = 12.dp))
    }
    val form: @Composable ColumnScope.() -> Unit = {
            HearthCard(Modifier.padding(top = 14.dp).widthIn(max = 460.dp)) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    HearthField(state.server, onServer, "Server", keyboard = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next))
                    // The line's room is reserved from the start, so nothing moves when the server answers.
                    Box(Modifier.fillMaxWidth().height(16.dp)) {
                        if (state.serverInfo != null) Text(state.serverInfo, maxLines = 1, style = H.body.copy(fontSize = 12.sp, lineHeight = 16.sp, color = if (org.hearth.messenger.ui.hearth.HearthLook.dark) H.SqOnline else Color(0xFF2E7D32)))
                    }
                    if (state.creating && state.inviteRequired) HearthField(state.invite, onInvite, "Invite code or house key", keyboard = KeyboardOptions(imeAction = ImeAction.Next))
                    if (state.creating) HearthField(state.displayName, onDisplayName, "Your name", keyboard = KeyboardOptions(imeAction = ImeAction.Next))
                    HearthField(state.username, onUsername, "Username", keyboard = KeyboardOptions(keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Next), keyboardActions = next)
                    Box {
                        HearthField(
                            state.password, onPassword, if (state.creating) "Password (8+ characters)" else "Password",
                            visual = if (state.showPassword) VisualTransformation.None else PasswordVisualTransformation(),
                            keyboard = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = if (state.askTwoStep && !state.creating) ImeAction.Next else ImeAction.Done),
                            keyboardActions = if (state.askTwoStep && !state.creating) next else send,
                        )
                        if (onShowPassword != null && state.password.isNotEmpty()) Text(
                            if (state.showPassword) "Hide" else "Show", style = H.small.copy(color = H.Accent),
                            modifier = Modifier.align(Alignment.CenterEnd).clickable { onShowPassword(!state.showPassword) }.padding(horizontal = 10.dp, vertical = 8.dp),
                        )
                    }
                    if (state.askTwoStep && !state.creating) HearthField(
                        state.twoStepCode, onTwoStepCode, "Two-step code",
                        keyboard = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done), keyboardActions = send,
                    )
                    if (state.rememberShown && !state.creating) Row(Modifier.clickable { onRemember(!state.remember) }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        HearthCheck(state.remember)
                        Text("Remember this device", style = H.body)
                    }
                }
            }
            PillButton(if (state.creating) "Create account" else "Sign in", ButtonKind.Primary, Modifier.padding(top = 14.dp).widthIn(min = 140.dp).heightIn(min = 39.dp), enabled = !state.busy, onClick = onSignIn)
            if (state.creating) {
                PillButton("I already have an account", ButtonKind.Plain, Modifier.padding(top = 14.dp), enabled = !state.busy, onClick = onHaveAccount)
            } else HearthCard(Modifier.padding(top = 14.dp).widthIn(max = 460.dp)) {
                Text("New here?", style = H.bold.copy(color = H.Section))
                if (state.inviteRequired) HearthField(state.invite, onInvite, "Invite code or house key")
                PillButton("Create an account", ButtonKind.Plain, Modifier.align(Alignment.Start), enabled = !state.busy, onClick = onCreateAccount)
            }
            if (onRestore != null) PillButton("Restore from a backup", ButtonKind.Plain, Modifier.padding(top = 10.dp), enabled = !state.busy, onClick = onRestore)
    }
    if (side) Row(Modifier.fillMaxSize().padding(start = 22.dp + s0, end = 22.dp + s1)) {
        Column(Modifier.weight(1f).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) { brand() }
        Column(Modifier.weight(1.4f).fillMaxHeight().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            form()
            Spacer(Modifier.height(64.dp))
        }
    } else Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 22.dp + s0, end = 22.dp + s1),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(34.dp))
        brand()
        form()
        Spacer(Modifier.height(64.dp))
    }
        if (state.error != null) {
            Text(
                state.error, style = H.small.copy(color = H.Danger), textAlign = TextAlign.Center,
                modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(H.Surface.copy(alpha = 0.92f)).navigationBarsPadding().padding(start = 12.dp + s0, end = 12.dp + s1, top = 12.dp, bottom = 12.dp),
            )
        }
    }
}

/** The Hearth app mark: the butterfly on a night sky, or on a day sky with a dark body in the light theme.
 *  The colours are those of tools/app-icon/make.mjs (NIGHT and DAY). */
@Composable
fun AppMark(modifier: Modifier = Modifier) {
    val dark = org.hearth.messenger.ui.hearth.HearthLook.dark
    val sky = if (dark) listOf(Color(0xFF2F86B5), Color(0xFF12293A)) else listOf(Color(0xFF55B3DF), Color(0xFFD3EDF8))
    val butterfly = if (dark) org.hearth.messenger.R.drawable.hearth_mark else org.hearth.messenger.R.drawable.hearth_mark_day
    Box(modifier.fillMaxSize().background(androidx.compose.ui.graphics.Brush.verticalGradient(sky)), contentAlignment = Alignment.Center) {
        androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(butterfly), null, Modifier.fillMaxSize())
    }
}

/** The blue frame around the mark, in place of the grey one of a person's picture. */
private fun appMarkFrame() = androidx.compose.ui.graphics.Brush.verticalGradient(
    if (org.hearth.messenger.ui.hearth.HearthLook.dark) listOf(Color(0xFF7FB2CC), Color(0xFF3A6880)) else listOf(Color.White, Color(0xFFCFE8F4)),
)

@Immutable
data class FirstLookState(
    /** Current values shown under each row. */
    val themeValue: String = "Same as the phone",
    val accentValue: String = "Hearth blue",
    val wallpaperValue: String = "Sky wash",
)

@Composable
fun FirstLookView(
    state: FirstLookState,
    onTheme: () -> Unit,
    onAccent: () -> Unit,
    onWallpaper: () -> Unit,
    onContinue: () -> Unit,
    modifier: Modifier = Modifier,
    /** Leave everything as it comes; null hides it. */
    onSkip: (() -> Unit)? = null,
) {
    val (e0, e1) = org.hearth.messenger.ui.hearth.sideEdges()
    Column(modifier.fillMaxSize().background(H.Surface)) {
        Box(Modifier.fillMaxWidth().background(H.bar)) { TitleBar("Make it yours", onBack = null, modifier = Modifier.padding(start = sideEdges().first, end = sideEdges().second)) { if (onSkip != null) org.hearth.messenger.ui.hearth.BarWord("Skip", onSkip) } }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 14.dp + e0, end = 14.dp + e1, top = 14.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            SettingRow("Theme", state.themeValue, onClick = onTheme)
            SettingRow("Accent colour", state.accentValue, onClick = onAccent)
            SettingRow("Chat wallpaper", state.wallpaperValue, onClick = onWallpaper)
            PillButton("Continue", ButtonKind.Primary, Modifier.fillMaxWidth().padding(top = 8.dp).heightIn(min = 41.dp), onClick = onContinue)
        }
    }
}

/** What the restore screen found. [summary] is one line such as "Newest: today 03:00 on your Hearth server · 128 MB". */
@Immutable
data class RestoreState(
    val summary: String,
    val headline: String = "A backup was found",
    /** Whether a backup is ready to open here; false hides the unlock card. */
    val found: Boolean = true,
    val restoreLabel: String = "Restore",
    val usePassphrase: Boolean = false,
    val secret: String = "",
    val busy: Boolean = false,
    val error: String? = null,
)

@Composable
fun RestoreView(
    state: RestoreState,
    onUseAccountPassword: () -> Unit,
    onUsePassphrase: () -> Unit,
    onSecret: (String) -> Unit,
    onRestore: () -> Unit,
    onSkip: () -> Unit,
    modifier: Modifier = Modifier,
    /** Pick another place to restore from (a file, a folder, WebDAV, S3 ...); null hides it. */
    onOtherSource: (() -> Unit)? = null,
    /** Extra lines under the buttons, such as the progress of a restore. */
    footer: @Composable () -> Unit = {},
) {
    val (e0, e1) = org.hearth.messenger.ui.hearth.sideEdges()
    Column(modifier.fillMaxSize().background(H.Surface)) {
        Box(Modifier.fillMaxWidth().background(H.bar)) { TitleBar("Restore a backup", onBack = null, modifier = Modifier.padding(start = sideEdges().first, end = sideEdges().second)) }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 14.dp + e0, end = 14.dp + e1, top = 14.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(H.TagServer).border(1.dp, H.CardLine, RoundedCornerShape(10.dp))
                    .padding(horizontal = 13.dp, vertical = 11.dp),
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Text(state.headline, style = H.bold.copy(color = H.Section))
                Text(state.summary, style = H.small.copy(color = H.TextSoft, lineHeight = 19.sp))
            }
            if (state.found) HearthCard {
                Text("Unlock with", style = H.bold.copy(color = H.Section))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    PillButton("Earlier password", if (!state.usePassphrase) ButtonKind.Primary else ButtonKind.Plain, onClick = onUseAccountPassword)
                    PillButton("A passphrase", if (state.usePassphrase) ButtonKind.Primary else ButtonKind.Plain, onClick = onUsePassphrase)
                }
                HearthField(
                    state.secret, onSecret, if (state.usePassphrase) "Passphrase" else "The password you had before",
                    visual = PasswordVisualTransformation(), keyboard = KeyboardOptions(keyboardType = KeyboardType.Password),
                )
            }
            if (state.error != null) Text(state.error, style = H.small.copy(color = H.Danger))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                PillButton(state.restoreLabel, ButtonKind.Primary, Modifier.widthIn(min = 106.dp).heightIn(min = 39.dp), enabled = !state.busy, onClick = onRestore)
                PillButton("Start fresh", ButtonKind.Plain, Modifier.widthIn(min = 137.dp).heightIn(min = 39.dp), onClick = onSkip)
            }
            if (onOtherSource != null) PillButton("Another source", ButtonKind.Plain, Modifier.heightIn(min = 39.dp), enabled = !state.busy, onClick = onOtherSource)
            footer()
        }
    }
}
