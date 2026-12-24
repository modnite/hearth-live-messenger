//! @mentions, ported from Hearth Live Messenger for Android (ui/chat/Mentions.kt and data/Notify.kt): typing @ in a group offers its members, a name after @
//! in a message stands out, and a chat set to "mentions" only notifies when a message names me. Offsets are byte offsets, as
//! Slint's TextInput gives the caret.

/// Someone who can be named in a chat.
#[derive(Clone, Debug, Default)]
pub struct Person {
    pub id: String,
    pub label: String,
    pub username: String,
}

/// Where the @ is in the text, and what has been typed after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Trigger {
    pub start: usize,
    pub query: String,
}

/// A stretch of a message: plain words, or a mention of someone (their id).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    pub person: Option<String>,
}

const QUERY_MAX: usize = 30;

fn is_word(c: Option<char>) -> bool {
    c.map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false)
}

fn opening(c: char) -> bool {
    c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '‘' | '“')
}

fn clamp(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Whether the caret is just after an @ that starts a mention: at the start of the text or after a space or an opening bracket (so
/// anna@example.com never opens the list), with no space typed after it yet.
pub fn trigger(text: &str, caret: usize) -> Option<Trigger> {
    let before = &text[..clamp(text, caret)];
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    if query.chars().count() > QUERY_MAX || query.chars().any(char::is_whitespace) {
        return None;
    }
    if let Some(prev) = before[..at].chars().last() {
        if !opening(prev) {
            return None;
        }
    }
    Some(Trigger { start: at, query: query.to_string() })
}

fn words(name: &str) -> Vec<String> {
    name.to_lowercase().split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-')).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The people that fit what was typed: names that begin with it first, then names with a word that begins with it. Never yourself.
pub fn matches(people: &[Person], query: &str, me: &str, limit: usize) -> Vec<Person> {
    let q = query.to_lowercase();
    let mut hits: Vec<(u8, Person)> = people
        .iter()
        .filter(|p| p.id != me)
        .filter_map(|p| {
            let name = p.label.to_lowercase();
            let user = p.username.to_lowercase();
            let rank = if q.is_empty() {
                2
            } else if name.starts_with(&q) || user.starts_with(&q) {
                0
            } else if words(&p.label).iter().any(|w| w.starts_with(&q)) || words(&p.username).iter().any(|w| w.starts_with(&q)) {
                1
            } else {
                return None;
            };
            Some((rank, p.clone()))
        })
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.to_lowercase().cmp(&b.1.label.to_lowercase())));
    hits.into_iter().take(limit).map(|h| h.1).collect()
}

/// The text with the typed @query swapped for the chosen name and a space, and where the caret goes after it.
pub fn insert(text: &str, t: &Trigger, caret: usize, person: &Person) -> (String, usize) {
    let put = format!("@{} ", person.label);
    let caret = clamp(text, caret).max(t.start);
    (format!("{}{}{}", &text[..t.start], put, &text[caret..]), t.start + put.len())
}

/// Splits a message into plain pieces and mentions (@Their Name or @theirname), longest names first so "Ann Lee" beats "Ann".
pub fn split(text: &str, people: &[Person]) -> Vec<Piece> {
    if !text.contains('@') || people.is_empty() {
        return vec![Piece { text: text.to_string(), person: None }];
    }
    let mut names: Vec<(String, &Person)> = Vec::new();
    for p in people {
        names.push((p.label.to_lowercase(), p));
        if !p.username.is_empty() && p.username.to_lowercase() != p.label.to_lowercase() {
            names.push((p.username.to_lowercase(), p));
        }
    }
    names.retain(|n| !n.0.is_empty());
    names.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' && (i == 0 || !is_word(Some(chars[i - 1]))) {
            let hit = names.iter().find(|(n, _)| {
                let n: Vec<char> = n.chars().collect();
                let end = i + 1 + n.len();
                end <= chars.len()
                    && chars[i + 1..end].iter().zip(&n).all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
                    && !is_word(chars.get(end).copied())
            });
            if let Some((n, p)) = hit {
                if !plain.is_empty() {
                    out.push(Piece { text: std::mem::take(&mut plain), person: None });
                }
                let len = 1 + n.chars().count();
                out.push(Piece { text: chars[i..i + len].iter().collect(), person: Some(p.id.clone()) });
                i += len;
                continue;
            }
        }
        plain.push(chars[i]);
        i += 1;
    }
    if !plain.is_empty() {
        out.push(Piece { text: plain, person: None });
    }
    out
}

/// Does this text name me: handle or display name, whatever the case, ignoring one-letter names (Hearth Live Messenger for Android's mentionsMe).
pub fn mentions_me(body: &str, username: &str, display: &str) -> bool {
    let text = body.to_lowercase();
    [username, display].iter().map(|n| n.trim()).filter(|n| n.chars().count() > 1).any(|n| text.contains(&n.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Vec<Person> {
        vec![
            Person { id: "1".into(), label: "Ann".into(), username: "ann".into() },
            Person { id: "2".into(), label: "Ann Lee".into(), username: "annlee".into() },
            Person { id: "3".into(), label: "Bryan".into(), username: "xslntx".into() },
        ]
    }

    #[test]
    fn triggers() {
        assert_eq!(trigger("hi @br", 6), Some(Trigger { start: 3, query: "br".into() }));
        assert_eq!(trigger("@", 1), Some(Trigger { start: 0, query: "".into() }));
        assert_eq!(trigger("anna@example", 12), None);
        assert_eq!(trigger("@ann lee", 8), None);
    }

    #[test]
    fn matching_and_insert() {
        let m = matches(&people(), "le", "0", 6);
        assert_eq!(m[0].id, "2");
        let m = matches(&people(), "", "1", 6);
        assert_eq!(m.len(), 2);
        let t = trigger("hey @br", 7).unwrap();
        let (s, c) = insert("hey @br", &t, 7, &people()[2]);
        assert_eq!(s, "hey @Bryan ");
        assert_eq!(c, s.len());
    }

    #[test]
    fn splitting() {
        let p = split("ping @Ann Lee and @xslntx, not a@ann", &people());
        let named: Vec<_> = p.iter().filter_map(|x| x.person.clone().map(|id| (x.text.clone(), id))).collect();
        assert_eq!(named, vec![("@Ann Lee".to_string(), "2".to_string()), ("@xslntx".to_string(), "3".to_string())]);
        assert!(mentions_me("hey Bryan", "xslntx", "Bryan"));
        assert!(!mentions_me("hey B", "x", "B"));
    }
}
