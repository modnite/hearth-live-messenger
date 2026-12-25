package org.hearth.messenger.ui.send

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.net.Uri
import android.view.DragEvent
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.draganddrop.dragAndDropTarget
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draganddrop.DragAndDropEvent
import androidx.compose.ui.draganddrop.DragAndDropTarget
import androidx.compose.ui.draganddrop.toAndroidDragEvent
import androidx.compose.ui.platform.LocalContext

/** Files dragged here from another app (DeX, split screen, a tablet) go to [onFiles]. Dragged text is left to the message box. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.takesDroppedFiles(onFiles: (List<Uri>) -> Unit): Modifier {
    val latest by rememberUpdatedState(onFiles)
    val context = LocalContext.current
    val target = remember(context) {
        object : DragAndDropTarget {
            override fun onDrop(event: DragAndDropEvent): Boolean {
                val drag = event.toAndroidDragEvent()
                // Lets us read the other app's files until this window closes, as with files from the picker.
                context.activity()?.requestDragAndDropPermissions(drag)
                val files = drag.files(context.packageName)
                if (files.isNotEmpty()) latest(files)
                return files.isNotEmpty()
            }
        }
    }
    return dragAndDropTarget(shouldStartDragAndDrop = { it.toAndroidDragEvent().holdsFiles() }, target = target)
}

private fun DragEvent.holdsFiles(): Boolean {
    val kinds = clipDescription ?: return false
    return (0 until kinds.mimeTypeCount).any { !kinds.getMimeType(it).startsWith("text/") || kinds.getMimeType(it) == "text/uri-list" }
}

/** Only other apps' files: with an address of our own or a plain path another app could have Hearth send its private files. */
private fun DragEvent.files(own: String): List<Uri> {
    val clip = clipData ?: return emptyList()
    return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }.filter { it.scheme == "content" && it.authority?.startsWith(own) == false }
}

private tailrec fun Context.activity(): Activity? = this as? Activity ?: (this as? ContextWrapper)?.baseContext?.activity()
