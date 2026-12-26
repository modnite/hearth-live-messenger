//! Joins a chat's call on a real server as far as the key goes, for testing call keys between clients.
//! cargo run -p hearth-core --example call_access -- <server> <user> <password> <room id> [seconds to stay]
//! Prints `<url> <token> <secret or ->` for the call_peer example (KEY=<secret>), then stays in the call and hands its
//! key to whoever comes. A user that doesn't exist yet is made, when the server lets anyone register.
use std::sync::Arc;

use hearth_core::api::ApiClient;
use hearth_core::e2ee::MemoryKeyStore;
use hearth_core::Session;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let api = ApiClient::new(&a[1])?;
    if api.login(&a[2], &a[3], None).await.is_err() {
        api.register(None, &a[2], &a[2], &a[3]).await?;
    }
    let device = format!("rust-{}-{}", a[2], std::process::id());
    let s = Session::new(api, &device);
    s.enable_e2ee(Arc::new(MemoryKeyStore::new(&device)));
    s.start().await?;
    let c = s.call_access(&a[4]).await?;
    println!("{} {} {}", c.url, c.token, c.secret.as_deref().unwrap_or("-"));
    s.call_start(&a[4]).await?;
    s.call_join(&a[4]).await?;
    tokio::time::sleep(std::time::Duration::from_secs(a.get(5).and_then(|n| n.parse().ok()).unwrap_or(10))).await;
    s.call_leave(&a[4]).await?;
    Ok(())
}
