package org.hearth.messenger.data

import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okio.Buffer
import okio.BufferedSink
import okio.ForwardingSink
import okio.buffer
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** The server said no, or could not be reached. The message is meant to be shown to a person. */
class ApiException(val status: Int, message: String) : Exception(message)

/** How often in a row a step of an upload may fail before the file is given up: a little over a minute. */
private const val UPLOAD_TRIES = 8

val HearthJson = Json {
    ignoreUnknownKeys = true
    coerceInputValues = true
    explicitNulls = false
    isLenient = true
}

private val JSON_TYPE = "application/json; charset=utf-8".toMediaType()

/** Talks to the Hearth server. One instance per signed-in server; the base URL comes from the session store. */
class Api(private val store: SessionStore, val client: OkHttpClient) {
    val base: String get() = store.server

    fun url(path: String) = if (path.startsWith("http")) path else base + path

    private suspend fun Call.await(): Response = suspendCancellableCoroutine { cont ->
        enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                if (cont.isActive) cont.resumeWithException(ApiException(0, friendly(e)))
            }

            override fun onResponse(call: Call, response: Response) {
                cont.resume(response)
            }
        })
        cont.invokeOnCancellation { cancel() }
    }

    private fun friendly(e: IOException): String = when {
        e is java.net.UnknownHostException -> "Can't find that server. Check the address."
        e is java.net.SocketTimeoutException -> "The server took too long to answer."
        e is javax.net.ssl.SSLException -> "A secure connection could not be made to that server."
        else -> "Can't reach the server. Check your connection."
    }

    private suspend fun execute(request: Request, with: OkHttpClient = client.newBuilder().callTimeout(30, TimeUnit.SECONDS).build()): String {
        val call = with.newCall(request)
        val res = call.await()
        // Reading the body is network work: off the main thread, or any response bigger than what was already buffered (a chat's history) fails.
        return withContext(Dispatchers.IO) {
            res.use {
                val text = it.body?.string().orEmpty()
                if (!it.isSuccessful) {
                    val message = runCatching { HearthJson.parseToJsonElement(text).jsonObject["error"]?.jsonPrimitive?.contentOrNull }.getOrNull()
                    throw ApiException(it.code, message ?: it.message.ifBlank { "Something went wrong (${it.code})." })
                }
                text
            }
        }
    }

    private fun json(body: JsonObject): RequestBody = body.toString().toRequestBody(JSON_TYPE)

    private suspend inline fun <reified T> get(path: String): T =
        HearthJson.decodeFromString(execute(Request.Builder().url(url(path)).get().build()))

    private suspend inline fun <reified T> post(path: String, body: JsonObject = buildJsonObject {}): T =
        HearthJson.decodeFromString(execute(Request.Builder().url(url(path)).post(json(body)).build()))

    private suspend fun send(method: String, path: String, body: JsonObject? = null) {
        val builder = Request.Builder().url(url(path))
        builder.method(method, body?.let { json(it) } ?: if (method == "GET") null else "{}".toRequestBody(JSON_TYPE))
        execute(builder.build())
    }

    // ------------------------------------------------------------------ account
    suspend fun me(): User = get<UserResponse>("/api/auth/me").user

    /** What the server says about itself (its name and version), before and after sign-in. */
    suspend fun serverInfo(): ServerInfo = get("/api/server/info")

    /** What a server offers, asked before anyone has signed in to it: the address is whatever was typed on the sign-in form. */
    suspend fun serverInfoAt(address: String): ServerInfo {
        val a = address.trim().trimEnd('/')
        val full = if (a.startsWith("http://") || a.startsWith("https://")) a else "https://$a"
        return get("$full/api/server/info")
    }

    /** The key that seals this account's backups (the server makes it the first time it is asked for). */
    suspend fun backupKey(): BackupKeyResponse = get("/api/backup/key")

    /** One crash report for the server's Crashes page. */
    suspend fun sendCrashReport(body: JsonObject) { send("POST", "/api/crash-reports", body) }

    suspend fun login(username: String, password: String, code: String? = null): User =
        post<UserResponse>("/api/auth/login", buildJsonObject { put("username", username); put("password", password); if (!code.isNullOrBlank()) put("code", code) }).user

    /** What the sign-in screen needs before anyone is signed in: whether the server lets anyone join without an invite code. */
    suspend fun authConfig(): AuthConfig = get("/api/auth/config")

    suspend fun twoStep(): TwoStepStatus = get("/api/auth/2fa")
    suspend fun twoStepSetup(): TwoStepSetup = post("/api/auth/2fa/setup")
    suspend fun twoStepEnable(code: String): TwoStepRecovery = post("/api/auth/2fa/enable", buildJsonObject { put("code", code) })
    suspend fun twoStepDisable(password: String, code: String) { send("POST", "/api/auth/2fa/disable", buildJsonObject { put("password", password); put("code", code) }) }

    suspend fun register(invite: String, username: String, displayName: String, password: String): User =
        post<UserResponse>(
            "/api/auth/register",
            buildJsonObject { put("invite", invite); put("username", username); put("displayName", displayName); put("password", password) },
        ).user

    suspend fun logout() = send("POST", "/api/auth/logout", buildJsonObject {})

    suspend fun updateMe(displayName: String? = null, statusMessage: String? = null, voiceNotes: Boolean? = null): User =
        HearthJson.decodeFromString<UserResponse>(
            execute(
                Request.Builder().url(url("/api/auth/me")).patch(
                    json(buildJsonObject {
                        displayName?.let { put("displayName", it) }
                        statusMessage?.let { put("statusMessage", it) }
                        voiceNotes?.let { put("voiceNotes", it) }
                    }),
                ).build(),
            ),
        ).user

    /** A group's picture, shown to every member. */
    suspend fun uploadRoomAvatar(roomId: String, bytes: ByteArray, mime: String): Room {
        val form = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("file", "group", bytes.toRequestBody(mime.toMediaType())).build()
        return HearthJson.decodeFromString<RoomResponse>(execute(Request.Builder().url(url("/api/rooms/$roomId/avatar")).post(form).build())).room
    }

    suspend fun deleteRoomAvatar(roomId: String): Room =
        HearthJson.decodeFromString<RoomResponse>(execute(Request.Builder().url(url("/api/rooms/$roomId/avatar")).delete().build())).room

    suspend fun uploadAvatar(bytes: ByteArray, mime: String): User {
        val form = MultipartBody.Builder().setType(MultipartBody.FORM)
            .addFormDataPart("file", "avatar", bytes.toRequestBody(mime.toMediaType())).build()
        return HearthJson.decodeFromString<UserResponse>(execute(Request.Builder().url(url("/api/auth/avatar")).post(form).build())).user
    }

    // ------------------------------------------------------------------ people
    suspend fun users(): List<User> = get<UsersResponse>("/api/users").users
    suspend fun contacts(): ContactsResponse = get("/api/contacts")
    suspend fun addContact(username: String) = send("POST", "/api/contacts", buildJsonObject { put("username", username) })
    /** An exact username or friend code. The server never lists people, so this is how someone is found. */
    suspend fun lookup(query: String): LookupResult = get("/api/users/lookup?q=" + java.net.URLEncoder.encode(query, "UTF-8"))
    suspend fun friendCode(): FriendCode = get("/api/friend-code")
    suspend fun newFriendCode(): FriendCode = post("/api/friend-code")
    suspend fun blocks(): BlocksResponse = get("/api/blocks")
    suspend fun block(userId: String) { send("POST", "/api/blocks", buildJsonObject { put("userId", userId) }) }
    suspend fun unblock(userId: String) { send("DELETE", "/api/blocks/$userId") }
    suspend fun changeUsername(username: String, password: String): User =
        post<UserResponse>("/api/auth/username", buildJsonObject { put("username", username); put("password", password) }).user
    suspend fun changePassword(current: String, next: String) {
        send("POST", "/api/auth/change-password", buildJsonObject { put("current", current); put("next", next) })
    }
    suspend fun archiveRoom(roomId: String, archived: Boolean): Room =
        post<RoomResponse>("/api/rooms/$roomId/archive", buildJsonObject { put("archived", archived) }).room
    suspend fun acceptContact(id: String) = send("POST", "/api/contacts/$id/accept", buildJsonObject {})
    suspend fun removeContact(id: String) = send("DELETE", "/api/contacts/$id")
    suspend fun openDm(userId: String): Room = post<RoomResponse>("/api/users/$userId/dm").room

    // ------------------------------------------------------------------ rooms
    suspend fun rooms(): List<Room> = get<RoomsResponse>("/api/rooms").rooms

    suspend fun createRoom(name: String, memberIds: List<String>, topic: String = ""): Room =
        post<RoomResponse>(
            "/api/rooms",
            buildJsonObject {
                put("name", name)
                put("topic", topic)
                put("encrypted", false)
                put("memberIds", kotlinx.serialization.json.JsonArray(memberIds.map { JsonPrimitive(it) }))
            },
        ).room

    suspend fun leaveRoom(id: String) = send("POST", "/api/rooms/$id/leave", buildJsonObject {})
    /** Delete a chat for me only (server 1.3.3): it leaves my list and its history up to now is gone for me. */
    suspend fun deleteChat(id: String) = send("POST", "/api/rooms/$id/delete", buildJsonObject {})

    suspend fun addMembers(roomId: String, userIds: List<String>): AddMembersResponse =
        post("/api/rooms/$roomId/members", buildJsonObject { put("userIds", kotlinx.serialization.json.JsonArray(userIds.map { JsonPrimitive(it) })) })

    suspend fun removeMember(roomId: String, userId: String): Room =
        HearthJson.decodeFromString<RoomResponse>(execute(Request.Builder().url(url("/api/rooms/$roomId/members/$userId")).delete().build())).room

    /** Mute push and sound for this chat until [until], or unmute with null. */
    suspend fun setMuted(roomId: String, until: Long?): Room =
        post<RoomResponse>("/api/rooms/$roomId/mute", buildJsonObject { put("until", if (until == null) JsonNull else JsonPrimitive(until)) }).room

    /** Choose how much of this chat reaches me: all, mentions, none. */
    suspend fun setNotifyLevel(roomId: String, level: String): Room =
        post<RoomResponse>("/api/rooms/$roomId/notify", buildJsonObject { put("level", level) }).room

    /** Hand a group to another member; only its maker may. */
    suspend fun setOwner(roomId: String, userId: String): Room =
        post<RoomResponse>("/api/rooms/$roomId/owner", buildJsonObject { put("userId", userId) }).room

    suspend fun renameRoom(id: String, name: String? = null, topic: String? = null): Room =
        HearthJson.decodeFromString<RoomResponse>(
            execute(
                Request.Builder().url(url("/api/rooms/$id")).patch(
                    json(buildJsonObject {
                        name?.let { put("name", it) }
                        topic?.let { put("topic", it) }
                    }),
                ).build(),
            ),
        ).room

    // ------------------------------------------------------------------ messages
    suspend fun messages(roomId: String, before: Long? = null, limit: Int? = null): List<Message> =
        get<MessagesResponse>("/api/rooms/$roomId/messages" + listOfNotNull(before?.let { "before=$it" }, limit?.let { "limit=$it" }).joinToString("&").let { if (it.isEmpty()) "" else "?$it" }).messages

    /** The page `before` or `after` a time, or the one `around` a message. Servers before 1.14.0 can only go back.
     *  One more than a page, as the message it is read from comes along again. */
    suspend fun messagePage(roomId: String, at: String): MessagesResponse = get("/api/rooms/$roomId/messages?limit=${Held.CHUNK + 1}&$at")

    /** Everything shared in a room, newest first, a page at a time. */
    suspend fun roomMedia(roomId: String, before: Long? = null): List<RoomMediaItem> =
        get<RoomMediaResponse>("/api/rooms/$roomId/media" + (before?.let { "?before=$it" } ?: "")).media

    /**
     * clientId is a random id for this one send. The server stores it with the message and answers a
     * repeat with the message it already has, so OkHttp's retry after a lost reply never posts twice.
     */
    suspend fun sendMessage(roomId: String, body: String, replyTo: String? = null, clientId: String = newClientId()): Message =
        post<MessageResponse>(
            "/api/rooms/$roomId/messages",
            buildJsonObject { put("body", body); put("clientId", clientId); replyTo?.let { put("replyTo", it) } },
        ).message

    suspend fun editMessage(id: String, body: String): Message =
        HearthJson.decodeFromString<MessageResponse>(
            execute(Request.Builder().url(url("/api/messages/$id")).patch(json(buildJsonObject { put("body", body) })).build()),
        ).message

    suspend fun deleteMessage(id: String) = send("DELETE", "/api/messages/$id")
    suspend fun react(id: String, emoji: String): Message =
        post<MessageResponse>("/api/messages/$id/reactions", buildJsonObject { put("emoji", emoji) }).message

    suspend fun pin(id: String) = send("POST", "/api/messages/$id/pin", buildJsonObject {})
    suspend fun pinHistory(roomId: String): PinHistoryResponse = get("/api/rooms/$roomId/pin-history")
    suspend fun closePin(roomId: String, messageId: String) =
        send("POST", "/api/rooms/$roomId/pin-history", buildJsonObject { put("messageId", messageId) })
    suspend fun purgePin(roomId: String, messageId: String) = send("DELETE", "/api/rooms/$roomId/pin-history/$messageId")
    suspend fun purgePins(roomId: String) = send("DELETE", "/api/rooms/$roomId/pin-history")
    suspend fun purgeAllPins() = send("DELETE", "/api/pin-history")
    suspend fun forward(id: String, roomId: String): Message =
        post<MessageResponse>("/api/messages/$id/forward", buildJsonObject { put("roomId", roomId) }).message

    suspend fun markRead(roomId: String) = send("POST", "/api/rooms/$roomId/read", buildJsonObject {})
    suspend fun search(query: String): List<SearchResult> =
        get<SearchResponse>("/api/search?q=" + java.net.URLEncoder.encode(query, "UTF-8")).results

    suspend fun preview(url: String): LinkPreview? =
        post<PreviewResponse>("/api/preview", buildJsonObject { put("url", url) }).preview

    suspend fun upload(roomId: String, bytes: ByteArray, filename: String, mime: String, caption: String = "", envelope: String? = null, onProgress: ((Long, Long) -> Unit)? = null): Message {
        if (bytes.size > PIECES_FROM) PieceSource(bytes).use { uploadPieces(roomId, it, filename, mime, caption, envelope, onProgress) }?.let { return it }
        val form = MultipartBody.Builder().setType(MultipartBody.FORM)
        form.addFormDataPart("clientId", newClientId())
        if (caption.isNotBlank()) form.addFormDataPart("body", caption)
        if (envelope != null) { form.addFormDataPart("encrypted", "1"); form.addFormDataPart("envelope", envelope) }
        val fileBody = bytes.toRequestBody(mime.toMediaType())
        form.addFormDataPart("file", filename, if (onProgress == null) fileBody else CountingBody(fileBody, onProgress))
        val request = Request.Builder().url(url("/api/rooms/$roomId/attachments")).post(form.build()).build()
        // Uploads can be big and slow: no short read/write timeouts, a three minute limit for the whole call.
        val call = client.newBuilder().callTimeout(3, TimeUnit.MINUTES).readTimeout(2, TimeUnit.MINUTES).writeTimeout(2, TimeUnit.MINUTES).build().newCall(request)
        val started = System.currentTimeMillis()
        android.util.Log.i("Upload", "start ${bytes.size} bytes to $roomId")
        call.await().use { res ->
            android.util.Log.i("Upload", "answered ${res.code} after ${System.currentTimeMillis() - started} ms")
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) throw ApiException(res.code, runCatching { HearthJson.parseToJsonElement(text).jsonObject["error"]?.jsonPrimitive?.contentOrNull }.getOrNull() ?: "The upload failed.")
            return HearthJson.decodeFromString<MessageResponse>(text).message
        }
    }

    /**
     * Sends a big file in pieces: whatever stands in front of the server limits one request (Cloudflare: 100 MB), not a file, and a connection
     * that drops costs one piece. Null: this server is too old to take them.
     */
    suspend fun uploadPieces(
        roomId: String, source: PieceSource, filename: String, mime: String, caption: String = "", envelope: String? = null, onProgress: ((Long, Long) -> Unit)? = null,
    ): Message? {
        val opened = try {
            post<UploadOpened>("/api/rooms/$roomId/uploads", buildJsonObject {
                put("filename", filename); put("mime", mime); put("size", source.size); put("body", caption); put("clientId", newClientId())
                if (envelope != null) { put("encrypted", true); put("envelope", envelope) }
            })
        } catch (e: ApiException) {
            if (e.status == 404) return null
            throw e
        }
        try {
            return sendPieces("/api/uploads/${opened.id}", source, opened.chunk.coerceIn(64 * 1024, 32 * 1024 * 1024), onProgress)
        } catch (e: Throwable) {
            withContext(kotlinx.coroutines.NonCancellable) { runCatching { send("DELETE", "/api/uploads/${opened.id}") } }
            throw e
        }
    }

    private suspend fun sendPieces(path: String, source: PieceSource, chunk: Int, onProgress: ((Long, Long) -> Unit)?): Message {
        val slow = client.newBuilder().callTimeout(5, TimeUnit.MINUTES).readTimeout(2, TimeUnit.MINUTES).writeTimeout(2, TimeUnit.MINUTES).build()
        val total = source.size
        var at = 0L
        var tries = 0
        while (true) {
            try {
                if (at >= total) return post<MessageResponse>("$path/finish").message
                val piece = withContext(Dispatchers.IO) {
                    try { source.piece(at, chunk) } catch (e: IOException) { throw ApiException(-1, "Could not read that file.") }
                }
                val from = at
                val body = piece.toRequestBody("application/octet-stream".toMediaType())
                val counted = if (onProgress == null) body else CountingBody(body) { sent, _ -> onProgress(from + sent, total) }
                val next = HearthJson.decodeFromString<UploadAt>(execute(Request.Builder().url(url("$path?offset=$at")).put(counted).build(), slow)).received
                if (next <= at || next > total) throw ApiException(-1, "The upload failed.")
                at = next
                tries = 0
            } catch (e: ApiException) {
                val passing = e.status == 0 || e.status >= 500 && e.status != 507 || e.status == 408 || e.status == 409 || e.status == 429
                if (!passing || tries >= UPLOAD_TRIES) throw e
                android.util.Log.i("Upload", "a piece at $at of $total did not arrive (${e.status})")
                kotlinx.coroutines.delay(minOf(retryStep shl minOf(tries, 4), 15 * retryStep))
                tries++
                // What did get there, when the server can say so.
                try { at = get<UploadAt>(path).received.coerceIn(0, total) } catch (e: ApiException) { if (e.status == 404) throw e }
            }
        }
    }

    /** The first wait after a lost piece, in milliseconds; it doubles from there. Shorter in tests. */
    internal var retryStep = 1000L

    // ------------------------------------------------------------------ stickers kept on the server
    /** The whole sticker picker for this account: installed packs, favourites, recents and its own stickers. */
    suspend fun stickersMe(): StickerState = get("/api/stickers/me")
    suspend fun stickerPacks(): List<StickerPack> = get<StickerPacksResponse>("/api/stickers/packs").packs
    suspend fun stickerPack(id: String): StickerPack = get<StickerPackResponse>("/api/stickers/packs/${enc(id)}").pack
    suspend fun installStickerPack(id: String, on: Boolean) = send(if (on) "PUT" else "DELETE", "/api/stickers/me/packs/${enc(id)}")
    suspend fun orderStickerPacks(ids: List<String>) = send("PUT", "/api/stickers/me/order", buildJsonObject { put("packs", kotlinx.serialization.json.JsonArray(ids.map { kotlinx.serialization.json.JsonPrimitive(it) })) })
    suspend fun favouriteSticker(id: String, on: Boolean) = send(if (on) "PUT" else "DELETE", "/api/stickers/me/favourites/${enc(id)}")
    suspend fun stickerUsed(id: String) = send("POST", "/api/stickers/me/recents/${enc(id)}")
    suspend fun signalPack(id: String, key: String, title: String, on: Boolean) =
        if (on) send("PUT", "/api/stickers/me/signal/${enc(id)}", buildJsonObject { put("key", key); put("title", title) })
        else send("DELETE", "/api/stickers/me/signal/${enc(id)}")
    suspend fun signalFavourite(packId: String, key: String, stickerId: Int, emoji: String, on: Boolean) =
        if (on) send("PUT", "/api/stickers/me/signal/${enc(packId)}/favourites/$stickerId", buildJsonObject { put("key", key); put("emoji", emoji) })
        else send("DELETE", "/api/stickers/me/signal/${enc(packId)}/favourites/$stickerId")
    suspend fun deleteMySticker(id: String) = send("DELETE", "/api/stickers/me/mine/${enc(id)}")
    suspend fun sendSticker(roomId: String, stickerId: String, replyTo: String? = null): Message =
        post<MessageResponse>("/api/rooms/${enc(roomId)}/stickers", buildJsonObject { put("stickerId", stickerId); if (replyTo != null) put("replyTo", replyTo) }).message

    /** Keeps a picture as one of this account's own stickers (favourited at once). */
    suspend fun uploadMySticker(bytes: ByteArray, mime: String, emoji: String = ""): Sticker {
        val form = MultipartBody.Builder().setType(MultipartBody.FORM)
        if (emoji.isNotBlank()) form.addFormDataPart("emoji", emoji)
        form.addFormDataPart("file", "sticker", bytes.toRequestBody(mime.toMediaType()))
        val text = execute(Request.Builder().url(url("/api/stickers/me/mine")).post(form.build()).build())
        return HearthJson.decodeFromString<MyStickerResponse>(text).sticker
    }

    /** A sticker's picture, for chats the server cannot write into (encrypted ones). */
    suspend fun stickerBytes(sticker: Sticker): ByteArray {
        val res = client.newCall(Request.Builder().url(url(sticker.url)).get().build()).await()
        return withContext(Dispatchers.IO) {
            res.use {
                if (!it.isSuccessful) throw ApiException(it.code, "Could not fetch that sticker.")
                it.body?.bytes() ?: ByteArray(0)
            }
        }
    }

    /** GIFs or stickers ([kind] "gif" or "sticker") found by the server; a blank [query] gives what is popular. */
    suspend fun gifStatus(): GifStatus = get("/api/gifs/status")

    suspend fun gifs(kind: String, query: String, page: Int = 1): GifPage =
        if (query.isBlank()) get("/api/gifs/trending?kind=$kind&page=$page") else get("/api/gifs/search?kind=$kind&page=$page&q=${enc(query.trim())}")

    private fun enc(s: String) = java.net.URLEncoder.encode(s, "UTF-8").replace("+", "%20")

    /**
     * Counts the bytes actually written to the socket, so a progress bar follows the transfer
     * instead of a timer. The count is the file's bytes, not the multipart envelope's.
     */
    private class CountingBody(private val inner: RequestBody, private val onProgress: (Long, Long) -> Unit) : RequestBody() {
        override fun contentType() = inner.contentType()
        override fun contentLength(): Long = inner.contentLength()
        // The buffering helper here is deprecated in the okio this project pins, and the
        // module treats deprecation as an error; the call is the supported path at that
        // version, so the warning is suppressed at this one site rather than the module.
        @Suppress("DEPRECATION")
        override fun writeTo(sink: BufferedSink) {
            val total = inner.contentLength()
            val counting = object : ForwardingSink(sink) {
                var sent = 0L
                override fun write(source: Buffer, byteCount: Long) {
                    // Okio hands a byte-array body to the sink in one call, so counting per
                    // call reports once, at the end, and the bar never moves. Handing the
                    // socket at most 64 KiB at a time forces a report per chunk, which is
                    // what "the bar follows the transfer" actually needs.
                    var left = byteCount
                    while (left > 0L) {
                        val n = if (left > 64L * 1024L) 64L * 1024L else left
                        super.write(source, n)
                        sent += n
                        onProgress(sent, total)
                        left -= n
                    }
                }
            }
            val buffered = counting.buffer()
            inner.writeTo(buffered)
            buffered.flush()
        }
    }

    /** An attachment straight into a file, for the ones too big to hold in memory. */
    suspend fun downloadAttachmentTo(id: String, file: java.io.File, onProgress: ((Long, Long) -> Unit)? = null) {
        val res = client.newCall(Request.Builder().url(url("/api/attachments/$id")).build()).await()
        withContext(Dispatchers.IO) {
            res.use {
                val body = it.body
                if (!it.isSuccessful || body == null) throw ApiException(it.code, "Could not download that file.")
                val total = body.contentLength()
                file.outputStream().use { out ->
                    val buffer = ByteArray(64 * 1024)
                    val from = body.byteStream()
                    var done = 0L
                    while (true) {
                        kotlinx.coroutines.currentCoroutineContext().ensureActive()
                        val n = from.read(buffer)
                        if (n < 0) break
                        out.write(buffer, 0, n)
                        done += n
                        onProgress?.invoke(done, if (total > 0L) total else 0L)
                    }
                }
            }
        }
    }

    suspend fun downloadAttachment(id: String, onProgress: ((Long, Long) -> Unit)? = null): ByteArray {
        val call = client.newCall(Request.Builder().url(url("/api/attachments/$id")).build())
        val res = call.await()
        // A file is more than what is buffered with the headers: reading it must not happen on the main thread.
        return withContext(Dispatchers.IO) {
            res.use {
                if (!it.isSuccessful) throw ApiException(it.code, "Could not download that file.")
                val body = it.body ?: return@withContext ByteArray(0)
                if (onProgress == null) return@withContext body.bytes()
                // Count what is read off the socket, with the length the server declared;
                // no length means zero, and the caller shows a count instead of a bar.
                val total = body.contentLength()
                val source = body.source()
                val buffer = Buffer()
                var done = 0L
                while (true) {
                    val read = source.read(buffer, 64L * 1024L)
                    if (read == -1L) break
                    done += read
                    onProgress(done, if (total > 0L) total else 0L)
                }
                buffer.readByteArray()
            }
        }
    }

    // ------------------------------------------------------------------ encryption
    suspend fun e2eeRegister(deviceId: String, publicKey: String): DeviceRegistration =
        post("/api/e2ee/device", buildJsonObject { put("deviceId", deviceId); put("publicKey", publicKey) })

    suspend fun e2eeDevices(): List<DeviceDto> = get<DevicesResponse>("/api/e2ee/devices").devices

    /** The group keys the server holds for one of this person's own devices (it refuses anyone else's). */
    suspend fun e2eeWraps(deviceId: String): List<WrapDto> =
        get<WrapsResponse>("/api/e2ee/wraps?deviceId=" + java.net.URLEncoder.encode(deviceId, "UTF-8")).wraps

    suspend fun e2eeWrap(sender: String, recipient: String, keyId: String, wrapped: WrapDto) {
        send(
            "POST", "/api/e2ee/wrap",
            buildJsonObject {
                put("senderDevice", sender); put("recipientDevice", recipient); put("keyId", keyId)
                put("wrapped", buildJsonObject { put("eph", wrapped.eph); put("n", wrapped.n); put("ct", wrapped.ct) })
            },
        )
    }

    // ------------------------------------------------------------------ calls
    suspend fun callToken(roomId: String, device: String, publicKey: String): CallToken =
        post("/api/rooms/$roomId/call/token", buildJsonObject { put("device", device); put("callKeys", 1); put("keyDevice", device); put("publicKey", publicKey) })

    /** Everyone a call's key is wrapped to. */
    suspend fun callDevices(roomId: String): List<CallDevice> = get<CallDevices>("/api/rooms/$roomId/call/devices").devices

    suspend fun callKey(roomId: String, device: String): CallKeyNow =
        get("/api/rooms/$roomId/call/key?keyDevice=" + java.net.URLEncoder.encode(device, "UTF-8"))

    /** Offers a key for the call, or more wraps of the one it has. The answer is the key that counts. */
    suspend fun callKeyClaim(roomId: String, device: String, keyId: String, wraps: List<Pair<String, WrapDto>>): CallKeyNow =
        post(
            "/api/rooms/$roomId/call/key",
            buildJsonObject {
                put("keyDevice", device); put("keyId", keyId)
                put("wraps", kotlinx.serialization.json.JsonArray(wraps.map { (to, w) -> buildJsonObject { put("device", to); put("eph", w.eph); put("n", w.n); put("ct", w.ct) } }))
            },
        )

    // ------------------------------------------------------------------ invites
    suspend fun createInvite(): String =
        HearthJson.parseToJsonElement(execute(Request.Builder().url(url("/api/invites")).post(json(buildJsonObject {})).build()))
            .jsonObject["code"]!!.jsonPrimitive.content

    // ------------------------------------------------------------------ notifications (native receiver)
    suspend fun registerNotificationDevice(deviceId: String?, label: String): NativeDevice =
        post("/api/native/notifications/register", buildJsonObject { deviceId?.takeIf { it.isNotBlank() }?.let { put("deviceId", it) }; put("label", label) })

    /** Long poll; the server answers within 25 s. Uses the receiver's own bearer token, not the session. */
    suspend fun notificationEvents(token: String, after: Long): NativeEvents {
        val request = Request.Builder().url(url("/api/native/notifications/events?after=$after&wait=25"))
            .header("Authorization", "Bearer $token").get().build()
        val call = client.newBuilder().callTimeout(40, TimeUnit.SECONDS).readTimeout(40, TimeUnit.SECONDS).build().newCall(request)
        call.await().use { res ->
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) throw ApiException(res.code, "notifications ${res.code}")
            return HearthJson.decodeFromString(text)
        }
    }

    suspend fun ackNotifications(token: String, cursor: Long) {
        val request = Request.Builder().url(url("/api/native/notifications/ack"))
            .header("Authorization", "Bearer $token").post(json(buildJsonObject { put("cursor", cursor) })).build()
        client.newCall(request).await().use { /* nothing to read */ }
    }

    suspend fun revokeNotificationDevice(token: String) {
        val request = Request.Builder().url(url("/api/native/notifications/device"))
            .header("Authorization", "Bearer $token").delete("{}".toRequestBody(JSON_TYPE)).build()
        runCatching { client.newCall(request).await().use { } }
    }
}

/** A random id for one send (see Api.sendMessage). */
fun newClientId(): String {
    val b = ByteArray(16)
    java.security.SecureRandom().nextBytes(b)
    return b.joinToString("") { "%02x".format(it) }
}
