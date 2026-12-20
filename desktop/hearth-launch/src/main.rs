//! "Hearth Live Messenger.exe": a small exe that puts the splash on screen at once, starts the app (hearth-app next
//! to it) and closes the splash when the app's window is up. The app is large (the WebRTC call engine), and Windows
//! can take seconds to load and scan it; this keeps the wait visible.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::{Duration, Instant};

slint::include_modules!();

const APP: &str = if cfg!(windows) { "hearth-app.exe" } else { "hearth-app" };

fn main() {
    let ready = std::env::temp_dir().join(format!("hearth-ready-{}", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    let app = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(APP))).unwrap_or_else(|| PathBuf::from(APP));
    let mut child = match std::process::Command::new(&app).args(std::env::args_os().skip(1)).env("HEARTH_READY_FILE", &ready).spawn() {
        Ok(c) => c,
        Err(_) => return,
    };

    let mut sel = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    let icon = image::load_from_memory(include_bytes!("../ui/hearth-256.png")).ok().and_then(|i| {
        let i = i.resize(64, 64, image::imageops::FilterType::Triangle).to_rgba8();
        let (w, h) = i.dimensions();
        slint::winit_030::winit::window::Icon::from_rgba(i.into_raw(), w, h).ok()
    });
    sel = sel.with_winit_window_attributes_hook(move |a| {
        let a = a.with_window_icon(icon.clone());
        #[cfg(windows)]
        let a = {
            use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
            a.with_taskbar_icon(icon.clone())
        };
        a
    });
    if sel.select().is_err() {
        let _ = child.wait();
        return;
    }
    let Ok(splash) = Splash::new() else {
        let _ = child.wait();
        return;
    };
    let started = Instant::now();
    let w = splash.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(s) = w.upgrade() else { return };
        s.set_level((started.elapsed().as_millis() as f32 / 600.0).min(1.0));
        let done = ready.exists() || !matches!(child.try_wait(), Ok(None)) || started.elapsed() > Duration::from_secs(120);
        if done {
            let _ = std::fs::remove_file(&ready);
            let _ = slint::quit_event_loop();
        }
    });
    let _ = splash.show();
    let _ = slint::run_event_loop_until_quit();
}
