//! Sanity check against a local LiveKit dev server: two engines in one room; prints whether
//! each one's sound is decoded on the other side (WebRTC inbound stats), and the pictures seen.
//! Usage: loopback <ws-url> <token-a> <token-b>
use hearth_call::{CallEngine, CallEvent};
use std::time::Duration;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let a = CallEngine::new();
    let b = CallEngine::new();
    let mut eb = b.subscribe();
    a.join(&args[1], &args[2], true, false, None).await.expect("a join");
    b.join(&args[1], &args[3], true, false, None).await.expect("b join");
    tokio::time::sleep(Duration::from_secs(6)).await;
    while let Ok(e) = eb.try_recv() {
        match e {
            CallEvent::Participants(p) => println!("b sees {:?}", p.iter().map(|x| (&x.id, x.mic_on)).collect::<Vec<_>>()),
            CallEvent::Failed(m) => println!("b failed: {m}"),
            _ => {}
        }
    }
    for (name, e) in [("a", &a), ("b", &b)] {
        println!("{name} inbound audio: {}", e.debug_inbound_audio().await);
    }
    a.leave().await;
    b.leave().await;
}
