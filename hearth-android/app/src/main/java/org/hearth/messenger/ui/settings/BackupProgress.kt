package org.hearth.messenger.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import org.hearth.messenger.ui.hearth.HearthProgress

/** The backup and restore bar: the Hearth progress bar, sliding while the length is unknown. */
@Composable
fun BackupProgress(modifier: Modifier = Modifier, progress: (() -> Float)? = null) {
    HearthProgress(progress?.invoke()?.let { if (it.isFinite()) it else 0f }, modifier)
}
