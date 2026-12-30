package org.hearth.messenger.ui.hearth

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import org.hearth.messenger.R

/**
 * The Hearth Live Messenger look, taken value for value from the approved v2 boards
 * (docs/design/mockups in the hearth-live-messenger repo, MobileA/B/C). Every screen draws
 * with these and nothing else, so the app reads as one design. The colours come from the
 * current [Palette] (Appearance: theme, accent, phone colours), so they are read, not stored.
 */
object H {
    val Text: Color get() = HearthLook.palette.Text
    val TextSoft: Color get() = HearthLook.palette.TextSoft
    val TextFaint: Color get() = HearthLook.palette.TextFaint
    val Who: Color get() = HearthLook.palette.Who
    val Section: Color get() = HearthLook.palette.Section
    val Link: Color get() = HearthLook.palette.Link
    val Typing: Color get() = HearthLook.palette.Typing
    val Caption: Color get() = HearthLook.palette.Caption
    val Danger: Color get() = HearthLook.palette.Danger
    val Sky: Color get() = HearthLook.palette.Sky
    val Sky2: Color get() = HearthLook.palette.Sky2
    val Sky3: Color get() = HearthLook.palette.Sky3
    val BarTop: Color get() = HearthLook.palette.BarTop
    val BarBottom: Color get() = HearthLook.palette.BarBottom
    val Accent: Color get() = HearthLook.palette.Accent
    val Line: Color get() = HearthLook.palette.Line
    val LineSoft: Color get() = HearthLook.palette.LineSoft
    val LineMenu: Color get() = HearthLook.palette.LineMenu
    val ChipFill: Color get() = HearthLook.palette.ChipFill
    val Wall: Color get() = HearthLook.palette.Wall
    val NavBottom: Color get() = HearthLook.palette.NavBottom
    val NavOn: Color get() = HearthLook.palette.NavOn
    val NavOnText: Color get() = HearthLook.palette.NavOnText
    val Badge: Color get() = HearthLook.palette.Badge
    val SwitchOff: Color get() = HearthLook.palette.SwitchOff
    val Field: Color get() = HearthLook.palette.Field
    val FieldText: Color get() = HearthLook.palette.FieldText
    val CardLine: Color get() = HearthLook.palette.CardLine
    val Notice: Color get() = HearthLook.palette.Notice
    val NoticeLine: Color get() = HearthLook.palette.NoticeLine
    val OutTop: Color get() = HearthLook.palette.OutTop
    val OutBottom: Color get() = HearthLook.palette.OutBottom
    val OutLine: Color get() = HearthLook.palette.OutLine
    val OutText: Color get() = HearthLook.palette.OutText
    val InLine: Color get() = HearthLook.palette.InLine
    val ReplyBar: Color get() = HearthLook.palette.ReplyBar
    val ReplyText: Color get() = HearthLook.palette.ReplyText
    val SysLine: Color get() = HearthLook.palette.SysLine
    val SelTop: Color get() = HearthLook.palette.SelTop
    val SelBottom: Color get() = HearthLook.palette.SelBottom
    val SelLine: Color get() = HearthLook.palette.SelLine
    val Online: Color get() = HearthLook.palette.Online
    val Offline: Color get() = HearthLook.palette.Offline
    val SqOnline: Color get() = HearthLook.palette.SqOnline
    val GreenText: Color get() = HearthLook.palette.GreenText
    val SqBusy: Color get() = HearthLook.palette.SqBusy
    val SqAway: Color get() = HearthLook.palette.SqAway
    val SqOffline: Color get() = HearthLook.palette.SqOffline
    val NoticeFill: Color get() = HearthLook.palette.NoticeFill
    val NoticeEdge: Color get() = HearthLook.palette.NoticeEdge
    val TagDevice: Color get() = HearthLook.palette.TagDevice
    val TagDeviceText: Color get() = HearthLook.palette.TagDeviceText
    val TagServer: Color get() = HearthLook.palette.TagServer
    val Dark: Color get() = HearthLook.palette.Dark
    val DarkText: Color get() = HearthLook.palette.DarkText
    val CallButton: Color get() = HearthLook.palette.CallButton
    val Leave: Color get() = HearthLook.palette.Leave
    val Surface: Color get() = HearthLook.palette.Surface
    val Card: Color get() = HearthLook.palette.Card
    val BubbleIn: Color get() = HearthLook.palette.BubbleIn
    val OnBar: Color get() = HearthLook.palette.OnBar
    val Menu: Color get() = HearthLook.palette.Menu
    val MenuLine: Color get() = HearthLook.palette.MenuLine
    val GlossyTop: Color get() = HearthLook.palette.GlossyTop
    val GlossyBottom: Color get() = HearthLook.palette.GlossyBottom
    val GlossyText: Color get() = HearthLook.palette.GlossyText
    val PlainTop: Color get() = HearthLook.palette.PlainTop
    val PlainBottom: Color get() = HearthLook.palette.PlainBottom
    val PlainLine: Color get() = HearthLook.palette.PlainLine
    val DangerLine: Color get() = HearthLook.palette.DangerLine
    val ComposerTop: Color get() = HearthLook.palette.ComposerTop
    val ComposerBottom: Color get() = HearthLook.palette.ComposerBottom
    val NavTop: Color get() = HearthLook.palette.NavTop
    val InputFill: Color get() = HearthLook.palette.InputFill
    val InputLine: Color get() = HearthLook.palette.InputLine
    val Hint: Color get() = HearthLook.palette.Hint
    val CheckOn: Color get() = HearthLook.palette.CheckOn
    val Knob: Color get() = HearthLook.palette.Knob

