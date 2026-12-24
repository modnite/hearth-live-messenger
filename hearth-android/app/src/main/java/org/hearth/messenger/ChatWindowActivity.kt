package org.hearth.messenger

import android.content.Context
import android.content.Intent
import android.net.Uri

/**
 * One chat in a window of its own, beside the contact list: what Samsung DeX and other desktop windowing get instead of
 * side-by-side panes, the same way the desktop app opens its chat windows (che, Dec 20). Opening the same chat again
 * brings its window to the front.
 */
class ChatWindowActivity : MainActivity() {
    override val windowRoom: String? get() = intent?.getStringExtra(EXTRA_WINDOW_ROOM)

    companion object {
        private const val EXTRA_WINDOW_ROOM = "org.hearth.messenger.WINDOW_ROOM"

        fun open(context: Context, roomId: String) {
            val intent = Intent(context, ChatWindowActivity::class.java)
                .setData(Uri.parse("hearth-window://chat/" + Uri.encode(roomId)))
                .putExtra(EXTRA_WINDOW_ROOM, roomId)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_DOCUMENT or Intent.FLAG_ACTIVITY_LAUNCH_ADJACENT)
            if (context !is android.app.Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
        }
    }
}
