package org.hearth.messenger.ui.chat

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertEquals
import org.junit.Test

/** What an attachment is shown as: the cases shared with the desktop and web apps, docs/attachments/cases.json. */
class MediaKindTest {
    @Test fun sorted() {
        for (c in Json.parseToJsonElement(File("../../docs/attachments/cases.json").readText()).jsonArray.map { it.jsonObject }) {
            val (name, mime, kind) = listOf("name", "mime", "kind").map { c[it]!!.jsonPrimitive.content }
            assertEquals("$name ($mime)", kind, MediaKind.of(name, mime, c["size"]!!.jsonPrimitive.long).name.lowercase())
        }
    }
}
