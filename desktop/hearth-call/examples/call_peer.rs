//! Someone else in a call, for measuring what a call costs the app: camera on (see test-camera in src/camera.rs), microphone
//! on. cargo run --release -p hearth-call --features test-camera --example call_peer -- <ws url> <token> <seconds>
//! SHOWN=352x264 in the environment: it shows the other person's camera in that size (else as large as it comes).
#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let call = hearth_call::CallEngine::new();
    call.join(&a[1], &a[2], true, true, None).await.expect("joins");
    let shown = std::env::var("SHOWN").ok().and_then(|s| { let (w, h) = s.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) });
    let mut events = call.subscribe();
    let end = tokio::time::Instant::now() + std::time::Duration::from_secs(a[3].parse().unwrap_or(60));
    while let Ok(event) = tokio::time::timeout_at(end, events.recv()).await {
        if let (Some(size), Ok(hearth_call::CallEvent::Participants(all))) = (shown, event) {
            all.iter().filter(|p| !p.is_local).for_each(|p| call.set_shown(&p.id, size, true));
        }
    }
    call.leave().await;
}
