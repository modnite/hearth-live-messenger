//! Ordered, de-duplicated transcript for one room. Message ids are stable, but the same message arrives from
//! history paging, the live "message" frame and reconnect backfill, so every insert is idempotent. Ordering is
//! (createdAt, id) because server timestamps are millisecond-resolution and can collide.

use crate::models::Message;
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct MessageStore {
    ordered: Vec<Message>,
    by_id: HashMap<String, usize>,
}

/// (createdAt, id) ordering, ordinal on the id. `None` sorts first.
pub fn compare(a: Option<&Message>, b: Option<&Message>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(b)) => a.created_at.cmp(&b.created_at).then_with(|| a.id_str().cmp(b.id_str())),
    }
}

fn cmp(a: &Message, b: &Message) -> Ordering {
    compare(Some(a), Some(b))
}

impl MessageStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn messages(&self) -> &[Message] {
        &self.ordered
    }
    pub fn len(&self) -> usize {
        self.ordered.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ordered.is_empty()
    }
    /// Timestamp of the newest known message, or None when empty.
    pub fn newest_at(&self) -> Option<i64> {
        self.ordered.last().map(|m| m.created_at)
    }
    pub fn oldest_at(&self) -> Option<i64> {
        self.ordered.first().map(|m| m.created_at)
    }
    pub fn newest(&self) -> Option<&Message> {
        self.ordered.last()
    }

    fn reindex(&mut self) {
        self.by_id.clear();
        for (i, m) in self.ordered.iter().enumerate() {
            self.by_id.insert(m.id_str().to_string(), i);
        }
    }

    /// Inserts or refreshes a message. Returns true only when the transcript gained a message, false for an
    /// edit/refresh of something already known (callers use this to avoid double-notifying on backfill).
    pub fn add_or_update(&mut self, message: Message) -> bool {
        let id = match message.id.as_deref() {
            Some(id) if !id.is_empty() => id.to_string(),
            _ => return false,
        };
        if let Some(&index) = self.by_id.get(&id) {
            let moved = cmp(&self.ordered[index], &message) != Ordering::Equal;
            self.ordered[index] = message;
            if moved {
                self.ordered.sort_by(cmp);
                self.reindex();
            }
            return false;
        }
        let at = match self.ordered.binary_search_by(|m| cmp(m, &message)) {
            Ok(i) => i + 1,
            Err(i) => i,
        };
        self.ordered.insert(at, message);
        self.reindex();
        true
    }

    /// Forgets everything older than this time.
    pub fn remove_before(&mut self, created_at: i64) {
        self.ordered.retain(|m| m.created_at >= created_at);
        self.reindex();
    }

    /// Forgets everything from this time on.
    pub fn keep_before(&mut self, created_at: i64) {
        self.ordered.retain(|m| m.created_at < created_at);
        self.reindex();
    }

    /// Forgets all but the newest `n`. Returns whether anything went.
    pub fn keep_newest(&mut self, n: usize) -> bool {
        if self.ordered.len() <= n {
            return false;
        }
        self.ordered.drain(..self.ordered.len() - n);
        self.reindex();
        true
    }

    /// Forgets all but the oldest `n`. Returns whether anything went.
    pub fn keep_oldest(&mut self, n: usize) -> bool {
        if self.ordered.len() <= n {
            return false;
        }
        self.ordered.truncate(n);
        self.reindex();
        true
    }

    pub fn remove(&mut self, message_id: &str) -> bool {
        if message_id.is_empty() {
            return false;
        }
        match self.by_id.remove(message_id) {
            Some(index) => {
                self.ordered.remove(index);
                self.reindex();
                true
            }
            None => false,
        }
    }

    pub fn find(&self, message_id: &str) -> Option<&Message> {
        self.by_id.get(message_id).map(|&i| &self.ordered[i])
    }

    pub fn find_mut(&mut self, message_id: &str) -> Option<&mut Message> {
        match self.by_id.get(message_id) {
            Some(&i) => Some(&mut self.ordered[i]),
            None => None,
        }
    }

    pub fn contains(&self, message_id: &str) -> bool {
        !message_id.is_empty() && self.by_id.contains_key(message_id)
    }

    /// Messages with createdAt greater than the given timestamp, ascending.
    pub fn since(&self, exclusive_created_at: i64) -> Vec<Message> {
        self.ordered.iter().filter(|m| m.created_at > exclusive_created_at).cloned().collect()
    }

    pub fn clear(&mut self) {
        self.ordered.clear();
        self.by_id.clear();
    }

    pub fn replace_all(&mut self, messages: impl IntoIterator<Item = Message>) {
        self.clear();
        for m in messages {
            self.add_or_update(m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, at: i64, body: Option<&str>) -> Message {
        Message { id: Some(id.into()), room_id: Some("r1".into()), created_at: at, body: Some(body.unwrap_or(id).into()), ..Default::default() }
    }
    fn ids(s: &MessageStore) -> Vec<&str> {
        s.messages().iter().map(|m| m.id_str()).collect()
    }

    #[test]
    fn add_out_of_order_keeps_chronological_order() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("c", 3000, None));
        s.add_or_update(msg("a", 1000, None));
        s.add_or_update(msg("b", 2000, None));
        assert_eq!(ids(&s), ["a", "b", "c"]);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn same_timestamp_orders_by_id_deterministically() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("b", 500, None));
        s.add_or_update(msg("a", 500, None));
        s.add_or_update(msg("c", 500, None));
        assert_eq!(ids(&s), ["a", "b", "c"]);
    }

    #[test]
    fn duplicate_id_is_refreshed_not_duplicated() {
        let mut s = MessageStore::new();
        assert!(s.add_or_update(msg("a", 1000, Some("first"))));
        assert!(!s.add_or_update(msg("a", 1000, Some("edited"))));
        assert_eq!(s.len(), 1);
        assert_eq!(s.find("a").unwrap().body.as_deref(), Some("edited"));
    }

    #[test]
    fn updated_timestamp_resorts_message() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("a", 1000, None));
        s.add_or_update(msg("b", 2000, None));
        s.add_or_update(msg("a", 3000, None));
        assert_eq!(ids(&s), ["b", "a"]);
        assert_eq!(s.find("a").unwrap().created_at, 3000);
    }

    #[test]
    fn remove_deletes_by_id_and_returns_whether_it_existed() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("a", 1000, None));
        s.add_or_update(msg("b", 2000, None));
        assert!(s.remove("a"));
        assert!(!s.remove("a"));
        assert_eq!(s.len(), 1);
        assert!(s.find("a").is_none());
        assert_eq!(ids(&s), ["b"]);
    }

    #[test]
    fn null_or_empty_ids_are_ignored() {
        let mut s = MessageStore::new();
        assert!(!s.add_or_update(Message { id: None, created_at: 1, ..Default::default() }));
        assert!(!s.add_or_update(Message { id: Some(String::new()), created_at: 1, ..Default::default() }));
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn newest_and_oldest_reflect_order() {
        let mut s = MessageStore::new();
        assert!(s.newest_at().is_none());
        assert!(s.oldest_at().is_none());
        assert!(s.newest().is_none());
        s.add_or_update(msg("b", 2000, None));
        s.add_or_update(msg("a", 1000, None));
        assert_eq!(s.newest_at(), Some(2000));
        assert_eq!(s.oldest_at(), Some(1000));
        assert_eq!(s.newest().unwrap().id_str(), "b");
    }

    #[test]
    fn since_is_exclusive_at_the_boundary() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("a", 1000, None));
        s.add_or_update(msg("b", 2000, None));
        s.add_or_update(msg("c", 3000, None));
        let after: Vec<String> = s.since(2000).into_iter().map(|m| m.id.unwrap()).collect();
        assert_eq!(after, ["c"]);
    }

    #[test]
    fn replace_all_resets_and_reorders() {
        let mut s = MessageStore::new();
        s.add_or_update(msg("old", 1, None));
        s.replace_all(vec![msg("b", 20, None), msg("a", 10, None)]);
        assert_eq!(ids(&s), ["a", "b"]);
        assert!(s.find("old").is_none());
    }

    #[test]
    fn compare_null_safe_and_time_first() {
        assert_eq!(compare(None, None), Ordering::Equal);
        assert_eq!(compare(None, Some(&msg("a", 1, None))), Ordering::Less);
        assert_eq!(compare(Some(&msg("a", 1, None)), None), Ordering::Greater);
        assert_eq!(compare(Some(&msg("z", 1, None)), Some(&msg("a", 2, None))), Ordering::Less);
        assert_eq!(compare(Some(&msg("z", 2, None)), Some(&msg("z", 2, None))), Ordering::Equal);
    }
}
