#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Hearth Live Messenger for Windows and Linux: native Rust, Slint UI, native calls.
slint::include_modules!();

mod app;
mod calls;
mod clipboard;
mod convo;
mod demo;
mod emoji;
mod notify;
mod options;
mod pictures;
mod prefs;
mod shake;

use slint::ComponentHandle;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build()?;
    let _guard = rt.enter();
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--demo-call") {
        demo::demo_call()?.run()?;
    } else if has("--demo-conv") || has("--demo-group") {
        demo::demo_conv(has("--demo-group"))?.run()?;
    } else if has("--demo-list") || has("--demo-signin") {
        let w = MainWindow::new()?;
        demo::demo(&w, has("--demo-list"));
        w.run()?;
    } else {
        app::run()?;
    }
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    Ok(())
}
