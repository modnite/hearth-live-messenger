use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// One person in the call, rebuilt from the room's current state on every change.
#[derive(Clone, Debug, PartialEq)]
pub struct CallParticipant {
    /// LiveKit identity: "userId:deviceId" for Hearth clients.
    pub id: String,
    /// The Hearth user id (the identity before the first ':').
    pub user_id: String,
    pub name: String,
    pub has_video: bool,
    pub mic_on: bool,
    pub speaking: bool,
    /// Silenced for this person only ("Mute for me").
    pub muted_for_me: bool,
    pub is_local: bool,
    /// A shared screen (id = SCREEN + the sharer's identity), not a person.
    pub is_screen: bool,
}

/// What this device is really sending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalMedia {
    pub mic: bool,
    pub cam: bool,
    /// Sharing the screen (or starting to).
    pub screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    Connected,
    Reconnecting,
    Reconnected,
}

#[derive(Clone, Debug)]
pub enum CallEvent {
    /// In the media room; this device's identity, and whether this was a rejoin.
    Joined { identity: String, rejoined: bool },
    /// Out of the call: "left" (we left), "ended", "removed".
    Left { reason: String },
    Participants(Vec<CallParticipant>),
    /// Something the person should know (a device that will not open, a lost connection).
    Failed(String),
    Local(LocalMedia),
    Connection(Connection),
    /// The connection could not be resumed: fetch a fresh token and join again.
    RejoinNeeded(String),
    /// This identity joined from somewhere else.
    Replaced,
    /// Microphones or speakers came or went, or another one is in use.
    Devices(Devices),
    /// A new picture is waiting for this id (CallEngine::LOCAL for the own camera).
    Picture(String),
}

/// A microphone, speaker or camera the person can pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaDevice {
    pub id: String,
    pub name: String,
}

/// The microphones and speakers there are during a call, and the ids of those in use (None = the system's default).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub mics: Vec<MediaDevice>,
    pub speakers: Vec<MediaDevice>,
    pub mic: Option<String>,
    pub speaker: Option<String>,
}

static SERIAL: AtomicU64 = AtomicU64::new(1);

/// One video picture, RGBA, rows top to bottom, no padding.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    /// Increases with every picture, so a viewer can tell a new one from the one it shows.
    pub serial: u64,
    /// When it was made, in microseconds on a clock that only goes forward.
    pub captured_us: i64,
}

/// Microseconds on a clock that only goes forward.
pub fn now_us() -> i64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_micros() as i64 + 1
}

impl Picture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self::captured(width, height, rgba, now_us())
    }

    /// A picture taken at `captured_us`, a moment from `now_us`.
    pub fn captured(width: u32, height: u32, rgba: Vec<u8>, captured_us: i64) -> Self {
        Picture { width, height, rgba: Arc::new(rgba), serial: SERIAL.fetch_add(1, Ordering::Relaxed), captured_us }
    }
}

pub(crate) fn user_of(identity: &str) -> String {
    match identity.find(':') {
        Some(i) if i > 0 => identity[..i].to_string(),
        _ => identity.to_string(),
    }
}
