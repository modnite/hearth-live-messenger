//! Hearth's sounds, the same set and rules as Hearth Live Messenger for Android (notify/SoundPlayer.kt, Notifier.kt,
//! HeadsetRinger.kt):
//! - in a chat: a message arriving, one sent, someone starting to type (once, not again until they paused for 10 s);
//!   silent while you are in a call ("Sounds in chats" switch)
//! - the nudge: the classic sound, fetched once from your own server (/assets/sounds/nudge.mp3)
//!   and kept; every nudge is heard at once (at most 3 over each other), a flood only every 600 ms
//! - a call you were in ending
//! - the notification chime with a message notification, and the ringtone (looping) while a call
//!   rings here ("Notification sound and ringtone" switch)
//!
//! Playback runs on its own thread, because rodio's output stream must stay on the thread that
//! opened it.
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    In,
    Out,
    Typing,
    CallEnd,
    Notify,
}

const IN: &[u8] = include_bytes!("../res/sounds/chat_in.wav");
const OUT: &[u8] = include_bytes!("../res/sounds/chat_out.wav");
const TYPING: &[u8] = include_bytes!("../res/sounds/chat_typing.wav");
const CALL_END: &[u8] = include_bytes!("../res/sounds/call_end.wav");
const NOTIFY: &[u8] = include_bytes!("../res/sounds/hearth_notify.wav");
const ALARM: &[u8] = include_bytes!("../res/sounds/alarm.wav");
const RING: &[u8] = include_bytes!("../res/sounds/hearth_ring.wav");

enum Cmd {
    Play(Kind),
    Nudge(Arc<[u8]>, Instant),
    Ring(bool),
    Alarm(bool),
}

static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
static IN_CALL: AtomicBool = AtomicBool::new(false);
static FETCHING: AtomicBool = AtomicBool::new(false);
static TIMES: OnceLock<parking_lot::Mutex<Option<Instant>>> = OnceLock::new();

fn tx() -> &'static mpsc::Sender<Cmd> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("hearth-sounds".into()).spawn(move || player(rx));
        tx
    })
}

fn times() -> &'static parking_lot::Mutex<Option<Instant>> {
    TIMES.get_or_init(|| parking_lot::Mutex::new(None))
}

fn player(rx: mpsc::Receiver<Cmd>) {
    use rodio::Source;
    use crate::out::Playing;
    let mut ring: Option<Playing> = None;
    let mut alarm: Option<Playing> = None;
    let mut nudges: Vec<(Playing, Instant)> = Vec::new();
    let mut effects: Vec<Playing> = Vec::new();
    while let Ok(cmd) = rx.recv() {
        effects.retain(|s| !s.empty());
        match cmd {
            Cmd::Play(kind) => {
                let bytes = match kind {
                    Kind::In => IN,
                    Kind::Out => OUT,
                    Kind::Typing => TYPING,
                    Kind::CallEnd => CALL_END,
                    Kind::Notify => NOTIFY,
                };
                if let Some(p) = rodio::Decoder::new(Cursor::new(bytes)).ok().and_then(|d| crate::out::play(d, 0.7, 1.0)) {
                    effects.push(p);
                }
            }
            Cmd::Nudge(bytes, at) => {
                // speakers that were slow to open: what piled up meanwhile would only come late
                if at.elapsed() > Duration::from_millis(250) {
                    continue;
                }
                nudges.retain(|(s, started)| !s.empty() && started.elapsed() < Duration::from_secs(3));
                let p = rodio::Decoder::new(Cursor::new(bytes)).ok().and_then(|d| crate::out::play_beside(d, 1.0, 1.0, nudges.last().map(|(s, _)| s)));
                // the newest is always heard, the oldest makes room for it
                if nudges.len() >= 3 {
                    nudges.remove(0).0.stop();
                }
                if let Some(p) = p {
                    nudges.push((p, Instant::now()));
                }
            }
            Cmd::Alarm(on) => {
                if let Some(s) = alarm.take() {
                    s.stop();
                }
                if on {
                    alarm = rodio::Decoder::new(Cursor::new(ALARM)).ok().and_then(|d| crate::out::play(d.repeat_infinite(), 1.0, 1.0));
                }
            }
            Cmd::Ring(on) => {
                if on && ring.is_none() {
                    ring = rodio::Decoder::new(Cursor::new(RING)).ok().and_then(|d| crate::out::play(d.repeat_infinite(), 1.0, 1.0));
                } else if !on {
                    if let Some(s) = ring.take() {
                        s.stop();
                    }
                }
            }
        }
    }
}

