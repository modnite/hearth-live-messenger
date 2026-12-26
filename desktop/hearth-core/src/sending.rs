//! "Mira is sending a photo...": telling the others in a chat that something is on its way, and the words for it when they do. The Android
//! (Sending.kt) and web apps (sending.ts) do the same.

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use crate::models::Attachment;

/// Said again this often while it lasts.
pub const REPEAT: Duration = Duration::from_secs(5);
/// Without a repeat the notice goes away by itself.
pub const FADES: Duration = Duration::from_secs(15);

pub const RECORDING: &str = "recording";

/// The server's word for a file.
pub fn kind_of(name: &str, mime: &str, size: i64) -> &'static str {
    let a = Attachment { filename: Some(name.into()), mime: Some(mime.into()), size, ..Default::default() };
    let mime = a.real_mime().unwrap_or_default();
    match mime.split('/').next().unwrap_or("") {
        _ if mime == "image/gif" => "gif",
        "image" => "photo",
        "video" => "video",
        "audio" if a.is_voice() => "voice",
        "audio" => "sound",
        _ => "file",
    }
}

/// What someone is doing, after "is". A word this app doesn't know yet is a file.
pub fn doing(what: &str) -> &'static str {
    match what {
        RECORDING => "recording a voice note",
        "voice" => "sending a voice note",
        "photo" => "sending a photo",
        "gif" => "sending a GIF",
        "video" => "sending a video",
        "sound" => "sending a sound file",
        _ => "sending a file",
    }
}

/// What this computer is sending in each chat. The newest thing counts; when it ends, one still going shows again.
#[derive(Default)]
pub(crate) struct Busy {
    rooms: HashMap<String, Vec<(u64, &'static str)>>,
}

impl Busy {
    pub fn start(&mut self, room: &str, id: u64, what: &'static str) {
        self.rooms.entry(room.into()).or_default().push((id, what));
    }

    /// What to say now: None when nothing is left.
    pub fn end(&mut self, room: &str, id: u64) -> Option<&'static str> {
        let left = self.rooms.get_mut(room)?;
        left.retain(|(i, _)| *i != id);
        let now = left.last().map(|x| x.1);
        if now.is_none() {
            self.rooms.remove(room);
        }
        now
    }

    pub fn all(&self) -> Vec<(String, &'static str)> {
        self.rooms.iter().filter_map(|(r, l)| Some((r.clone(), l.last()?.1))).collect()
    }
}

pub(crate) enum Change {
    Start(String, u64, &'static str),
    End(String, u64),
}

/// Shown to the others for as long as this is kept: drop it when the thing is sent, cancelled or failed.
#[must_use]
pub struct SendingNotice {
    pub(crate) room: String,
    pub(crate) id: u64,
    pub(crate) tell: UnboundedSender<Change>,
}

impl Drop for SendingNotice {
    fn drop(&mut self) {
        let _ = self.tell.send(Change::End(std::mem::take(&mut self.room), self.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_kind_of_file() {
        assert_eq!(kind_of("voice-123.wav", "audio/wav", 10), "voice");
        assert_eq!(kind_of("song.flac", "audio/flac", 10), "sound");
        assert_eq!(kind_of("a.png", "image/png", 10), "photo");
        assert_eq!(kind_of("a.gif", "image/gif", 10), "gif");
        assert_eq!(kind_of("a.mov", "", 10), "video");
        assert_eq!(kind_of("a.zip", "application/zip", 10), "file");
    }

    #[test]
    fn the_newest_counts_and_the_older_one_shows_again() {
        let mut b = Busy::default();
        b.start("a", 1, "video");
        b.start("a", 2, "photo");
        assert_eq!(b.all(), [("a".to_string(), "photo")]);
        assert_eq!(b.end("a", 2), Some("video"));
        assert_eq!(b.end("a", 1), None);
        assert!(b.all().is_empty());
        assert_eq!(b.end("a", 1), None);
    }
}