    val Scrim: Color get() = if (HearthLook.dark) Color(0xB3000000) else Color(0x730A1E2D)

    val bar: Brush get() = Brush.verticalGradient(listOf(BarTop, BarBottom))
    val nav: Brush get() = Brush.verticalGradient(listOf(NavTop, NavBottom))
    val out: Brush get() = Brush.verticalGradient(listOf(OutTop, OutBottom))
    val glossy: Brush get() = Brush.verticalGradient(listOf(GlossyTop, GlossyBottom))
    val plain: Brush get() = Brush.verticalGradient(listOf(PlainTop, PlainBottom))
    val composer: Brush get() = Brush.verticalGradient(listOf(ComposerTop, ComposerBottom))
    val selected: Brush get() = Brush.verticalGradient(listOf(SelTop, SelBottom))

    /** Selawik, with every emoji from the bundled Noto Color Emoji: the same pictures in the picker, the message box and chats, on every phone. */
    val Font = FontFamily(
        EmojiFont(R.font.selawik_regular, FontWeight.Normal),
        EmojiFont(R.font.selawik_semibold, FontWeight.SemiBold),
        EmojiFont(R.font.selawik_bold, FontWeight.Bold),
    )

    /** Body text: 14 sp, line height 1.35 as on the boards. */
    val body: TextStyle get() = TextStyle(fontFamily = Font, fontSize = 14.sp, lineHeight = 19.sp, color = Text)
    val bold: TextStyle get() = body.copy(fontWeight = FontWeight.SemiBold)
    val small: TextStyle get() = body.copy(fontSize = 12.5.sp, lineHeight = 17.sp, color = TextSoft)
    val tiny: TextStyle get() = body.copy(fontSize = 11.5.sp, lineHeight = 15.sp, color = Who)
    val section: TextStyle get() = body.copy(fontSize = 16.sp, lineHeight = 21.sp, color = Section)
    val caps: TextStyle get() = body.copy(fontSize = 12.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.8.sp, color = Section)
    val title: TextStyle get() = body.copy(fontSize = 18.sp, lineHeight = 23.sp, fontWeight = FontWeight.SemiBold, color = OnBar)
    val name: TextStyle get() = body.copy(fontSize = 18.sp, lineHeight = 23.sp)
}

/** Material underneath (dialogs, text selection, ripples) takes the same colours and font. */
@Composable
fun HearthTheme(content: @Composable () -> Unit) {
    val scheme = if (HearthLook.dark) darkColorScheme(
        primary = H.Accent, onPrimary = H.OnBar,
        secondary = H.Sky, background = H.Surface, surface = H.Surface,
        onBackground = H.Text, onSurface = H.Text, outline = H.Field,
        surfaceVariant = H.Wall, onSurfaceVariant = H.TextSoft, error = H.Danger,
        secondaryContainer = H.ChipFill, onSecondaryContainer = H.Section, surfaceContainerHighest = H.Card, surfaceContainerHigh = H.Card, surfaceContainer = H.Card,
        surfaceContainerLow = H.Surface, surfaceContainerLowest = H.Surface, primaryContainer = H.NavOn, onPrimaryContainer = H.NavOnText,
    ) else lightColorScheme(
        primary = H.Accent, onPrimary = H.OnBar,
        secondary = H.Sky, background = H.Surface, surface = H.Surface,
        onBackground = H.Text, onSurface = H.Text, outline = H.Field,
        surfaceVariant = H.Wall, onSurfaceVariant = H.TextSoft, error = H.Danger,
        // Selected chips and filled tiles in the Material parts (sticker and GIF picker) stay in the Hearth blues, not Material's lilac.
        secondaryContainer = H.Sky3, onSecondaryContainer = H.Section, surfaceContainerHighest = H.Wall, surfaceContainerHigh = H.Wall, surfaceContainer = H.Wall,
        primaryContainer = H.NavOn, onPrimaryContainer = H.NavOnText,
    )
    val base = Typography()
    val t = Typography(
        bodyLarge = H.body, bodyMedium = H.body, bodySmall = H.small,
        titleLarge = base.titleLarge.copy(fontFamily = H.Font, color = H.Text), titleMedium = H.bold, titleSmall = H.bold,
        labelLarge = H.bold, labelMedium = H.small, labelSmall = H.tiny,
        headlineSmall = base.headlineSmall.copy(fontFamily = H.Font, color = H.Text),
    )
    MaterialTheme(colorScheme = scheme, typography = t) {
        androidx.compose.runtime.CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides H.Text, androidx.compose.foundation.LocalIndication provides HearthPress) { Box { content() } }
    }
}
