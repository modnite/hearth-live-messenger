//! Someone in a call, for measuring what a call costs and how the other's camera arrives: camera on (see test-camera in
//! src/camera.rs), microphone on. Every 5 seconds it says what came and how much of one processor core it used itself.
//! cargo run --release -p hearth-call --features test-camera --example call_peer -- <ws url> <token> <seconds>
//! SHOWN=352x264 in the environment: it shows the other person's camera in that size (else as large as it comes).
//! SHOWN=352x264,1280x720: it changes between them every 10 seconds. SAVE=<file.bmp>: the last picture. CAMERA=off.
//! SHARE=8: it shares its screen after 8 seconds. Pictures of the other's screen are counted too.
//! KEY=<any text>: an encrypted call, for everyone who gives the same text.
//! FLIP=3: its own camera goes off and on again every 3 seconds.
use std::time::{Duration, Instant};

#[tokio::main]
async fn main() {
    #[cfg(target_os = "linux")]
    hearth_call::answer_chip_question();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error,hearth_call=info")).init();
    let a: Vec<String> = std::env::args().collect();
    let call = hearth_call::CallEngine::new();
    let camera = std::env::var("CAMERA").map_or(true, |c| c != "off");
    call.join(&a[1], &a[2], true, camera, std::env::var("KEY").ok().as_deref()).await.expect("joins");
    let shown: Vec<(u32, u32)> = std::env::var("SHOWN").unwrap_or_default().split(',').filter_map(|s| { let (w, h) = s.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) }).collect();
    let mut events = call.subscribe();
    let begun = Instant::now();
    let end = begun + Duration::from_secs(a[3].parse().unwrap_or(60));
    let mut other: Option<String> = None;
    let (mut serial, mut last, mut since, mut busy) = (0, Instant::now(), Instant::now(), processor_time());
    let (mut count, mut gap, mut size) = (0, Duration::ZERO, (0, 0));
    let mut tick = tokio::time::interval(Duration::from_millis(4));
    let mut kept = None;
    let flip: Option<u64> = std::env::var("FLIP").ok().and_then(|n| n.parse().ok());
    let mut flips = 0;
    let mut share: Option<u64> = std::env::var("SHARE").ok().and_then(|n| n.parse().ok());
    let mut shared = (0, 0, (0, 0));
    while Instant::now() < end {
        tick.tick().await;
        while let Ok(event) = events.try_recv() {
            if let hearth_call::CallEvent::Participants(all) = event {
                other = all.iter().find(|p| !p.is_local).map(|p| p.id.clone());
            }
        }
        if flip.is_some_and(|every| begun.elapsed().as_secs() / every > flips) {
            flips += 1;
            call.set_camera(flips % 2 == 0).await;
        }
        if share.is_some_and(|after| begun.elapsed().as_secs() >= after) {
            share = None;
            call.share(None).await;
        }
        let Some(id) = &other else { continue };
        let screen = format!("{}{id}", hearth_call::SCREEN);
        call.set_shown(&screen, (1280, 720), false);
        if let Some(p) = call.picture(&screen).filter(|p| p.serial != shared.0) {
            shared = (p.serial, shared.1 + 1, (p.width, p.height));
        }
        if !shown.is_empty() {
            call.set_shown(id, shown[begun.elapsed().as_secs() as usize / 10 % shown.len()], true);
        }
        let now = Instant::now();
        if let Some(p) = call.picture(id) {
            if p.serial != serial {
                (serial, size) = (p.serial, (p.width, p.height));
                count += 1;
                gap = gap.max(now - last);
                last = now;
                kept = Some(p);
            }
        }
        if now - since > Duration::from_secs(5) {
            let used = processor_time();
            let secs = (now - since).as_secs_f64();
            println!("{:4.0} s: {:4.1} pictures/s of {}x{}, longest gap {} ms, own processor {:.0} % of a core", begun.elapsed().as_secs_f64(), count as f64 / secs, size.0, size.1, gap.max(now - last).as_millis(), (used - busy).as_secs_f64() / secs * 100.0);
            if shared.1 > 0 {
                println!("        shared screen: {:.1} pictures/s of {}x{}", shared.1 as f64 / secs, shared.2.0, shared.2.1);
                shared.1 = 0;
            }
            (since, busy, count, gap) = (now, used, 0, Duration::ZERO);
        }
    }
    if let (Ok(to), Some(p)) = (std::env::var("SAVE"), kept) {
        let line = (p.width * 3).next_multiple_of(4);
        let mut all = b"BM".to_vec();
        for n in [54 + line * p.height, 0, 54, 40, p.width, p.height, 1 | 24 << 16, 0, 0, 0, 0, 0, 0] {
            all.extend(n.to_le_bytes());
        }
        for row in p.rgba.chunks_exact(p.width as usize * 4).rev() {
            let from = all.len();
            all.extend(row.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]]));
            all.resize(from + line as usize, 0);
        }
        let _ = std::fs::write(to, all);
    }
    call.leave().await;
}

#[cfg(target_os = "linux")]
fn processor_time() -> Duration {
    let all = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let parts: Vec<&str> = all.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    Duration::from_millis((11..13).filter_map(|n| parts.get(n)?.parse::<u64>().ok()).sum::<u64>() * 10)
}

#[cfg(windows)]
fn processor_time() -> Duration {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::{GetCurrentProcess, GetProcessTimes}};
    let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
    let [a, b, kernel, user] = &mut t;
    // SAFETY: four places for the answer.
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) };
    let all = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    Duration::from_nanos((all(kernel) + all(user)) * 100)
}
