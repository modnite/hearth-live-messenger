package org.hearth.messenger.data

/**
 * Message formatting: *bold* or **bold** (stars like WhatsApp, che's pick), _italic_, ~struck~, `code`, headings, lists, quotes and named links.
 * The rules are the same as the desktop app's (desktop/hearth-core/src/format.rs); docs/formatting/cases.json is tested against both, so change them together.
 */
object Formatting {
    /** A stretch of words in one style. [link] is http(s) or mailto only. */
    data class Span(
        val text: String = "", val bold: Boolean = false, val italic: Boolean = false, val strike: Boolean = false, val code: Boolean = false, val link: String? = null,
    )

    enum class Kind { Text, Heading, Item, Quote, Code, Rule }

    /** [level]: 1 (largest) to 3 for a heading, 0 to 3 deep for a list line. [gap]: an empty line stood before it. */
    data class Block(val kind: Kind, val spans: List<Span>, val marker: String = "", val level: Int = 0, val gap: Boolean = false) {
        val plain get() = spans.joinToString("") { it.text }
    }

    /** The message in blocks. Text with no block formatting comes back as one block with its line breaks and empty lines untouched. */
    fun parse(raw: String): List<Block> {
        val lines = raw.replace("\r\n", "\n").split('\n')
        if (lines.indices.none { startsBlock(lines, it) }) return listOf(Block(Kind.Text, joinLines(lines)))
        val out = mutableListOf<Block>()
        var gap = false
        var i = 0
        while (i < lines.size) {
            val line = lines[i]
            if (line.isBlank()) { gap = out.isNotEmpty(); i++; continue }
            val g = gap
            gap = false
            val fenced = fence(lines, i)
            val head = heading(line)
            val item = item(line)
            if (fenced != null) {
                out += Block(Kind.Code, listOf(Span(fenced.first, code = true)), gap = g)
                i = fenced.second
            } else if (isRule(line)) {
                out += Block(Kind.Rule, emptyList(), gap = g)
                i++
            } else if (head != null) {
                out += Block(Kind.Heading, inline(head.second), level = head.first, gap = g)
                i++
            } else if (item != null) {
                val body = mutableListOf(item.third)
                i++
                // an indented line under a list line still belongs to it
                while (i < lines.size && lines[i].startsWith("  ") && lines[i].isNotBlank() && !startsBlock(lines, i)) body += lines[i++].trim()
                out += Block(Kind.Item, joinLines(body), item.second, item.first, g)
            } else if (quote(line) != null) {
                val body = mutableListOf<String>()
                while (i < lines.size) { body += quote(lines[i]) ?: break; i++ }
                out += Block(Kind.Quote, joinLines(body), gap = g)
            } else {
                val from = i++
                while (i < lines.size && lines[i].isNotBlank() && !startsBlock(lines, i)) i++
                val spans = joinLines(lines.subList(from, i))
                // "**Merged**" straight above a list is that list's heading
                val next = lines.drop(i).firstOrNull { it.isNotBlank() }
                out += if (i - from == 1 && spans.all { it.bold } && next != null && item(next) != null) Block(Kind.Heading, spans, level = 3, gap = g)
                else Block(Kind.Text, spans, gap = g)
            }
        }
        return out
    }

    /** The words without their symbols, for the chat list, notifications and quoted lines. */
    fun strip(text: String): String = parse(text).filter { it.kind != Kind.Rule }.joinToString("\n") { (if (it.kind == Kind.Item) it.marker + " " else "") + it.plain }

    /** [strip], on one line. */
    fun oneLine(text: String): String = strip(text).replace('\n', ' ')

    private fun startsBlock(lines: List<String>, i: Int): Boolean =
        fence(lines, i) != null || isRule(lines[i]) || heading(lines[i]) != null || item(lines[i]) != null || quote(lines[i]) != null

