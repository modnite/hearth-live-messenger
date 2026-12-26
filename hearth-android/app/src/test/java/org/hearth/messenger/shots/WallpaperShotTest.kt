package org.hearth.messenger.shots

import android.graphics.Bitmap
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import org.hearth.messenger.ui.chat.Wallpapers
import org.hearth.messenger.ui.chat.drawDoodles
import org.hearth.messenger.ui.chat.paintWallpaper
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import kotlin.math.abs

/** The doodles kept as a picture must look like the doodles drawn line by line. → app/build/shots/wallpaper-*.png */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-xxhdpi", application = android.app.Application::class)
class WallpaperShotTest {
    private fun picture(name: String, draw: DrawScope.() -> Unit): Bitmap {
        val b = ImageBitmap(1080, 2340)
        CanvasDrawScope().draw(Density(3f), LayoutDirection.Ltr, Canvas(b), Size(1080f, 2340f), draw)
        val bitmap = b.asAndroidBitmap()
        File("build/shots").mkdirs()
        File("build/shots/wallpaper-$name.png").outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return bitmap
    }

    private fun same(name: String, bg: Color, accent: Color, base: Float) {
        val lines = picture("$name-lines") { drawRect(bg); drawDoodles(accent, base) }
        val kept = picture("$name-kept") { paintWallpaper(Wallpapers.DEFAULT, true, null, 0, accent, bg) }
        val a = IntArray(1080 * 2340); lines.getPixels(a, 0, 1080, 0, 0, 1080, 2340)
        val b = IntArray(1080 * 2340); kept.getPixels(b, 0, 1080, 0, 0, 1080, 2340)
        assertTrue("there are doodles", a.toSet().size > 20)
        fun apart(i: Int) = maxOf(abs((a[i] shr 16 and 255) - (b[i] shr 16 and 255)), abs((a[i] shr 8 and 255) - (b[i] shr 8 and 255)), abs((a[i] and 255) - (b[i] and 255)))
        // The edges of a line may round differently here and there, which no eye can see. A moved or missing doodle would be thousands of points.
        val off = a.indices.count { apart(it) > 4 }
        assertTrue("$name: $off points differ, at most ${a.indices.maxOf { apart(it) }} of 255", off < 1000 && a.indices.all { apart(it) < 25 })
    }

    @Test fun dark() = same("dark", Color(0xFF14181F), Color(0xFF4DA3FF), 0.26f)
    @Test fun light() = same("light", Color(0xFFF4F6FA), Color(0xFF2F7DE1), 0.22f)
}
