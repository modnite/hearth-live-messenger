package org.hearth.messenger.ui.hearth

import android.content.Context
import android.graphics.Typeface
import android.graphics.fonts.FontFamily
import android.os.Build
import androidx.compose.ui.text.font.AndroidFont
import androidx.compose.ui.text.font.FontLoadingStrategy
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.core.content.res.ResourcesCompat
import org.hearth.messenger.R

/**
 * One of the app's text fonts with the bundled Noto Color Emoji right behind it, ahead of the phone's own fonts. The phone's emoji (Samsung's,
 * for one) are never used. Android 8 and 9 cannot put a font there and keep theirs.
 */
class EmojiFont(internal val res: Int, override val weight: FontWeight) :
    AndroidFont(FontLoadingStrategy.Blocking, Loader, FontVariation.Settings()) {
    override val style: FontStyle = FontStyle.Normal
    override fun equals(other: Any?) = other is EmojiFont && other.res == res && other.weight == weight
    override fun hashCode() = res * 31 + weight.hashCode()

    private object Loader : TypefaceLoader {
        private val loaded = java.util.concurrent.ConcurrentHashMap<Int, Typeface>()
        @Volatile private var emoji: FontFamily? = null

        override fun loadBlocking(context: Context, font: AndroidFont): Typeface? {
            val res = (font as EmojiFont).res
            loaded[res]?.let { return it }
            val made = if (Build.VERSION.SDK_INT >= 29) withEmoji(context, res) else ResourcesCompat.getFont(context, res)
            return made?.also { loaded[res] = it }
        }

        override suspend fun awaitLoad(context: Context, font: AndroidFont): Typeface? = loadBlocking(context, font)

        @androidx.annotation.RequiresApi(29)
        private fun withEmoji(context: Context, res: Int): Typeface {
            fun file(id: Int) = android.graphics.fonts.Font.Builder(context.resources, id).build()
            val noto = emoji ?: FontFamily.Builder(file(R.font.noto_color_emoji)).build().also { emoji = it }
            val text = file(res)
            return Typeface.CustomFallbackBuilder(FontFamily.Builder(text).build())
                .addCustomFallback(noto).setStyle(text.style).setSystemFallback("sans-serif").build()
        }
    }
}
