package org.hearth.messenger

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.hearth.messenger.data.Formatting
import org.hearth.messenger.data.Formatting.Kind
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/** The cases shared with the desktop app: docs/formatting/cases.json. */
class FormattingTest {
    private fun dump(blocks: List<Formatting.Block>) = blocks.joinToString("\n") { b ->
        val head = when (b.kind) { Kind.Text -> "p"; Kind.Heading -> "h${b.level}"; Kind.Item -> "li${b.level}${b.marker}"; Kind.Quote -> "q"; Kind.Code -> "pre"; Kind.Rule -> "hr" }
        (if (b.gap) "+" else "") + head + "|" + b.spans.joinToString("") { s ->
            val f = (if (s.bold) "b" else "") + (if (s.italic) "i" else "") + (if (s.strike) "s" else "") + (if (s.code) "c" else "")
            if (s.link != null) "{$f:${s.text}->${s.link}}" else if (f.isEmpty()) s.text else "{$f:${s.text}}"
        }
    }

    @Test fun sharedCases() {
        val all = Json.parseToJsonElement(File("../../docs/formatting/cases.json").readText()).jsonObject
        val how = mapOf<String, (String) -> String>("parse" to { dump(Formatting.parse(it)) }, "strip" to Formatting::strip, "html" to { Formatting.fromHtml(it) ?: "(plain)" })
        for ((group, f) in how) for (case in all[group]!!.jsonArray) {
            val (text, want) = case.jsonArray.map { it.jsonPrimitive.content }
            assertEquals("$group: $text", want, f(text))
        }
    }
}
