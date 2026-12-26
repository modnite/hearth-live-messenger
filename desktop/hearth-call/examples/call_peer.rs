//! Someone else in a call, for measuring what a call costs the app: camera on (see test-camera in src/camera.rs), microphone
//! on. cargo run --release -p hearth-call --features test-camera --example call_peer -- <ws url> <token> <seconds>
#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let call = hearth_call::CallEngine::new();
    call.join(&a[1], &a[2], true, true, None).await.expect("joins");
    tokio::time::sleep(std::time::Duration::from_secs(a[3].parse().unwrap_or(60))).await;
    call.leave().await;
}
