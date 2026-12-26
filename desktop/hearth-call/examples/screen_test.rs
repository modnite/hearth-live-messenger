//! Screen sharing end to end: B (CallEngine) shares its screen, A (plain LiveKit) watches and
//! counts the pictures it gets each second.
//! cargo run -p hearth-call --example screen_test -- <ws url> <token A> <token B> [seconds]
//! PICK=<part of a window's title> shares that window as the picker does; PICK=screen the last
//! screen. OWN=<file.ppm> keeps the last picture B has of its own share. Every choice is listed, and THUMBS=<folder> keeps the small pictures as .ppm files.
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

/// Says where a crash came from, with the names of the libraries.
#[cfg(windows)]
fn tell_crashes() {
    use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    unsafe extern "system" fn crashed(p: *const EXCEPTION_POINTERS) -> i32 {
        let r = unsafe { &*(*p).ExceptionRecord };
        eprintln!("CRASH 0x{:08X} at {:?} on thread {:?}\n{}", r.ExceptionCode, r.ExceptionAddress, std::thread::current().name(), std::backtrace::Backtrace::force_capture());
        0
    }
    // SAFETY: a function that lives as long as the program.
    unsafe { SetUnhandledExceptionFilter(Some(crashed)) };
}

#[tokio::main]
async fn run() {
    #[cfg(windows)]
    tell_crashes();
    let _ = log::set_logger(&LOG);
    log::set_max_level(if std::env::var_os("LOG_ALL").is_some() { log::LevelFilter::Debug } else { log::LevelFilter::Info });
    let a: Vec<String> = std::env::args().collect();
    let (url, ta, tb) = (a[1].clone(), a[2].clone(), a[3].clone());
    let secs: u64 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(12);
    // ROLE=view only watches, ROLE=share only shares: apart, to see what each costs
    let role = std::env::var("ROLE").unwrap_or_default();
    let watches = role != "share";
    let url_a = url.clone();
    let (ready, is_ready) = tokio::sync::oneshot::channel::<()>();
    let watcher = tokio::spawn(async move {
        if !watches {
            return;
        }
        let (_room_a, mut rx_a) = Room::connect(&url_a, &ta, RoomOptions::default()).await.expect("A connects");
        let _ = ready.send(());
        while let Some(ev) = rx_a.recv().await {
            if let RoomEvent::TrackSubscribed { track: RemoteTrack::Video(v), publication, .. } = ev {
                println!("A: subscribed to {:?}", publication.source());
                // a new share is a new track
                tokio::spawn(async move {
                    let mut stream = NativeVideoStream::new(v.rtc_track());
                    let start = Instant::now();
                    let mut n = 0;
                    let mut last = Instant::now();
                    let (mut before, mut longest) = (Instant::now(), Duration::ZERO);
                    while let Some(f) = stream.next().await {
                        n += 1;
                        longest = longest.max(before.elapsed());
                        before = Instant::now();
                        if last.elapsed() >= Duration::from_secs(2) {
                            println!("A: {:.1} pictures/s, {}x{} at {:.1} s, longest gap {} ms", n as f64 / last.elapsed().as_secs_f64(), f.buffer.width(), f.buffer.height(), start.elapsed().as_secs_f64(), longest.as_millis());
                            longest = Duration::ZERO;
                            // VIEW=<file.ppm>: what the viewer sees
                            if let Some(to) = std::env::var_os("VIEW") {
                                let b = f.buffer.to_i420();
                                let (w, h) = (f.buffer.width(), f.buffer.height());
                                let mut rgba = vec![0u8; (w * h * 4) as usize];
                                let ((sy, su, sv), (y, u, v)) = (b.strides(), b.data());
                                livekit::webrtc::native::yuv_helper::i420_to_abgr(y, sy, u, su, v, sv, &mut rgba, w * 4, w as i32, h as i32);
                                let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
                                let _ = std::fs::write(to, [format!("P6 {w} {h} 255\n").as_bytes(), &rgb].concat());
                            }
                            n = 0;
                            last = Instant::now();
                        }
                    }
                });
            }
        }
    });
    let _ = is_ready.await;
    if role == "view" {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        return;
    }
    let engine = CallEngine::new();
    engine.join(&url, &tb, false, false, None).await.expect("B joins");
    if let Ok(q) = std::env::var("QUALITY") {
        engine.set_share_quality(hearth_call::ShareQuality::from_key(&q));
    }
    match std::env::var("PICK") {
        Ok(want) => {
            let pick = tokio::task::spawn_blocking(move || choose(&want)).await.unwrap();
            engine.share(Some(pick.expect("nothing to share matches PICK"))).await;
        }
        Err(_) => engine.set_screen(true).await,
    }
    // THEN=<window title part> is shared instead half way
    let mut then = std::env::var("THEN").ok();
    // QUALITY2=<quality> is picked half way
    let mut quality2 = std::env::var("QUALITY2").ok();
    let half = Instant::now() + Duration::from_secs(secs / 2);
    let own = format!("{}{}", hearth_call::SCREEN, engine_id(&tb));
    let until = Instant::now() + Duration::from_secs(secs);
    let (mut last, mut n) = (None, 0u32);
    while Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
        if let Some(q) = quality2.take_if(|_| Instant::now() >= half) {
            println!("B: now in {q}");
            engine.set_share_quality(hearth_call::ShareQuality::from_key(&q));
        }
        if let Some(want) = then.take_if(|_| Instant::now() >= half) {
            let pick = tokio::task::spawn_blocking(move || choose(&want)).await.unwrap();
            println!("B: sharing {pick:?} instead");
            engine.share(pick).await;
        }
        if let Some(p) = engine.picture(&own) {
            n += (last.as_ref().map(|l: &hearth_call::Picture| l.serial) != Some(p.serial)) as u32;
            last = Some(p);
        }
    }
    println!("B: {:.1} pictures/s of its own share, {:?}", n as f64 / secs as f64, last.as_ref().map(|p| (p.width, p.height)));
    if let (Some(f), Some(p)) = (std::env::var_os("OWN"), &last) {
        let mut out = format!("P6 {} {} 255\n", p.width, p.height).into_bytes();
        out.extend(p.rgba.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]));
        let _ = std::fs::write(f, out);
    }
    engine.set_screen(false).await;
    println!("B: own picture left after stopping: {}", engine.picture(&own).is_some());
    tokio::time::sleep(Duration::from_secs(1)).await;
    engine.leave().await;
    watcher.abort();
}

