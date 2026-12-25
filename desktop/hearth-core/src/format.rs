//! Message formatting: *bold* or **bold** (stars like WhatsApp, che's pick), _italic_, ~struck~, `code`, headings, lists, quotes and named links. The rules are the same as
//! Hearth Live Messenger for Android's (Formatting.kt); docs/formatting/cases.json is tested against both, so change them together.

/// A stretch of words in one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Where it goes when clicked: http(s) or mailto only.
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    /// 1 (largest) to 3
    Heading(u8),
    /// A list line; the marker is "•" or its number
    Item,
    Quote,
    Code,
    Rule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    pub marker: String,
    /// How deep a list line sits, 0 to 3
    pub level: u8,
    /// An empty line stood before this block
    pub gap: bool,
    pub spans: Vec<Span>,
}

impl Block {
    pub fn plain(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// The message in blocks. Text with no block formatting comes back as one block with its line breaks and empty lines untouched.
pub fn parse(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    if !(0..lines.len()).any(|i| starts_block(&lines, i)) {
        return vec![Block { kind: Kind::Text, marker: String::new(), level: 0, gap: false, spans: join_lines(&lines) }];
    }
    let mut out: Vec<Block> = vec![];
    let mut gap = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            gap = !out.is_empty();
            i += 1;
            continue;
        }
        let mut block = Block { kind: Kind::Text, marker: String::new(), level: 0, gap, spans: vec![] };
        gap = false;
        if let Some((code, next)) = fence(&lines, i) {
            block.kind = Kind::Code;
            block.spans = vec![Span { text: code, code: true, ..Default::default() }];
            i = next;
        } else if is_rule(line) {
            block.kind = Kind::Rule;
            i += 1;
        } else if let Some((level, rest)) = heading(line) {
            block.kind = Kind::Heading(level);
            block.spans = inline(rest);
            i += 1;
        } else if let Some((level, marker, rest)) = item(line) {
            block.kind = Kind::Item;
            block.marker = marker;
            block.level = level;
            let mut body = vec![rest];
            i += 1;
            // an indented line under a list line still belongs to it
            while i < lines.len() && lines[i].starts_with("  ") && !lines[i].trim().is_empty() && !starts_block(&lines, i) {
                body.push(lines[i].trim());
                i += 1;
            }
            block.spans = join_lines(&body);
        } else if quote(line).is_some() {
            block.kind = Kind::Quote;
            let mut body = vec![];
            while let Some(q) = lines.get(i).and_then(|l| quote(l)) {
                body.push(q);
                i += 1;
            }
            block.spans = join_lines(&body);
        } else {
            let from = i;
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() && !starts_block(&lines, i) {
                i += 1;
            }
            block.spans = join_lines(&lines[from..i]);
            // "**Merged**" straight above a list is that list's heading
            let next = lines[i..].iter().find(|l| !l.trim().is_empty());
            if i - from == 1 && block.spans.iter().all(|s| s.bold) && next.is_some_and(|l| item(l).is_some()) {
                block.kind = Kind::Heading(3);
            }
        }
        out.push(block);
    }
    out
}

/// Whether anything in the message is drawn differently from plain text.
pub fn is_plain(blocks: &[Block]) -> bool {
    blocks.iter().all(|b| b.kind == Kind::Text && b.spans.iter().all(|s| !(s.bold || s.italic || s.strike || s.code || s.link.is_some())))
}

