//! Which messages are news on this computer, and which notification stands for which message. A message is announced once: as it
//! arrives, or after a reconnect when it came while this computer was away. A chat's notification goes away once that chat was
//! read on any device, or the message in it was deleted.
use hearth_core::models::Room;
use std::collections::HashMap;

/// After a long time away, this many chats get a notification; the others show their count in the list.
const MOST: usize = 4;

/// When a message was sent, and its id.
type Mark = (i64, String);

#[derive(Default)]
pub struct News {
    /// The newest message known in each chat. `None` until the first list of chats, which is not news.
    seen: Option<HashMap<String, Mark>>,
    /// The message in each chat's notification.
    up: HashMap<String, Mark>,
}

impl News {
    /// A message arrived. False when it was announced before.
    pub fn arrived(&mut self, room: &str, id: &str, at: i64) -> bool {
        let Some(seen) = &mut self.seen else { return true };
        match seen.get(room) {
            Some((t, known)) if at < *t || (at == *t && known == id) => false,
            _ => {
                seen.insert(room.to_string(), (at, id.to_string()));
                true
            }
        }
    }

    /// The list of chats came from the server again. Gives the chats with an unread message that never arrived here, newest first.
    pub fn listed(&mut self, rooms: &[Room], me: &str) -> Vec<Room> {
        let first = self.seen.is_none();
        self.seen.get_or_insert_with(HashMap::new);
        let mut missed: Vec<(i64, Room)> = vec![];
        for r in rooms {
            let Some(m) = r.last_message.as_deref() else { continue };
            let fresh = self.arrived(r.id_str(), m.id.as_deref().unwrap_or(""), m.created_at);
            if fresh && !first && r.unread > 0 && m.user_id.as_deref() != Some(me) && !m.is_system_text() && m.deleted_at.is_none() {
                missed.push((m.created_at, r.clone()));
            }
        }
        missed.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        missed.into_iter().take(MOST).map(|(_, r)| r).collect()
    }

    pub fn shown(&mut self, room: &str, id: &str, at: i64) {
        self.up.insert(room.to_string(), (at, id.to_string()));
    }

    /// I read this chat, up to `at`. True when its notification should go.
    pub fn read(&mut self, room: &str, at: i64) -> bool {
        self.gone(room, |m| m.0 <= at)
    }

    pub fn deleted(&mut self, room: &str, id: &str) -> bool {
        self.gone(room, |m| m.1 == id)
    }

    fn gone(&mut self, room: &str, over: impl Fn(&Mark) -> bool) -> bool {
        let over = self.up.get(room).is_some_and(over);
        if over {
            self.up.remove(room);
        }
        over
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_core::models::{HearthUser, Message};

    fn room(id: &str, msg: &str, from: &str, at: i64, unread: i32) -> Room {
        let m = Message { id: Some(msg.into()), user_id: Some(from.into()), created_at: at, body: Some("hi".into()), user: Some(HearthUser::default()), ..Default::default() };
        Room { id: Some(id.into()), unread, last_message: Some(Box::new(m)), ..Default::default() }
    }

    fn ids(r: Vec<Room>) -> Vec<String> {
        r.iter().map(|r| r.id_str().to_string()).collect()
    }

    #[test]
    fn missed_messages_are_announced_once() {
        let mut n = News::default();
        assert!(n.listed(&[room("a", "1", "bob", 10, 3)], "me").is_empty(), "what waits at sign-in is not news");
        assert!(n.arrived("a", "2", 20));
        assert!(n.listed(&[room("a", "2", "bob", 20, 4)], "me").is_empty(), "it arrived live");
        assert_eq!(ids(n.listed(&[room("a", "3", "bob", 30, 5), room("b", "9", "bob", 40, 1)], "me")), ["b", "a"]);
        assert!(!n.arrived("a", "3", 30), "the live copy comes after the list");
        assert!(n.listed(&[room("a", "3", "bob", 30, 5)], "me").is_empty());
        assert!(n.listed(&[room("a", "4", "bob", 50, 0)], "me").is_empty(), "read elsewhere");
        assert!(n.listed(&[room("a", "5", "me", 60, 1)], "me").is_empty(), "sent from the phone");
        let many: Vec<Room> = (0..9).map(|i| room(&format!("r{i}"), "1", "bob", 100 + i, 1)).collect();
        assert_eq!(ids(n.listed(&many, "me")), ["r8", "r7", "r6", "r5"]);
    }

    #[test]
    fn a_notification_goes_when_its_message_was_read_or_deleted() {
        let mut n = News::default();
        n.shown("a", "2", 20);
        assert!(!n.read("a", 19), "an older read mark leaves the newer message");
        assert!(!n.deleted("a", "1"));
        assert!(n.read("a", 20));
        assert!(!n.read("a", 21), "only once");
        n.shown("a", "3", 30);
        assert!(n.deleted("a", "3"));
    }
}
