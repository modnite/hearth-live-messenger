//! Screen sharing end to end: B (CallEngine) shares its screen, A (plain LiveKit) watches and
//! counts the pictures it gets each second.
//! cargo run -p hearth-call --example screen_test -- <ws url> <token A> <token B> [seconds]
use std::time::{Duration, Instant};

use futures::StreamExt;
use hearth_call::CallEngine;
use livekit::prelude::*;
use livekit::webrtc::video_stream::native::NativeVideoStream;

struct Log;
impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::max_level()
    }
    fn log(&self, r: &log::Record) {
        if std::env::var_os("LOG_ALL").is_some() || r.target().starts_with("hearth_call") || r.level() <= log::Level::Warn {
            println!("[{}] {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}
static LOG: Log = Log;

fn main() {
    // the environment may only be changed before there are other threads
    #[cfg(target_os = "linux")]
    hearth_call::prepare_session();
    run();
}

#[tokio::main]
async fn run() {
    let _ = log::set_logger(&LOG);
    log::set_max_level(if std::env::var_os("LOG_ALL").is_some() { log::LevelFilter::Debug } else { log::LevelFilter::Info });
    let a: Vec<String> = std::env::args().collect();
    let (url, ta, tb) = (a[1].clone(), a[2].clone(), a[3].clone());
    let secs: u64 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(12);
    let (_room_a, mut rx_a) = Room::connect(&url, &ta, RoomOptions::default()).await.expect("A connects");
    let watcher = tokio::spawn(async move {
        while let Some(ev) = rx_a.recv().await {
            if let RoomEvent::TrackSubscribed { track: RemoteTrack::Video(v), publication, .. } = ev {
                println!("A: subscribed to {:?}", publication.source());
                let mut stream = NativeVideoStream::new(v.rtc_track());
                let start = Instant::now();
                let mut n = 0;
                let mut last = Instant::now();
                while let Some(f) = stream.next().await {
                    n += 1;
                    if last.elapsed() >= Duration::from_secs(2) {
                        println!("A: {:.1} pictures/s, {}x{} at {:.1} s", n as f64 / last.elapsed().as_secs_f64(), f.buffer.width(), f.buffer.height(), start.elapsed().as_secs_f64());
                        n = 0;
                        last = Instant::now();
                    }
                }
            }
        }
    });
    let engine = CallEngine::new();
    engine.join(&url, &tb, false, false, None).await.expect("B joins");
    if let Ok(q) = std::env::var("QUALITY") {
        engine.set_share_quality(hearth_call::ShareQuality::from_key(&q));
    }
    engine.set_screen(true).await;
    tokio::time::sleep(Duration::from_secs(secs)).await;
    engine.set_screen(false).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    engine.leave().await;
    watcher.abort();
}
