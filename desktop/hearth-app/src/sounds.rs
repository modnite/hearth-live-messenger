//! Hearth's sounds, the same set and rules as Ember Android (notify/SoundPlayer.kt, Notifier.kt,
//! HeadsetRinger.kt):
//! - in a chat: a message arriving, one sent, someone starting to type (at most every 4 s);
//!   silent while you are in a call ("Sounds in chats" switch)
//! - the nudge: the classic sound, fetched once from your own server (/assets/sounds/nudge.mp3)
//!   and kept; a flood is one sound at a time (600 ms apart, at most 3 at once)
//! - a call you were in ending
//! - the notification chime with a message notification, and the ringtone (looping) while a call
//!   rings here ("Notification sound and ringtone" switch)
//!
//! Playback runs on its own thread, because rodio's output stream must stay on the thread that
//! opened it.
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::OnceLock;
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
const NOTIFY: &[u8] = include_bytes!("../res/sounds/ember_notify.wav");
const RING: &[u8] = include_bytes!("../res/sounds/ember_ring.wav");

enum Cmd {
    Play(Kind),
    Nudge(Vec<u8>),
    Ring(bool),
}

static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
static IN_CALL: AtomicBool = AtomicBool::new(false);
static FETCHING: AtomicBool = AtomicBool::new(false);
static TIMES: OnceLock<parking_lot::Mutex<(Option<Instant>, Option<Instant>)>> = OnceLock::new();

fn tx() -> &'static mpsc::Sender<Cmd> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("hearth-sounds".into()).spawn(move || player(rx));
        tx
    })
}

fn times() -> &'static parking_lot::Mutex<(Option<Instant>, Option<Instant>)> {
    TIMES.get_or_init(|| parking_lot::Mutex::new((None, None)))
}

fn player(rx: mpsc::Receiver<Cmd>) {
    use rodio::Source;
    let Ok((_stream, handle)) = rodio::OutputStream::try_default() else {
        log::warn!("sounds: no speakers");
        while rx.recv().is_ok() {}
        return;
    };
    let mut ring: Option<rodio::Sink> = None;
    let mut nudges: Vec<(rodio::Sink, Instant)> = Vec::new();
    let mut effects: Vec<rodio::Sink> = Vec::new();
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
                if let (Ok(sink), Ok(dec)) = (rodio::Sink::try_new(&handle), rodio::Decoder::new(Cursor::new(bytes))) {
                    sink.set_volume(0.7);
                    sink.append(dec);
                    effects.push(sink);
                }
            }
            Cmd::Nudge(bytes) => {
                nudges.retain(|(s, started)| !s.empty() && started.elapsed() < Duration::from_secs(3));
                if nudges.len() >= 3 {
                    continue;
                }
                if let (Ok(sink), Ok(dec)) = (rodio::Sink::try_new(&handle), rodio::Decoder::new(Cursor::new(bytes))) {
                    sink.append(dec);
                    nudges.push((sink, Instant::now()));
                }
            }
            Cmd::Ring(on) => {
                if on && ring.is_none() {
                    if let (Ok(sink), Ok(dec)) = (rodio::Sink::try_new(&handle), rodio::Decoder::new(Cursor::new(RING))) {
                        sink.append(dec.repeat_infinite());
                        ring = Some(sink);
                    }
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
    if kind == Kind::Typing {
        let mut t = times().lock();
        if t.0.map(|at| at.elapsed() < Duration::from_secs(4)).unwrap_or(false) {
            return;
        }
        t.0 = Some(Instant::now());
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

fn nudge_file() -> std::path::PathBuf {
    hearth_core::store::data_dir().join("nudge-v2.mp3")
}

pub fn nudge(server: Option<String>) {
    if !prefs().0 {
        return;
    }
    let Ok(bytes) = std::fs::read(nudge_file()) else {
        fetch_nudge(server);
        return;
    };
    {
        let mut t = times().lock();
        if t.1.map(|at| at.elapsed() < Duration::from_millis(600)).unwrap_or(false) {
            return;
        }
        t.1 = Some(Instant::now());
    }
    let _ = tx().send(Cmd::Nudge(bytes));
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
        FETCHING.store(false, Ordering::Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_decodes() {
        for (name, b) in [("in", IN), ("out", OUT), ("typing", TYPING), ("end", CALL_END), ("notify", NOTIFY), ("ring", RING)] {
            assert!(rodio::Decoder::new(Cursor::new(b)).is_ok(), "{name}");
        }
    }
}
