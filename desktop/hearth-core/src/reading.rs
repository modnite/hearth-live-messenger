//! What is held of a chat while someone reads it. Two stretches at most, each without holes:
//!
//! * the newest messages, a [`MessageStore`] the live events and the catch-up write to, and
//! * the stretch on screen, when the reader has scrolled so far up that it no longer touches the newest ones.
//!
//! Neither grows past [`KEEP`]: what is added at one end pushes out what is furthest away at the other.

use crate::message_store::MessageStore;
use crate::models::Message;
use std::collections::HashMap;

/// How many messages are fetched at a time, and how many stay of a chat that is closed.
pub const CHUNK: usize = 50;
/// The most that is held of one stretch.
pub const KEEP: usize = 200;

/// Where a page is read from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageAt<'a> {
    Before(i64),
    After(i64),
    Around(&'a str),
}

/// One page of a chat, oldest first. Servers before 1.14.0 don't say what lies on either side, and can only read backwards.
#[derive(Debug, Clone, Default)]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub older: Option<bool>,
    pub newer: Option<bool>,
}

#[derive(Debug, Default)]
struct Stretch {
    store: MessageStore,
    /// It goes back to the first message of the chat.
    from_start: bool,
}

/// The stretches of every chat.
#[derive(Debug, Default)]
pub struct Reading {
    newest: HashMap<String, Stretch>,
    past: HashMap<String, Stretch>,
}

impl Reading {
    /// The newest messages of a chat, where live ones are added.
    pub fn newest(&mut self, room: &str) -> &mut MessageStore {
        &mut self.newest.entry(room.to_string()).or_default().store
    }

    /// The messages on screen.
    pub fn shown(&self, room: &str) -> &[Message] {
        self.past.get(room).or_else(|| self.newest.get(room)).map(|s| s.store.messages()).unwrap_or_default()
    }

    /// The reader is further back than the newest messages held.
    pub fn in_past(&self, room: &str) -> bool {
        self.past.contains_key(room)
    }

    /// What is on screen goes back to the first message of the chat.
    pub fn from_start(&self, room: &str) -> bool {
        self.past.get(room).or_else(|| self.newest.get(room)).is_some_and(|s| s.from_start)
    }

    pub fn forget(&mut self, room: &str) {
        self.newest.remove(room);
        self.past.remove(room);
    }

    /// Changes a message wherever it is held. Returns it, or None when it is not held.
    pub fn change(&mut self, room: &str, id: &str, f: impl Fn(&mut Message)) -> Option<Message> {
        let mut changed = None;
        for s in [self.newest.get_mut(room), self.past.get_mut(room)].into_iter().flatten() {
            if let Some(m) = s.store.find_mut(id) {
                f(m);
                changed = Some(m.clone());
            }
        }
        changed
    }

    /// Back to the newest messages.
    pub fn to_newest(&mut self, room: &str) {
        self.past.remove(room);
    }

    /// The chat went off the screen: only the newest few stay, so it opens at once the next time.
    pub fn closed(&mut self, room: &str) {
        self.past.remove(room);
        self.trim(room, CHUNK);
    }

    /// Lets go of the oldest of the newest messages.
    pub fn trim(&mut self, room: &str, keep: usize) {
        if let Some(s) = self.newest.get_mut(room) {
            if s.store.keep_newest(keep) {
                s.from_start = false;
            }
        }
    }

    /// The newest messages no longer join up with the ones held (too much was missed). Whoever is reading the old ones goes on doing so.
    pub fn broke_off(&mut self, room: &str, first_of_new: i64, on_screen: bool) {
        let s = self.newest.entry(room.to_string()).or_default();
        if on_screen && !self.past.contains_key(room) && s.store.oldest_at().is_some_and(|at| at < first_of_new) {
            let mut old = Stretch { store: s.store.clone(), from_start: s.from_start };
            old.store.keep_before(first_of_new);
            self.past.insert(room.to_string(), old);
        }
        s.store.remove_before(first_of_new);
        s.from_start = false;
    }

    /// A page from before the oldest message on screen.
    pub fn add_older(&mut self, room: &str, page: Vec<Message>, more: bool) {
        let in_past = self.past.contains_key(room);
        let s = if in_past { self.past.get_mut(room) } else { self.newest.get_mut(room) };
        let Some(s) = s else { return };
        for m in page {
            if !s.store.contains(m.id_str()) {
                s.store.add_or_update(m);
            }
        }
        s.from_start = !more;
        if s.store.len() <= KEEP {
            return;
        }
        if !in_past {
            // the reader leaves the newest messages behind
            let past = Stretch { store: s.store.clone(), from_start: s.from_start };
            self.past.insert(room.to_string(), past);
            self.trim(room, CHUNK);
        }
        if let Some(p) = self.past.get_mut(room) {
            p.store.keep_oldest(KEEP);
        }
    }

