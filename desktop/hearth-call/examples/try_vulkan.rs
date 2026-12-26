//! Whether this machine's graphics chip compresses H.264 through Vulkan the way a call needs it (src/vulkan.rs):
//! cargo run --release -p hearth-call --features test-camera --example try_vulkan -- <times>
fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error,hearth_call=info")).init();
    let times = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(1);
    std::process::exit(if hearth_call::try_vulkan(times) { 0 } else { 1 });
}