    /** ``` to ```, with an optional language after the first. Unclosed fences are just text. */
    private fun fence(lines: List<String>, i: Int): Pair<String, Int>? {
        val t = lines[i].trim()
        if (!t.startsWith("```")) return null
        val first = t.substring(3)
        if (first.contains("```")) return null
        val end = (i + 1 until lines.size).firstOrNull { lines[it].trimEnd().endsWith("```") } ?: return null
        val body = mutableListOf<String>()
        val lang = first.length <= 20 && first.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it in "+-#._" }
        if (!lang) body += first
        body += lines.subList(i + 1, end)
        val last = lines[end].trimEnd().trimEnd('`')
        if (last.isNotBlank()) body += last
        return body.joinToString("\n") to end + 1
    }

    private fun isRule(line: String): Boolean = line.trim().let { t -> t.length >= 3 && (t.all { it == '-' } || t.all { it == '*' }) }

    private fun heading(line: String): Pair<Int, String>? {
        val n = line.takeWhile { it == '#' }.length
        if (n !in 1..6 || line.getOrNull(n) != ' ') return null
        val rest = line.substring(n).trim()
        return if (rest.isEmpty()) null else minOf(n, 3) to rest
    }

    private fun item(line: String): Triple<Int, String, String>? {
        val body = line.trimStart()
        val level = (line.take(line.length - body.length).sumOf { (if (it == '\t') 4 else 1).toInt() } / 2).coerceAtMost(3)
        if (body.length > 1 && body[0] in "-*+•" && body[1] == ' ') return body.substring(2).trim().takeIf { it.isNotEmpty() }?.let { Triple(level, "•", it) }
        val n = body.takeWhile { it in '0'..'9' }
        if (n.length !in 1..3 || body.getOrNull(n.length)?.let { it in ".)" } != true || body.getOrNull(n.length + 1) != ' ') return null
        return body.substring(n.length + 2).trim().takeIf { it.isNotEmpty() }?.let { Triple(level, "$n.", it) }
    }

    /** "> " needs its space, so >:( and >.< stay faces. */
    private fun quote(line: String): String? = if (line.startsWith("> ")) line.substring(2).trim().takeIf { it.isNotEmpty() } else null

    private fun joinLines(lines: List<String>): List<Span> {
        val out = mutableListOf<Span>()
        lines.forEachIndexed { i, l ->
            if (i > 0) push(out, Span("\n"))
            inline(l).forEach { push(out, it) }
        }
        return out
    }

    private fun push(out: MutableList<Span>, s: Span) {
        if (s.text.isEmpty()) return
        val l = out.lastOrNull()
        if (l != null && l.copy(text = "") == s.copy(text = "")) out[out.lastIndex] = l.copy(text = l.text + s.text) else out += s
    }

    /** The styles inside one line. */
    private fun inline(line: String): List<Span> = mutableListOf<Span>().also { walk(line, 0, line.length, Span(), it) }

    private fun run(c: String, i: Int, end: Int): Int { var j = i; while (j < end && c[j] == c[i]) j++; return j - i }

    /** The end of a web address that starts at i. */
    private fun address(c: String, i: Int, end: Int): Int? {
        if (i > 0 && c[i - 1].isLetterOrDigit()) return null
        val head = listOf("https://", "http://", "www.").firstOrNull { i + it.length <= end && c.startsWith(it, i, ignoreCase = true) } ?: return null
        var e = i
        while (e < end && !c[e].isWhitespace() && !(c[e] == ']' && e + 1 < end && c[e + 1] == '(')) e++
        while (e > i) {
            val l = c[e - 1]
            val paired = l == ')' && c.indexOf('(', i) in i until e
            val wrapped = l == '_' && i > 0 && c[i - 1] == '_'
            if (paired || !(l in ".,;:!?)]}>'\"*~`" || wrapped)) break
            e--
        }
        return e.takeIf { it > i + head.length }
    }

    private fun target(shown: String) = if (shown.startsWith("www.", ignoreCase = true)) "https://$shown" else shown

    /** The end of a `code` stretch whose ticks start at i: (ticks, where the closing ones start). */
    private fun ticks(c: String, i: Int, end: Int): Pair<Int, Int>? {
        val n = run(c, i, end)
        var j = i + n
        while (j < end) {
            if (c[j] != '`') { j++; continue }
            val m = run(c, j, end)
            if (m == n) return n to j
            j += m
        }
        return null
    }

    /** Where the bracket that opens at i closes. */
    private fun pair(c: String, i: Int, end: Int, open: Char, close: Char): Int? {
        var depth = 0
        for (j in i until end) {
            if (c[j] == open) depth++ else if (c[j] == close) depth--
            if (depth == 0) return j
        }
        return null
    }

    /** [words](address) at i: (where the words end, where the address ends). */
    private fun named(c: String, i: Int, end: Int): Pair<Int, Int>? {
        val close = pair(c, i, end, '[', ']') ?: return null
        if (close == i + 1 || close + 1 >= end || c[close + 1] != '(') return null
        val stop = pair(c, close + 1, end, '(', ')') ?: return null
        val to = c.substring(close + 2, stop).lowercase()
        if (listOf("https://", "http://", "www.", "mailto:").none { to.startsWith(it) && to.length > it.length } || to.any { it.isWhitespace() }) return null
        // words that are themselves an address must be the same one, so a link can't pretend to go elsewhere
        val w = c.substring(i + 1, close).trim().lowercase()
        if ((w.contains("://") || w.startsWith("www.")) && target(w).trimEnd('/') != target(to).trimEnd('/')) return null
        return close to stop
    }

    /** Where the style that opens at i (n of the same symbol) closes: (end of its words, first character after it). */
    private fun closing(c: String, i: Int, n: Int, end: Int): Pair<Int, Int>? {
        val mark = c[i]
        var j = i + n
        while (j < end) {
            if (c[j] == '\\') { j += 2; continue }
            if (c[j] == '`') { j = ticks(c, j, end)?.let { it.second + it.first } ?: (j + run(c, j, end)); continue }
            if (c[j] == '[') { val l = named(c, j, end); if (l != null) { j = l.second + 1; continue } }
            val a = address(c, j, end)
            if (a != null) { j = a; continue }
            if (c[j] != mark) { j++; continue }
            val m = run(c, j, end)
            val ends = !c[j - 1].isWhitespace() && (loose(mark, n) || j + m >= end || !c[j + m].isLetterOrDigit())
            // "__a _b___": the last two close the bold, the one before closes the italic
            if (ends && (m == n || (m == 3 && n < 3))) {
                val words = j + m - n
                return if ((i + n until words).any { c[it].isLetterOrDigit() || c[it].code > 127 }) words to j + m else null
            }
            j += m
        }
        return null
    }

    /** Doubled stars may sit inside a word; everything else must stand at its edges, so 2*3*4 and snake_case stay as typed. */
    private fun loose(mark: Char, n: Int) = mark == '*' && n >= 2

    private fun walk(c: String, from: Int, end: Int, style: Span, out: MutableList<Span>) {
        fun say(t: String) = push(out, style.copy(text = t))
        var i = from
        while (i < end) {
            val x = c[i]
            if (x == '\\' && i + 1 < end && c[i + 1] in "\\*_~`[]#>-") {
                // the shrug keeps its arm: ¯\_(ツ)_/¯
                say(if (i > 0 && c[i - 1] == '¯') c.substring(i, i + 2) else c[i + 1].toString())
                i += 2
                continue
            }
            if (x == '`') {
                val t = ticks(c, i, end)
                if (t == null) { val n = run(c, i, end); say(c.substring(i, i + n)); i += n; continue }
                var words = c.substring(i + t.first, t.second)
                if (words.startsWith(' ') && words.endsWith(' ') && words.isNotBlank()) words = words.substring(1, words.length - 1)
                push(out, style.copy(text = words, code = true))
                i = t.second + t.first
                continue
            }
            if (style.link == null) {
                val l = if (x == '[') named(c, i, end) else null
                if (l != null) {
                    walk(c, i + 1, l.first, style.copy(link = target(c.substring(l.first + 2, l.second))), out)
                    i = l.second + 1
                    continue
                }
                val e = address(c, i, end)
                if (e != null) {
                    val shown = c.substring(i, e)
                    push(out, style.copy(text = shown, link = target(shown)))
                    i = e
                    continue
                }
            }
            if (x in "*_~") {
                val n = run(c, i, end)
                val opens = n <= (if (x == '~') 2 else 3) && i + n < end && !c[i + n].isWhitespace() && (loose(x, n) || i == 0 || !c[i - 1].isLetterOrDigit())
                val to = if (opens) closing(c, i, n, end) else null
                if (to == null) { say(c.substring(i, i + n)); i += n; continue }
                val s = when (x) {
                    '~' -> style.copy(strike = true)
                    '*' -> style.copy(bold = true)
                    else -> style.copy(bold = style.bold || n >= 2, italic = style.italic || n != 2)
                }
                walk(c, i + n, to.first, s, out)
                i = to.second
                continue
            }
            say(x.toString())
            i++
        }
    }

    private val Entities = mapOf(
        "amp" to "&", "lt" to "<", "gt" to ">", "quot" to "\"", "apos" to "'", "nbsp" to " ", "ndash" to "–", "mdash" to "—", "hellip" to "…", "bull" to "•",
        "rsquo" to "’", "lsquo" to "‘", "ldquo" to "“", "rdquo" to "”",
    )
    private val EntityPattern = Regex("&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-zA-Z]{2,8});")

    private fun entities(t: String) = if ('&' !in t) t else EntityPattern.replace(t) { m ->
        val n = m.groupValues[1]
        val code = if (n[0] != '#') null else if (n[1] in "xX") n.substring(2).toIntOrNull(16) else n.substring(1).toIntOrNull()
        if (code != null) (if (Character.isValidCodePoint(code)) String(Character.toChars(code)) else m.value) else Entities[n] ?: m.value
    }

    private fun attribute(tag: String, name: String): String? =
        Regex("\\s$name=(?:\"([^\"]*)\"|'([^']*)'|(\\S+))", RegexOption.IGNORE_CASE).find(tag)?.let { m -> entities(m.groupValues.drop(1).firstOrNull { it.isNotEmpty() } ?: "") }

    /** Copied web text as message text, or null when it carries no formatting worth keeping (the plain copy is used then). */
    fun fromHtml(source: String): String? {
        val a = source.indexOf("<!--StartFragment-->")
        val b = source.indexOf("<!--EndFragment-->")
        val html = if (a in 0 until b) source.substring(a + 20, b) else source
        val out = StringBuilder()
        val lists = mutableListOf<Int?>() // null = bullets, else the next number
        val marks = mutableListOf<Pair<String, String>>() // open tag, what closes it
        var kept = false
        var pre = false
        var skip: String? = null
        var quoted = false
        fun trimEnd() { while (out.endsWith(' ')) out.setLength(out.length - 1) }
        fun line(breaks: Int) {
            trimEnd()
            if (out.isEmpty()) return
            repeat(breaks - out.takeLastWhile { it == '\n' }.length) { out.append('\n') }
        }
        fun fresh() = out.isEmpty() || out.endsWith('\n')
        var i = 0
        while (i < html.length) {
            if (html.startsWith("<!--", i)) { i = html.indexOf("-->", i).let { if (it < 0) html.length else it + 3 }; continue }
            val next = html.getOrNull(i + 1)
            if (html[i] != '<' || next == null || !(next in 'a'..'z' || next in 'A'..'Z' || next == '/' || next == '!')) {
                val e = html.indexOf('<', i + 1).let { if (it < 0) html.length else it }
                val t = entities(html.substring(i, e))
                i = e
                if (skip != null) continue
                if (pre) { out.append(t); continue }
                for (x in t) {
                    val ch = if (x.isWhitespace()) ' ' else x
                    if (ch == ' ' && (fresh() || out.endsWith(' '))) continue
                    if (quoted && fresh()) out.append("> ")
                    out.append(ch)
                }
                continue
            }
            val e = html.indexOf('>', i)
            if (e < 0) break
            val tag = html.substring(i + 1, e)
            i = e + 1
            val shut = tag.startsWith('/')
            val name = tag.trimStart('/').takeWhile { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' }.lowercase()
            if (skip != null) { if (shut && skip == name) skip = null; continue }
            when (name) {
                "style", "script", "head", "title" -> if (!shut) skip = name
                "b", "strong", "i", "em", "s", "del", "strike", "code", "a" -> if (!shut) {
                    var open = ""
                    var close = ""
                    if (!pre) when (name) {
                        // Google Docs wraps everything in <b style="font-weight:normal">
                        "b", "strong" -> if (!tag.contains(Regex("font-weight: ?normal", RegexOption.IGNORE_CASE))) { open = "**"; close = "**" }
                        "i", "em" -> { open = "_"; close = "_" }
                        "code" -> { open = "`"; close = "`" }
                        "a" -> attribute(tag, "href")?.takeIf { h -> listOf("http://", "https://", "mailto:").any { h.startsWith(it, ignoreCase = true) } }?.let {
                            open = "["; close = "](" + it.replace(" ", "%20").replace("(", "%28").replace(")", "%29") + ")"
                        }
                        else -> { open = "~~"; close = "~~" }
                    }
                    if (quoted && open.isNotEmpty() && fresh()) out.append("> ")
                    out.append(open)
                    marks += name to close
                } else {
                    val at = marks.indexOfLast { it.first == name }
                    if (at < 0) continue
                    val close = marks.removeAt(at).second
                    if (close.isEmpty()) continue
                    val open = if (close.startsWith("]")) "[" else close
                    val spaced = out.endsWith(' ')
                    trimEnd()
                    if (out.endsWith(open)) out.setLength(out.length - open.length) // nothing in between
                    else {
                        // an address shown as itself needs no name
                        val from = if (open == "[") out.lastIndexOf("[") else -1
                        if (from >= 0 && out.substring(from + 1).trimEnd('/') == close.substring(2, close.length - 1).trimEnd('/')) out.deleteCharAt(from) else out.append(close)
                        kept = true
                    }
                    if (spaced) out.append(' ')
                }
                "h1", "h2", "h3", "h4", "h5", "h6" -> { line(2); if (!shut) { kept = true; out.append("#".repeat((name[1] - '0').coerceIn(1, 3))).append(' ') } }
                "ul", "ol" -> if (shut) { lists.removeLastOrNull(); line(if (lists.isEmpty()) 2 else 1) } else { line(1); lists += if (name == "ol") attribute(tag, "start")?.toIntOrNull() ?: 1 else null }
                "li" -> {
                    line(1)
                    if (!shut) {
                        kept = true
                        out.append("  ".repeat((lists.size - 1).coerceAtLeast(0)))
                        val n = lists.lastOrNull()
                        if (n != null) { out.append("$n. "); lists[lists.lastIndex] = n + 1 } else out.append("- ")
                    }
                }
                "pre" -> { line(1); out.append("```\n"); pre = !shut; kept = true }
                "blockquote" -> { line(2); quoted = !shut; kept = true }
                "br" -> { trimEnd(); out.append('\n') }
                "hr" -> { line(2); out.append("---\n\n") }
                // a paragraph inside a list line stays on that line
                "p", "div", "section", "article", "tr", "table" -> if (lists.isEmpty()) line(if (name == "p") 2 else 1)
                "td", "th" -> if (shut) out.append(' ')
            }
        }
        return if (kept) out.trim().toString().ifEmpty { null } else null
    }
}