/// The words without their symbols, for the chat list, notifications and quoted lines.
pub fn strip(text: &str) -> String {
    let mut out = String::new();
    for b in parse(text) {
        if b.kind == Kind::Rule {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        if b.kind == Kind::Item {
            out.push_str(&b.marker);
            out.push(' ');
        }
        out.push_str(&b.plain());
    }
    out
}

/// `strip`, on one line.
pub fn one_line(text: &str) -> String {
    strip(text).replace('\n', " ")
}

fn starts_block(lines: &[&str], i: usize) -> bool {
    let l = lines[i];
    fence(lines, i).is_some() || is_rule(l) || heading(l).is_some() || item(l).is_some() || quote(l).is_some()
}

/// ``` to ```, with an optional language after the first. Unclosed fences are just text.
fn fence(lines: &[&str], i: usize) -> Option<(String, usize)> {
    let first = lines[i].trim().strip_prefix("```")?;
    if first.contains("```") {
        return None;
    }
    let end = (i + 1..lines.len()).find(|&j| lines[j].trim_end().ends_with("```"))?;
    let mut body: Vec<&str> = vec![];
    let lang = first.len() <= 20 && first.chars().all(|c| c.is_ascii_alphanumeric() || "+-#._".contains(c));
    if !lang {
        body.push(first);
    }
    body.extend(&lines[i + 1..end]);
    let last = lines[end].trim_end().trim_end_matches('`');
    if !last.trim().is_empty() {
        body.push(last);
    }
    Some((body.join("\n"), end + 1))
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*'))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let n = line.chars().take_while(|c| *c == '#').count();
    let rest = line[n..].strip_prefix(' ')?.trim();
    ((1..=6).contains(&n) && !rest.is_empty()).then(|| (n.min(3) as u8, rest))
}

fn item(line: &str) -> Option<(u8, String, &str)> {
    let body = line.trim_start();
    let indent: usize = line[..line.len() - body.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let level = (indent / 2).min(3) as u8;
    for m in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = body.strip_prefix(m) {
            let rest = rest.trim();
            return (!rest.is_empty()).then(|| (level, "•".to_string(), rest));
        }
    }
    let n = body.chars().take_while(|c| c.is_ascii_digit()).count();
    if !(1..=3).contains(&n) {
        return None;
    }
    let rest = body[n..].strip_prefix(". ").or_else(|| body[n..].strip_prefix(") "))?.trim();
    (!rest.is_empty()).then(|| (level, format!("{}.", &body[..n]), rest))
}

/// "> " needs its space, so >:( and >.< stay faces.
fn quote(line: &str) -> Option<&str> {
    line.strip_prefix("> ").map(str::trim).filter(|r| !r.is_empty())
}

fn join_lines(lines: &[&str]) -> Vec<Span> {
    let mut out: Vec<Span> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            push(&mut out, Span { text: "\n".into(), ..Default::default() });
        }
        for s in inline(l) {
            push(&mut out, s);
        }
    }
    out
}

fn push(out: &mut Vec<Span>, s: Span) {
    if s.text.is_empty() {
        return;
    }
    if let Some(l) = out.last_mut() {
        if l.bold == s.bold && l.italic == s.italic && l.strike == s.strike && l.code == s.code && l.link == s.link {
            l.text.push_str(&s.text);
            return;
        }
    }
    out.push(s);
}

/// The styles inside one line.
pub fn inline(line: &str) -> Vec<Span> {
    let c: Vec<char> = line.chars().collect();
    let mut out = vec![];
    walk(&c, 0, c.len(), &Span::default(), &mut out);
    out
}

fn text_of(c: &[char]) -> String {
    c.iter().collect()
}

fn run(c: &[char], i: usize, end: usize) -> usize {
    c[i..end].iter().take_while(|x| **x == c[i]).count()
}

/// The end of a web address that starts at i.
fn address(c: &[char], i: usize, end: usize) -> Option<usize> {
    if i > 0 && c[i - 1].is_alphanumeric() {
        return None;
    }
    let starts = |p: &str| p.chars().enumerate().all(|(k, x)| i + k < end && c[i + k].to_ascii_lowercase() == x);
    let head = ["https://", "http://", "www."].into_iter().find(|p| starts(p))?.len();
    let mut e = i;
    while e < end && !c[e].is_whitespace() && !(c[e] == ']' && e + 1 < end && c[e + 1] == '(') {
        e += 1;
    }
    while e > i {
        let l = c[e - 1];
        let paired = l == ')' && c[i..e].contains(&'(');
        let wrapped = l == '_' && i > 0 && c[i - 1] == '_';
        if paired || !(".,;:!?)]}>'\"*~`".contains(l) || wrapped) {
            break;
        }
        e -= 1;
    }
    (e > i + head).then_some(e)
}