    /// A page from after the newest message on screen, while that is in the past.
    pub fn add_newer(&mut self, room: &str, page: Vec<Message>, more: bool) {
        let Some(p) = self.past.get_mut(room) else { return };
        for m in page {
            if !p.store.contains(m.id_str()) {
                p.store.add_or_update(m);
            }
        }
        self.join(room, more);
        if let Some(p) = self.past.get_mut(room) {
            if p.store.keep_newest(KEEP) {
                p.from_start = false;
            }
        }
    }

    /// The stretch around one message, to show it.
    pub fn go_to(&mut self, room: &str, page: Vec<Message>, older: bool, newer: bool) {
        let mut store = MessageStore::new();
        store.replace_all(page);
        self.past.insert(room.to_string(), Stretch { store, from_start: !older });
        self.join(room, newer);
    }

    /// Makes one stretch of the two when they touch.
    fn join(&mut self, room: &str, more: bool) {
        let Some(p) = self.past.get(room) else { return };
        let n = self.newest.entry(room.to_string()).or_default();
        let touch = matches!((p.store.newest_at(), n.store.oldest_at()), (Some(a), Some(b)) if a >= b);
        if more && !touch {
            return;
        }
        let Some(p) = self.past.remove(room) else { return };
        if p.store.oldest_at() < n.store.oldest_at() || n.store.is_empty() {
            n.from_start = p.from_start;
        }
        for m in p.store.messages() {
            if !n.store.contains(m.id_str()) {
                n.store.add_or_update(m.clone());
            }
        }
        self.trim(room, KEEP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(r: std::ops::RangeInclusive<i64>) -> Vec<Message> {
        r.map(|i| Message { id: Some(format!("m{i}")), created_at: i, ..Default::default() }).collect()
    }
    fn span(r: &Reading) -> (i64, i64, usize) {
        let m = r.shown("r");
        (m[0].created_at, m[m.len() - 1].created_at, m.len())
    }

    #[test]
    fn scrolling_up_lets_go_of_the_newest_and_back_down_of_the_oldest() {
        let mut r = Reading::default();
        r.newest("r").replace_all(some(951..=1000));
        let mut top = 951;
        while top > 1 {
            r.add_older("r", some(top - 50..=top - 1), top > 51);
            top -= 50;
            assert!(r.shown("r").len() <= KEEP);
            assert_eq!(span(&r).0, top);
        }
        assert!(r.from_start("r") && r.in_past("r"));
        assert_eq!(span(&r), (1, 200, 200));
        // a message that comes meanwhile does not show up in the middle of the past
        r.newest("r").replace_all(some(951..=1001));
        assert_eq!(span(&r), (1, 200, 200));
        let mut end = 200;
        while r.in_past("r") {
            r.add_newer("r", some(end + 1..=end + 50), true);
            end += 50;
            assert!(r.shown("r").len() <= KEEP);
            assert!(r.shown("r").windows(2).all(|w| w[1].created_at == w[0].created_at + 1), "no holes");
        }
        assert_eq!(span(&r), (802, 1001, 200));
        assert!(!r.from_start("r"));
    }

    #[test]
    fn a_short_chat_stays_whole() {
        let mut r = Reading::default();
        r.newest("r").replace_all(some(51..=100));
        r.add_older("r", some(1..=50), false);
        assert!(r.from_start("r") && !r.in_past("r"));
        assert_eq!(span(&r), (1, 100, 100));
        r.closed("r");
        assert_eq!(span(&r), (51, 100, 50));
        assert!(!r.from_start("r"));
    }

    #[test]
    fn going_to_a_message() {
        let mut r = Reading::default();
        r.newest("r").replace_all(some(951..=1000));
        r.go_to("r", some(1..=40), false, true);
        assert!(r.in_past("r") && r.from_start("r"));
        // near the end the two become one
        r.go_to("r", some(930..=979), true, true);
        assert!(!r.in_past("r"));
        assert_eq!(span(&r), (930, 1000, 71));
    }

    #[test]
    fn too_much_missed_keeps_the_reader_in_place() {
        let mut r = Reading::default();
        r.newest("r").replace_all(some(1..=100));
        r.newest("r").add_or_update(some(900..=900).remove(0));
        r.broke_off("r", 851, true);
        assert_eq!(span(&r), (1, 100, 100));
        assert!(r.in_past("r"));
        r.to_newest("r");
        assert_eq!(span(&r), (900, 900, 1));
    }

    #[test]
    fn a_change_reaches_both_stretches() {
        let mut r = Reading::default();
        r.newest("r").replace_all(some(90..=100));
        r.go_to("r", some(1..=10), false, true);
        assert!(r.change("r", "m5", |m| m.deleted_at = Some(1)).is_some());
        assert!(r.shown("r")[4].deleted_at.is_some());
        assert!(r.change("r", "m95", |m| m.deleted_at = Some(1)).is_some());
        assert!(r.change("r", "m50", |m| m.deleted_at = Some(1)).is_none());
    }
}