/// Who a token is for (its `sub`).
fn engine_id(token: &str) -> String {
    let mut bits = 0u32;
    let mut have = 0;
    let mut out = vec![];
    for c in token.split('.').nth(1).unwrap_or_default().bytes() {
        let v = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".iter().position(|x| *x == c).unwrap_or(0);
        bits = (bits << 6) | v as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    let text = String::from_utf8_lossy(&out).replace(' ', "");
    text.split("\"sub\":\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or_default().to_string()
}

fn choose(want: &str) -> Option<hearth_call::SharePick> {
    use hearth_call::ShareKind;
    let mut all = vec![];
    let start = Instant::now();
    let folder = std::env::var_os("THUMBS").map(std::path::PathBuf::from);
    let mut n = 0;
    let stop = std::sync::atomic::AtomicBool::new(false);
    let result = hearth_call::share_choices(
        &stop,
        |list| {
            println!("picker: {} choices after {} ms", list.len(), start.elapsed().as_millis());
            for c in &list {
                println!("picker: {:?} {:?}", c.pick, c.title);
            }
            all = list;
        },
        |pick, t| {
            println!("picker: picture of {pick:?} {}x{} after {} ms", t.width, t.height, start.elapsed().as_millis());
            if let Some(f) = &folder {
                let mut out = format!("P6 {} {} 255\n", t.width, t.height).into_bytes();
                out.extend(t.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
                let _ = std::fs::write(f.join(format!("{n}.ppm")), out);
                n += 1;
            }
        },
    );
    if let Err(e) = result {
        println!("picker: {e}");
    }
    let screen = want == "screen";
    all.iter().rev().find(|c| if screen { c.pick.kind == ShareKind::Screen } else { c.pick.kind == ShareKind::Window && c.title.contains(want) }).map(|c| c.pick)
}