static CHAT_ON: AtomicBool = AtomicBool::new(true);
static ALERTS_ON: AtomicBool = AtomicBool::new(true);

/// The two switches: "Sounds in chats" and "Notification sound and ringtone".
pub fn set_prefs(chat: bool, alerts: bool) {
    CHAT_ON.store(chat, Ordering::Relaxed);
    ALERTS_ON.store(alerts, Ordering::Relaxed);
    if !alerts {
        ring(false);
    }
}

fn prefs() -> (bool, bool) {
    (CHAT_ON.load(Ordering::Relaxed), ALERTS_ON.load(Ordering::Relaxed))
}

/// While in a call the chat sounds stay quiet (the call end sound still plays).
pub fn set_in_call(on: bool) {
    IN_CALL.store(on, Ordering::Relaxed);
}

pub fn play(kind: Kind) {
    let (chat, alerts) = prefs();
    match kind {
        Kind::Notify => {
            if !alerts {
                return;
            }
        }
        Kind::CallEnd => {
            if !chat {
                return;
            }
        }
        _ => {
            if !chat || IN_CALL.load(Ordering::Relaxed) {
                return;
            }
        }
    }
    let _ = tx().send(Cmd::Play(kind));
}

/// Rings (loops) while a call rings here; off stops it at once.
pub fn ring(on: bool) {
    if on && !ALERTS_ON.load(Ordering::Relaxed) {
        return;
    }
    let _ = tx().send(Cmd::Ring(on));
}

/// The siren of the alarm window (alarm.rs), over and over until it is turned off. As loud as the computer is set to.
pub fn alarm(on: bool) {
    let _ = tx().send(Cmd::Alarm(on));
}

fn nudge_file() -> std::path::PathBuf {
    hearth_core::store::data_dir().join("nudge-v2.mp3")
}

fn nudge_bytes() -> Option<Arc<[u8]>> {
    static BYTES: OnceLock<Arc<[u8]>> = OnceLock::new();
    if let Some(b) = BYTES.get() {
        return Some(b.clone());
    }
    let b: Arc<[u8]> = std::fs::read(nudge_file()).ok()?.into();
    Some(BYTES.get_or_init(|| b).clone())
}

/// The nudge sound, for a nudge that stands for `count` of them.
pub fn nudge(server: Option<String>, count: u32) {
    static PACE: parking_lot::Mutex<crate::shake::Pace> = parking_lot::Mutex::new(crate::shake::Pace::new());
    if !prefs().0 {
        return;
    }
    let Some(bytes) = nudge_bytes() else {
        fetch_nudge(server);
        return;
    };
    let flood = PACE.lock().flood(Instant::now(), count);
    {
        let mut t = times().lock();
        if flood && t.map(|at| at.elapsed() < Duration::from_millis(600)).unwrap_or(false) {
            return;
        }
        *t = Some(Instant::now());
    }
    let _ = tx().send(Cmd::Nudge(bytes, Instant::now()));
}

/// Gets the nudge sound ready ahead of the first nudge (call once signed in).
pub fn fetch_nudge(server: Option<String>) {
    let Some(server) = server else { return };
    if nudge_file().exists() || FETCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    tokio::spawn(async move {
        let url = format!("{}/assets/sounds/nudge.mp3", hearth_core::account::with_scheme(&server).trim_end_matches('/'));
        match reqwest::get(&url).await {
            Ok(r) if r.status().is_success() => match r.bytes().await {
                Ok(b) if b.len() > 1000 => {
                    let _ = std::fs::write(nudge_file(), &b);
                }
                _ => log::warn!("sounds: nudge sound from {url} was empty"),
            },
            Ok(r) => log::warn!("sounds: nudge sound {url} -> {}", r.status()),
            Err(e) => log::warn!("sounds: nudge sound {url}: {e}"),
        }
        if !nudge_file().exists() {
            // every nudge asks again while there is no sound: once a minute is enough
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        FETCHING.store(false, Ordering::Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_decodes() {
        for (name, b) in [("in", IN), ("out", OUT), ("typing", TYPING), ("end", CALL_END), ("notify", NOTIFY), ("ring", RING), ("alarm", ALARM)] {
            assert!(rodio::Decoder::new(Cursor::new(b)).is_ok(), "{name}");
        }
    }
}
