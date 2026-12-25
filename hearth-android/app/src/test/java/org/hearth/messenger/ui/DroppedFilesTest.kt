package org.hearth.messenger.ui

import android.content.ClipData
import android.content.ClipDescription
import android.net.Uri
import android.view.DragEvent
import android.view.View
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.runComposeUiTest
import org.hearth.messenger.ui.send.takesDroppedFiles
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class DroppedFilesTest {
    /** What Android tells a window while something is dragged over it; the event's maker is hidden from apps. */
    private fun event(action: Int, kinds: ClipDescription, data: ClipData?): DragEvent {
        val make = DragEvent::class.java.declaredMethods.filter { it.name == "obtain" }.maxBy { it.parameterCount }.apply { isAccessible = true }
        var int = 0
        val args = make.parameterTypes.map { t ->
            when (t) {
                Int::class.javaPrimitiveType -> if (int++ == 0) action else 0
                Float::class.javaPrimitiveType -> 20f
                Boolean::class.javaPrimitiveType -> false
                ClipDescription::class.java -> kinds
                ClipData::class.java -> data
                else -> null
            }
        }
        return make.invoke(null, *args.toTypedArray()) as DragEvent
    }

    private fun dropped(kinds: Array<String>, vararg items: ClipData.Item): List<Uri> {
        var got = emptyList<Uri>()
        runComposeUiTest {
            var view: View? = null
            setContent { view = LocalView.current; Box(Modifier.fillMaxSize().takesDroppedFiles { got = it }) }
            waitForIdle()
            val about = ClipDescription("files", kinds)
            val data = ClipData(about, items[0]).apply { items.drop(1).forEach(::addItem) }
            runOnUiThread {
                for (a in listOf(DragEvent.ACTION_DRAG_STARTED, DragEvent.ACTION_DRAG_ENTERED, DragEvent.ACTION_DRAG_LOCATION, DragEvent.ACTION_DROP, DragEvent.ACTION_DRAG_ENDED))
                    view!!.dispatchDragEvent(event(a, about, data.takeIf { a == DragEvent.ACTION_DROP }))
            }
            waitForIdle()
        }
        return got
    }

    private val photo = Uri.parse("content://com.example.files/1")
    private val paper = Uri.parse("content://com.example.files/2")

    @Test fun severalFilesArriveTogether() =
        assertEquals(listOf(photo, paper), dropped(arrayOf("image/png", "application/pdf"), ClipData.Item(photo), ClipData.Item(paper)))

    @Test fun textIsLeftToTheMessageBox() = assertEquals(emptyList<Uri>(), dropped(arrayOf("text/plain"), ClipData.Item("words")))

    @Test fun ownFilesAndPathsAreRefused() {
        val own = androidx.test.core.app.ApplicationProvider.getApplicationContext<android.content.Context>().packageName
        assertEquals(emptyList<Uri>(), dropped(arrayOf("image/png"), ClipData.Item(Uri.parse("content://$own.files/shared/x")), ClipData.Item(Uri.parse("file:///data/data/$own/files/keys"))))
    }
}
