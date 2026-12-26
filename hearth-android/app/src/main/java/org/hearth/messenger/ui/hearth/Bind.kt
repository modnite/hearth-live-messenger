package org.hearth.messenger.ui.hearth

import org.hearth.messenger.data.Attachment
import org.hearth.messenger.data.Message
import org.hearth.messenger.data.Room
import org.hearth.messenger.data.User
import org.hearth.messenger.ui.components.parseColor
import org.hearth.messenger.ui.hearth.home.Buddy
import org.hearth.messenger.ui.hearth.home.ChatItem
import org.hearth.messenger.ui.hearth.home.MeHeader
import org.hearth.messenger.ui.hearth.home.Picture
import org.hearth.messenger.ui.hearth.home.PreviewKind
import org.hearth.messenger.ui.hearth.home.Request
import org.hearth.messenger.ui.listTime

/*
 * Turns Hearth Live Messenger's engine models into the plain values the Hearth views draw.
 * Pure functions, so the screens stay thin and these can be tested on the JVM.
 */

fun presenceOf(status: String?): Presence = when (status) {
    "online" -> Presence.Online
    "busy" -> Presence.Busy
    "away" -> Presence.Away
    else -> Presence.Offline
}

/** The word under your name, and the status menu's entries in order. */
val StatusChoices = listOf("online" to "Available", "busy" to "Busy", "away" to "Away", "invisible" to "Appear offline")

fun statusWord(status: String?): String = StatusChoices.firstOrNull { it.first == status }?.second ?: "Appear offline"

/** A person's picture; [server] is put in front of a path the server gave without one. */
fun pictureOf(user: User?, server: String, fallbackName: String = ""): Picture {
    val name = user?.displayName?.ifBlank { null } ?: user?.username ?: fallbackName
    return Picture(
        url = user?.avatar?.let { if (it.startsWith("http")) it else server + it },
        fallback = parseColor(user?.avatarColor ?: "#7D8FA3"),
        letter = name.take(1),
    )
}

fun pictureOf(room: Room, meId: String, server: String): Picture =
    if (room.isDm) pictureOf(room.other(meId), server, room.title(meId))
    else Picture(
        url = room.avatar?.let { if (it.startsWith("http")) it else server + it },
        letter = room.title(meId).take(1),
    )

fun meHeader(me: User?, server: String): MeHeader {
    // "invisible" shows as offline to others but you still see that you chose it.
    val status = me?.status ?: "offline"
    return MeHeader(
        name = me?.displayName?.ifBlank { null } ?: me?.username ?: "",
        presence = presenceOf(status),
        statusWord = statusWord(status),
        personalMessage = me?.statusMessage ?: "",
        picture = pictureOf(me, server),
    )
}

fun isMuted(room: Room, now: Long = System.currentTimeMillis()): Boolean {
    val until = room.mutedUntil ?: return room.notifyLevel == "none"
    return until == -1L || until > now || room.notifyLevel == "none"
}

/** The grey line under a chat's name, as Hearth Live Messenger wrote it, and what kind of line it is. */
fun previewOf(
    room: Room,
    meId: String,
    typingNames: List<String>,
    inCall: Boolean,
    mimeOf: (Attachment) -> String = { it.mime },
    textOf: (String) -> String? = { it },
    sending: Pair<String, String>? = null,
): Pair<String, PreviewKind> {
    if (sending != null) return ((if (room.isDm) "" else sending.first + " is ") + org.hearth.messenger.data.doing(sending.second) + "…") to PreviewKind.Typing
    if (typingNames.isNotEmpty()) return (if (room.isDm) "typing…" else typingNames.first() + " is typing…") to PreviewKind.Typing
    if (inCall) return "In a call" to PreviewKind.InCall
    val last: Message = room.lastMessage ?: return "No messages yet" to PreviewKind.Text
    val who = when {
        last.userId == meId -> "You: "
        !room.isDm -> (last.user?.displayName?.substringBefore(' ') ?: "").let { if (it.isNotEmpty()) "$it: " else "" }
        else -> ""
    }
    if (last.deletedAt != null) return (who + "Message deleted") to PreviewKind.Text
    if (last.attachments.isNotEmpty()) {
        val a = last.attachments.first()
        val mime = mimeOf(a)
        val sort = org.hearth.messenger.ui.chat.MediaKind.of(a.filename, mime, a.size)
        val kind = when {
            a.isSticker -> "Sticker"
            sort == org.hearth.messenger.ui.chat.MediaKind.Photo -> "Photo"
            sort == org.hearth.messenger.ui.chat.MediaKind.Video -> "Video"
            sort == org.hearth.messenger.ui.chat.MediaKind.Voice -> "Voice message"
            else -> a.filename.ifBlank { "File" }
        }
        val text = if (last.body.isNotBlank()) "$kind  ${textOf(last.body) ?: ""}".trim() else kind
        return (who + org.hearth.messenger.data.Formatting.oneLine(text)) to PreviewKind.Text
    }
    val text = textOf(last.body) ?: return "Encrypted message" to PreviewKind.Locked
    return (who + org.hearth.messenger.data.Formatting.oneLine(text)) to PreviewKind.Text
}

fun chatItem(
    room: Room,
    meId: String,
    users: Map<String, User>,
    typing: Set<String>,
    inCall: Boolean,
    server: String,
    mimeOf: (Attachment) -> String = { it.mime },
    textOf: (String) -> String? = { it },
    sending: Map<String, String> = emptyMap(),
): ChatItem {
    fun first(id: String) = (users[id] ?: room.members.firstOrNull { it.id == id })?.displayName?.substringBefore(' ')?.ifBlank { null } ?: "Someone"
    val typingNames = typing.filter { it != meId }.map(::first)
    val sender = sending.entries.firstOrNull()?.let { first(it.key) to it.value }
    val (preview, kind) = previewOf(room, meId, typingNames, inCall, mimeOf, textOf, sender)
    val other = room.other(meId)?.let { users[it.id] ?: it }
    return ChatItem(
        id = room.id,
        title = room.title(meId),
        preview = preview,
        kind = kind,
        time = room.lastMessage?.createdAt?.let { listTime(it) } ?: "",
        unread = room.unread,
        online = if (room.isDm) other?.isOnline == true else room.members.any { it.id != meId && (users[it.id] ?: it).isOnline },
        muted = isMuted(room),
        picture = pictureOf(room.copy(members = room.members.map { users[it.id] ?: it }), meId, server),
    )
}

/** Newest activity first, as the board's list is. */
fun sortedChats(rooms: List<Room>): List<Room> = rooms.sortedByDescending { it.lastMessage?.createdAt ?: it.createdAt }

fun buddyOf(user: User, typing: Boolean = false): Buddy = Buddy(
    id = user.id,
    name = user.displayName.ifBlank { user.username },
    presence = presenceOf(user.status),
    note = user.statusMessage,
    typing = typing,
)

fun requestsOf(incoming: List<User>, outgoing: List<User>): List<Request> =
    incoming.map { Request(it.id, it.displayName.ifBlank { it.username }, true) } +
        outgoing.map { Request(it.id, it.displayName.ifBlank { it.username }, false) }
