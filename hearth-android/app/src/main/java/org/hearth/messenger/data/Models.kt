package org.hearth.messenger.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** What the Hearth server calls a person. */
@Serializable
data class User(
    val id: String,
    val username: String = "",
    val displayName: String = "",
    val avatarColor: String = "#7c6cff",
    val avatar: String? = null,
    val wallpaper: String? = null,
    val status: String = "offline",
    val statusMessage: String = "",
    /** When this person switched voice notes off, null while they are on; -1 when the server does not say (see VoiceNotes.kt). */
    val voiceNotesOffSince: Long? = -1,
) {
    val isOnline get() = status == "online" || status == "away" || status == "busy"
}

private val videoNames = setOf("mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv", "asf", "flv", "mpg", "mpeg", "mts", "m2ts", "ogv", "3gp", "3g2", "vob", "dv")
private val soundNames = setOf("mp3", "m4a", "m4b", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff", "aifc", "caf", "amr", "ape", "wv", "tta", "mka")
private val photoNames = setOf("jpg", "jpeg", "png", "gif", "webp", "bmp")
private val drawn = setOf("jpeg", "jpg", "pjpeg", "png", "x-png", "apng", "gif", "webp", "bmp", "x-ms-bmp", "heic", "heif", "avif")
private val noteNames = setOf("mid", "midi", "kar", "m3u", "m3u8", "pls")
private val noteTypes = setOf("audio/midi", "audio/mid", "audio/x-midi", "audio/mpegurl", "audio/x-mpegurl", "audio/x-scpls")
private const val OPAQUE = "application/octet-stream"

/**
 * The type a file is treated as, small letters only. What the sender's system said is often missing or wrong, so the name helps, and types
 * that only sound like a picture, video or sound (a playlist, a drawing program's file, TypeScript) are plain files. The desktop
 * (models.rs) and web apps (format.ts) do the same; docs/attachments/cases.json is tested against all three, so change them together.
 */
fun realType(name: String, mime: String, size: Long): String {
    val m = mime.substringBefore(';').trim().lowercase()
    val ext = name.substringAfterLast('.', "").lowercase()
    val unsaid = m.isEmpty() || m == OPAQUE || m == "application/x-matroska" || m == "application/ogg"
    return when {
        ext in noteNames && !m.startsWith("text/") || m in noteTypes -> OPAQUE
        // source code; a recording with this name is far larger
        ext == "ts" && m.startsWith("video/") && size < 1 shl 20 -> OPAQUE
        m.startsWith("image/") && m.removePrefix("image/") !in drawn -> OPAQUE
        ext in soundNames && (unsaid || m.startsWith("video/")) -> if (ext == "mp3") "audio/mpeg" else "audio/$ext"
        unsaid && ext in videoNames -> "video/mp4"
        unsaid && ext in photoNames -> "image/" + if (ext == "jpg") "jpeg" else ext
        else -> m.ifEmpty { OPAQUE }
    }
}

private val recorded = Regex("""voice-[0-9]+\.[A-Za-z0-9]+""")

/**
 * Recorded in a Hearth app, as opposed to a sound file someone sent. Every version of every client has named its recordings
 * voice-<time>.<type>, so the name tells them apart.
 */
fun isRecording(name: String) = name.isEmpty() || recorded.matches(name)

@Serializable
data class Attachment(
    val id: String,
    val filename: String = "",
    val mime: String = "",
    val size: Long = 0,
    val width: Int? = null,
    val height: Int? = null,
    val encrypted: Int = 0,
    val envelope: String = "",
) {
    val isImage get() = realType(filename, mime, size).startsWith("image/") && encrypted == 0
    val isVideo get() = realType(filename, mime, size).startsWith("video/")

    /** A sticker is an ordinary picture whose file name says so (sticker-….webp), so every other client simply shows it as a picture. */
    val isSticker get() = filename.startsWith("sticker-") && (filename.endsWith(".webp") || filename.endsWith(".png") || filename.endsWith(".gif"))
}

@Serializable
data class Reaction(
    @SerialName("user_id") val userId: String,
    val emoji: String,
)

@Serializable
data class MessageQuote(
    val id: String,
    val userId: String = "",
    val body: String = "",
    val deleted: Boolean = false,
)

@Serializable
data class Message(
    val id: String,
    val roomId: String,
    val userId: String,
    val body: String = "",
    val createdAt: Long,
    val editedAt: Long? = null,
    val deletedAt: Long? = null,
    val replyTo: MessageQuote? = null,
    val forwarded: Boolean = false,
    val attachments: List<Attachment> = emptyList(),
    val reactions: List<Reaction> = emptyList(),
    val user: User? = null,
)

@Serializable
data class RoomRead(
    val userId: String,
    val lastReadAt: Long = 0,
)

@Serializable
data class Room(
    val id: String,
    val kind: String = "group",
    val name: String = "",
    val topic: String = "",
    val avatar: String? = null,
    val encrypted: Boolean = false,
    val createdAt: Long = 0,
    /** Who made the group, the one who may remove people. Null for a group from before the server recorded it. */
    val createdBy: String? = null,
    val members: List<User> = emptyList(),
    val lastMessage: Message? = null,
    val unread: Int = 0,
    /** Archived by me: out of the main list and quiet, but the unread count still counts. */
    val archived: Boolean = false,
    /** Muted until this moment (server milliseconds); null or a past moment means not muted. */
    val mutedUntil: Long? = null,
    /** How much of this chat reaches me: "all", "mentions", or "none". Standing, unlike a mute. */
    val notifyLevel: String = "all",
    val reads: List<RoomRead> = emptyList(),
    val pinned: List<Message> = emptyList(),
    /** Pins whose banner I closed (my pinned history, kept by the server so it stays closed on every device). */
    val pinsClosed: List<String> = emptyList(),
) {
    /** The pinned banner: the newest pin, unless I closed it. */
    val pinBanner: Message? get() = pinned.firstOrNull()?.takeIf { it.id !in pinsClosed }

    val isDm get() = kind == "dm"

    /** A direct chat is named after the other person; a group after itself. */
    fun title(meId: String): String =
        if (isDm) members.firstOrNull { it.id != meId }?.displayName?.ifBlank { null } ?: name.ifBlank { "Chat" }
        else name.ifBlank { "Group" }

    fun other(meId: String): User? = if (isDm) members.firstOrNull { it.id != meId } else null
}

@Serializable
data class ContactsResponse(
    val contacts: List<String> = emptyList(),
    val incoming: List<User> = emptyList(),
    val outgoing: List<User> = emptyList(),
)

@Serializable
data class UsersResponse(val users: List<User> = emptyList())

@Serializable
data class UserResponse(val user: User)

@Serializable
data class RoomsResponse(val rooms: List<Room> = emptyList())

@Serializable
data class RoomResponse(val room: Room)

@Serializable
data class SkippedMember(val id: String, val reason: String)

/** What the server did with a request to add people: who is in now, and who it left out and why. */
@Serializable
data class AddMembersResponse(val room: Room, val added: List<String> = emptyList(), val skipped: List<SkippedMember> = emptyList())

@Serializable
data class MessagesResponse(
    val messages: List<Message> = emptyList(),
    /** Whether there is more on either side of this page. Servers before 1.14.0 don't say. */
    val older: Boolean? = null,
    val newer: Boolean? = null,
)

/** One thing shared in a room, from the room's media list. */
@Serializable
data class RoomMediaItem(
    val id: String,
    val filename: String = "",
    val mime: String = "",
    val size: Long = 0,
    val width: Int? = null,
    val height: Int? = null,
    val encrypted: Int = 0,
    val envelope: String = "",
    val createdAt: Long = 0,
    val messageId: String = "",
    val userId: String = "",
) {
    val attachment get() = Attachment(id, filename, mime, size, width, height, encrypted, envelope)
}

@Serializable
data class RoomMediaResponse(val media: List<RoomMediaItem> = emptyList())

@Serializable
data class MessageResponse(val message: Message)

@Serializable
data class CallToken(val url: String, val token: String, val room: String = "", val encryption: CallEncryption? = null)

/** How a call is sealed: "none", "chat" (the chat's key) or "call" (its own key). An older server says nothing. */
@Serializable
data class CallEncryption(val mode: String = "", val keyId: String? = null, val wrap: WrapDto? = null)

/** The key a call has now, wrapped to this device if anyone did that yet. */
@Serializable
data class CallKeyNow(val keyId: String? = null, val wrap: WrapDto? = null)

@Serializable
data class CallDevice(val id: String, val publicKey: String)

@Serializable
data class CallDevices(val devices: List<CallDevice> = emptyList())

@Serializable
data class LinkPreview(
    val url: String,
    val title: String? = null,
    val description: String? = null,
    val image: String? = null,
    val siteName: String? = null,
)

@Serializable
data class PreviewResponse(val preview: LinkPreview? = null)

@Serializable
data class SearchResult(
    val message: Message,
    val room: SearchRoom? = null,
)

@Serializable
data class SearchRoom(val id: String, val kind: String = "", val name: String = "")

@Serializable
data class SearchResponse(val results: List<SearchResult> = emptyList())

@Serializable
data class NativeDevice(
    val deviceId: String,
    val token: String,
    val cursor: Long = 0,
    val expiresAt: Long = 0,
    val userId: String = "",
)

@Serializable
data class PushPayload(
    val title: String = "",
    val body: String = "",
    val roomId: String? = null,
    val url: String? = null,
    val tag: String? = null,
    val renotify: Boolean = false,
    val urgent: Boolean = false,
    val callStartedAt: Long? = null,
)

@Serializable
data class NativeEvent(
    val id: Long,
    val kind: String = "notification",
    val createdAt: Long = 0,
    val expiresAt: Long = 0,
    val payload: PushPayload = PushPayload(),
)

@Serializable
data class NativeEvents(
    val events: List<NativeEvent> = emptyList(),
    val cursor: Long = 0,
)

/** A call someone has going in a room, as the server reports it. */
data class ActiveCall(
    val roomId: String,
    val ringing: Boolean,
    val startedBy: String,
    val startedByName: String,
    val startedAt: Long,
    val participants: List<String>,
)

@Serializable
data class ServerInfo(val name: String? = null, val version: String? = null, val software: String? = null, val features: Map<String, Boolean> = emptyMap())

@Serializable
data class AuthConfig(val registration: String = "invite", val twoStep: Boolean = false)

@Serializable
data class TwoStepStatus(val enabled: Boolean = false, val recoveryLeft: Int = 0)

@Serializable
data class TwoStepSetup(val secret: String, val uri: String)

@Serializable
data class TwoStepRecovery(val recovery: List<String> = emptyList())

/** Someone found by exact username or friend code, or someone on the blocked list. */
@Serializable
data class LookupResult(val user: User? = null, val relation: String = "none")

@Serializable
data class FriendCode(val code: String, val display: String)

@Serializable
data class BlocksResponse(val blocked: List<User> = emptyList())

// ------------------------------------------------------------------ stickers kept on the server

/** One sticker on the server. [url] is the full WebP (animated stays animated), [thumb] a small one for grids. */
@Serializable
data class Sticker(
    val id: String,
    val packId: String? = null,
    val mine: Boolean = false,
    val emoji: String = "",
    val keywords: String = "",
    val width: Int = 0,
    val height: Int = 0,
    val animated: Boolean = false,
    val url: String = "",
    val thumb: String = "",
) {
    /** The name a chat shows as a sticker, and that leads back to this sticker. */
    val fileName get() = "sticker-$id.webp"
}

@Serializable
data class StickerPack(
    val id: String,
    val title: String,
    val author: String = "",
    val licence: String = "",
    val source: String = "",
    val isDefault: Boolean = false,
    val animated: Boolean = false,
    val count: Int = 0,
    val cover: Sticker? = null,
    val installed: Boolean = false,
    val stickers: List<Sticker> = emptyList(),
)

@Serializable
data class StickerState(
    val rev: Long = 0,
    val packs: List<StickerPack> = emptyList(),
    val favourites: List<Sticker> = emptyList(),
    val recents: List<Sticker> = emptyList(),
    val mine: List<Sticker> = emptyList(),
    val signalPacks: List<SignalPackRef> = emptyList(),
    val signalFavourites: List<SignalStickerRef> = emptyList(),
)

/** A Signal pack this account keeps, by its public id and key: the stickers still come from Signal. */
@Serializable data class SignalPackRef(val id: String, val key: String, val title: String = "")
@Serializable data class SignalStickerRef(val packId: String, val key: String, val stickerId: Int, val emoji: String = "")

@Serializable data class StickerPacksResponse(val packs: List<StickerPack>)
@Serializable data class StickerPackResponse(val pack: StickerPack)
@Serializable data class MyStickerResponse(val sticker: Sticker)

@Serializable data class GifMedia(val url: String = "", val width: Int = 0, val height: Int = 0, val mime: String = "")
@Serializable data class GifItem(val id: String, val title: String = "", val preview: GifMedia = GifMedia(), val full: GifMedia = GifMedia())
@Serializable data class GifStatus(val enabled: Boolean = false, val provider: String = "none", val placeholder: String = "")
@Serializable data class GifPage(val items: List<GifItem> = emptyList(), val page: Int = 1, val hasNext: Boolean = false)

/** One entry of my pinned history: a pin whose banner I closed. */
@Serializable
data class PinHistoryItem(val message: Message, val closedAt: Long = 0)

@Serializable
data class PinHistoryResponse(val items: List<PinHistoryItem> = emptyList(), val closed: List<String> = emptyList())

/** The server's answers while a file is sent in pieces. */
@Serializable
data class UploadOpened(val id: String, val chunk: Int = 8 * 1024 * 1024)

@Serializable
data class UploadAt(val received: Long = 0)