fn target(shown: &str) -> String {
    if shown.to_lowercase().starts_with("www.") { format!("https://{shown}") } else { shown.to_string() }
}

/// The end of a `code` stretch whose ticks start at i: (ticks, where the closing ones start).
fn ticks(c: &[char], i: usize, end: usize) -> Option<(usize, usize)> {
    let n = run(c, i, end);
    let mut j = i + n;
    while j < end {
        if c[j] == '`' {
            let m = run(c, j, end);
            if m == n {
                return Some((n, j));
            }
            j += m;
        } else {
            j += 1;
        }
    }
    None
}

/// [words](address) at i: (where the words end, where the address ends).
fn named(c: &[char], i: usize, end: usize) -> Option<(usize, usize)> {
    let mut depth = 0;
    let close = (i..end).find(|&j| {
        match c[j] {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        depth == 0
    })?;
    if close == i + 1 || close + 1 >= end || c[close + 1] != '(' {
        return None;
    }
    let mut depth = 0;
    let stop = (close + 1..end).find(|&j| {
        match c[j] {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth == 0
    })?;
    let to = text_of(&c[close + 2..stop]);
    let low = to.to_lowercase();
    let known = ["https://", "http://", "www.", "mailto:"].iter().any(|p| low.starts_with(p) && low.len() > p.len());
    if !known || to.contains(char::is_whitespace) {
        return None;
    }
    // words that are themselves an address must be the same one, so a link can't pretend to go elsewhere
    let words = text_of(&c[i + 1..close]);
    let w = words.trim().to_lowercase();
    if (w.contains("://") || w.starts_with("www.")) && target(&w).trim_end_matches('/') != target(&low).trim_end_matches('/') {
        return None;
    }
    Some((close, stop))
}

/// Where the style that opens at i (n of the same symbol) closes: (end of its words, first character after it).
fn closing(c: &[char], i: usize, n: usize, end: usize) -> Option<(usize, usize)> {
    let mark = c[i];
    let mut j = i + n;
    while j < end {
        match c[j] {
            '\\' => { j += 2; continue; }
            '`' => { if let Some((t, e)) = ticks(c, j, end) { j = e + t; } else { j += run(c, j, end); } continue; }
            '[' => { if let Some((_, e)) = named(c, j, end) { j = e + 1; continue; } }
            _ => {}
        }
        if let Some(e) = address(c, j, end) { j = e; continue; }
        if c[j] != mark { j += 1; continue; }
        let m = run(c, j, end);
        let ends = !c[j - 1].is_whitespace() && (loose(mark, n) || j + m >= end || !c[j + m].is_alphanumeric());
        // "__a _b___": the last two close the bold, the one before closes the italic
        if ends && (m == n || (m == 3 && n < 3)) {
            let words = j + m - n;
            let real = c[i + n..words].iter().any(|x| x.is_alphanumeric() || !x.is_ascii());
            return real.then_some((words, j + m));
        }
        j += m;
    }
    None
}

/// Doubled stars may sit inside a word; everything else must stand at its edges, so 2*3*4 and snake_case stay as typed.
fn loose(mark: char, n: usize) -> bool {
    mark == '*' && n >= 2
}

fn walk(c: &[char], from: usize, end: usize, style: &Span, out: &mut Vec<Span>) {
    let say = |out: &mut Vec<Span>, t: String| push(out, Span { text: t, ..style.clone() });
    let mut i = from;
    while i < end {
        let x = c[i];
        if x == '\\' && i + 1 < end && "\\*_~`[]#>-".contains(c[i + 1]) {
            // the shrug keeps its arm: ¯\_(ツ)_/¯
            let arm = i > 0 && c[i - 1] == '¯';
            say(out, if arm { text_of(&c[i..i + 2]) } else { c[i + 1].to_string() });
            i += 2;
            continue;
        }
        if x == '`' {
            if let Some((n, e)) = ticks(c, i, end) {
                let mut t = text_of(&c[i + n..e]);
                if t.starts_with(' ') && t.ends_with(' ') && !t.trim().is_empty() {
                    t = t[1..t.len() - 1].to_string();
                }
                push(out, Span { text: t, code: true, ..style.clone() });
                i = e + n;
                continue;
            }
            let n = run(c, i, end);
            say(out, text_of(&c[i..i + n]));
            i += n;
            continue;
        }
        if style.link.is_none() {
            if x == '[' {
                if let Some((words, stop)) = named(c, i, end) {
                    let to = target(&text_of(&c[words + 2..stop]));
                    walk(c, i + 1, words, &Span { link: Some(to), ..style.clone() }, out);
                    i = stop + 1;
                    continue;
                }
            }
            if let Some(e) = address(c, i, end) {
                let shown = text_of(&c[i..e]);
                push(out, Span { link: Some(target(&shown)), text: shown, ..style.clone() });
                i = e;
                continue;
            }
        }
        if "*_~".contains(x) {
            let n = run(c, i, end);
            let max = if x == '~' { 2 } else { 3 };
            let opens = n <= max && i + n < end && !c[i + n].is_whitespace() && (loose(x, n) || i == 0 || !c[i - 1].is_alphanumeric());
            if opens {
                if let Some((words, next)) = closing(c, i, n, end) {
                    let mut s = style.clone();
                    if x == '~' {
                        s.strike = true;
                    } else if x == '*' {
                        s.bold = true;
                    } else {
                        s.bold |= n >= 2;
                        s.italic |= n != 2;
                    }
                    walk(c, i + n, words, &s, out);
                    i = next;
                    continue;
                }
            }
            say(out, text_of(&c[i..i + n]));
            i += n;
            continue;
        }
        say(out, x.to_string());
        i += 1;
    }
}

/// Copied web text as message text, or `None` when it carries no formatting worth keeping (the plain copy is used then).
pub fn from_html(html: &str) -> Option<String> {
    let html = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if a < b => &html[a + 20..b],
        _ => html,
    };
    let mut out = String::new();
    let mut lists: Vec<Option<usize>> = vec![]; // None = bullets, Some(n) = next number
    let mut marks: Vec<(String, String)> = vec![]; // open tag, what closes it
    let mut kept = false;
    let mut pre = false;
    let mut skip: Option<String> = None;
    let mut quoted = false;
    let mut rest = html;
    fn line(out: &mut String, breaks: usize) {
        while out.ends_with(' ') {
            out.pop();
        }
        if out.is_empty() {
            return;
        }
        let have = out.chars().rev().take_while(|c| *c == '\n').count();
        for _ in have..breaks {
            out.push('\n');
        }
    }
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map(|e| &r[e + 3..]).unwrap_or("");
            continue;
        }
        let tag_ahead = rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        if !tag_ahead {
            // from the second letter on (a lone '<' is text); the first can be several bytes long, such as a space that does not break
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let e = rest[first..].find('<').map_or(rest.len(), |e| e + first);
            let t = entities(&rest[..e]);
            rest = &rest[e..];
            if skip.is_some() {
                continue;
            }
            if pre {
                out.push_str(&t);
                continue;
            }
            for ch in t.chars() {
                let ch = if ch.is_whitespace() { ' ' } else { ch };
                if ch == ' ' && (out.is_empty() || out.ends_with([' ', '\n'])) {
                    continue;
                }
                if quoted && (out.is_empty() || out.ends_with('\n')) {
                    out.push_str("> ");
                }
                out.push(ch);
            }
            continue;
        }
        let Some(e) = rest.find('>') else { break };
        let tag = &rest[1..e];
        rest = &rest[e + 1..];
        let shut = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        if let Some(s) = &skip {
            if shut && *s == name {
                skip = None;
            }
            continue;
        }
        match name.as_str() {
            "style" | "script" | "head" | "title" if !shut => skip = Some(name),
            "b" | "strong" | "i" | "em" | "s" | "del" | "strike" | "code" | "a" if !shut => {
                let low = tag.to_lowercase();
                let (open, close) = match name.as_str() {
                    // Google Docs wraps everything in <b style="font-weight:normal">
                    "b" | "strong" if low.contains("font-weight:normal") || low.contains("font-weight: normal") => ("", String::new()),
                    _ if pre => ("", String::new()),
                    "b" | "strong" => ("**", "**".into()),
                    "i" | "em" => ("_", "_".into()),
                    "code" => ("`", "`".into()),
                    "a" => match attribute(tag, "href").filter(|h| ["http://", "https://", "mailto:"].iter().any(|p| h.to_lowercase().starts_with(p))) {
                        Some(h) => ("[", format!("]({})", h.replace(' ', "%20").replace('(', "%28").replace(')', "%29"))),
                        None => ("", String::new()),
                    },
                    _ => ("~~", "~~".into()),
                };
                if quoted && !open.is_empty() && (out.is_empty() || out.ends_with('\n')) {
                    out.push_str("> ");
                }
                out.push_str(open);
                marks.push((name, close));
            }
            "b" | "strong" | "i" | "em" | "s" | "del" | "strike" | "code" | "a" => {
                if let Some(at) = marks.iter().rposition(|m| m.0 == name) {
                    let (_, close) = marks.remove(at);
                    if close.is_empty() {
                        continue;
                    }
                    let open = if close.starts_with(']') { "[" } else { &close };
                    let spaced = out.ends_with(' ');
                    out.truncate(out.trim_end_matches(' ').len());
                    if out.ends_with(open) {
                        // nothing in between
                        out.truncate(out.len() - open.len());
                    } else {
                        // an address shown as itself needs no name
                        let bare = close.strip_prefix("](").and_then(|u| u.strip_suffix(')')).and_then(|u| {
                            let from = out.rfind('[')?;
                            (out[from + 1..].trim_end_matches('/') == u.trim_end_matches('/')).then_some(from)
                        });
                        match bare {
                            Some(from) => { out.remove(from); }
                            None => out.push_str(&close),
                        }
                        kept = true;
                    }
                    if spaced {
                        out.push(' ');
                    }
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                line(&mut out, 2);
                if !shut {
                    kept = true;
                    out.push_str(["# ", "## ", "### "][(name.as_bytes()[1] - b'1').min(2) as usize]);
                }
            }
            "ul" | "ol" => {
                if shut {
                    lists.pop();
                    line(&mut out, if lists.is_empty() { 2 } else { 1 });
                } else {
                    line(&mut out, 1);
                    let from = attribute(tag, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
                    lists.push((name == "ol").then_some(from));
                }
            }
            "li" => {
                line(&mut out, 1);
                if !shut {
                    kept = true;
                    out.push_str(&"  ".repeat(lists.len().saturating_sub(1)));
                    match lists.last_mut() {
                        Some(Some(n)) => { out.push_str(&format!("{n}. ")); *n += 1; }
                        _ => out.push_str("- "),
                    }
                }
            }
            "pre" => {
                line(&mut out, 1);
                out.push_str("```");
                out.push('\n');
                pre = !shut;
                kept = true;
            }
            "blockquote" => {
                line(&mut out, 2);
                quoted = !shut;
                kept = true;
            }
            "br" => { while out.ends_with(' ') { out.pop(); } out.push('\n'); }
            "hr" => { line(&mut out, 2); out.push_str("---\n\n"); }
            // a paragraph inside a list line stays on that line
            "p" | "div" | "section" | "article" | "tr" | "table" if lists.is_empty() => line(&mut out, if name == "p" { 2 } else { 1 }),
            "td" | "th" if shut => out.push(' '),
            _ => {}
        }
    }
    kept.then(|| out.trim().to_string()).filter(|t| !t.is_empty())
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let at = low.find(&format!(" {name}="))? + name.len() + 2;
    let v = &tag[at..];
    let q = v.chars().next()?;
    let v = if q == '"' || q == '\'' { v[1..].split(q).next()? } else { v.split(char::is_whitespace).next()? };
    Some(entities(v))
}

fn entities(t: &str) -> String {
    if !t.contains('&') {
        return t.to_string();
    }
    let mut out = String::new();
    let mut rest = t;
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let known = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let name = &rest[1..e];
            let ch = match name {
                "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'', "nbsp" => ' ',
                "ndash" => '–', "mdash" => '—', "hellip" => '…', "bull" => '•', "rsquo" => '’', "lsquo" => '‘', "ldquo" => '“', "rdquo" => '”',
                _ => {
                    let n = name.strip_prefix('#')?;
                    let v = match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok()?, None => n.parse().ok()? };
                    char::from_u32(v)?
                }
            };
            Some((ch, e))
        });
        match known {
            Some((ch, e)) => { out.push(ch); rest = &rest[e + 1..]; }
            None => { out.push('&'); rest = &rest[1..]; }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line a person can read in cases.json; Formatting.kt writes the same.
    fn dump(blocks: &[Block]) -> String {
        blocks.iter().map(|b| {
            let head = match b.kind {
                Kind::Text => "p".into(),
                Kind::Heading(n) => format!("h{n}"),
                Kind::Item => format!("li{}{}", b.level, b.marker),
                Kind::Quote => "q".into(),
                Kind::Code => "pre".into(),
                Kind::Rule => "hr".to_string(),
            };
            let words: String = b.spans.iter().map(|s| {
                let mut f = String::new();
                for (on, k) in [(s.bold, 'b'), (s.italic, 'i'), (s.strike, 's'), (s.code, 'c')] { if on { f.push(k); } }
                match &s.link {
                    Some(l) => format!("{{{f}:{}->{l}}}", s.text),
                    None if f.is_empty() => s.text.clone(),
                    None => format!("{{{f}:{}}}", s.text),
                }
            }).collect();
            format!("{}{head}|{words}", if b.gap { "+" } else { "" })
        }).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn shared_cases() {
        let all: serde_json::Value = serde_json::from_str(include_str!("../../../docs/formatting/cases.json")).unwrap();
        let mut bad = vec![];
        for (group, f) in [("parse", (|t: &str| dump(&parse(t))) as fn(&str) -> String), ("strip", |t| strip(t)), ("html", |t| from_html(t).unwrap_or("(plain)".into()))] {
            for case in all[group].as_array().unwrap() {
                let (t, want) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
                let got = f(t);
                if got != want { bad.push(format!("{group}: {t:?}\n  want {want:?}\n  got  {got:?}")); }
            }
        }
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    }

    /// Whatever is pasted or received, nothing here may panic: pieces of markup and long letters in every order.
    #[test]
    fn any_text_is_survived() {
        const BITS: [&str; 40] = [
            "\u{a0}", "é", "“", "😀", "İ", "\u{2028}", "a", " ", "\n", "\r\n", "\t", "<", ">", "&", ";", "&nbsp;", "&#160;", "&é;", "<br>", "<p>", "</p>",
            "<b>", "</b>", "<a href=\"https://é.com/ü\">", "<a href=é>", "<a href=", "</a>", "<li>", "<ul>", "</ul>", "<pre>", "<!--", "-->", "**", "_", "`", "[", "](", ")", "1. ",
        ];
        let mut seed = 7u64;
        for _ in 0..60_000 {
            let mut t = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                t.push_str(BITS[(seed >> 33) as usize % BITS.len()]);
            }
            let ran = std::panic::catch_unwind(|| {
                from_html(&t);
                parse(&t);
                strip(&t);
            });
            assert!(ran.is_ok(), "panicked on {t:?}");
        }
    }
}
