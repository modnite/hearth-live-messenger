//! "Hearth Live Messenger.exe": a small exe that puts the splash on screen at once, starts the app (hearth-app next
//! to it) and closes the splash when the app's window is up. The app is large (the WebRTC call engine), and Windows
//! can take seconds to load and scan it; this keeps the wait visible.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

slint::include_modules!();

const APP: &str = if cfg!(windows) { "hearth-app.exe" } else { "hearth-app" };

fn main() {
    // the installer runs it once so the antivirus scans it during the install
    if std::env::args().any(|a| a == "--warmup") {
        return;
    }
    // Hearth is already running: bring it forward from here (this is the process the person started, so Windows
    // lets the running one take the foreground) and don't show a splash or start a second copy.
    if hand_off() {
        return;
    }
    let ready = std::env::temp_dir().join(format!("hearth-ready-{}", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    let app = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(APP))).unwrap_or_else(|| PathBuf::from(APP));
    // Start the app on a thread: on Windows, creating the process waits for the antivirus to scan the large app exe
    // (15 s and more on a fresh install), and the splash has to be on screen during that wait, not after it.
    // None = not started yet, Some(None) = could not start, Some(Some(child)) = running.
    let child: Arc<Mutex<Option<Option<std::process::Child>>>> = Arc::new(Mutex::new(None));
    {
        let child = child.clone();
        let ready = ready.clone();
        std::thread::spawn(move || {
            let c = std::process::Command::new(&app).args(std::env::args_os().skip(1)).env("HEARTH_READY_FILE", &ready).spawn().ok();
            *child.lock().unwrap() = Some(c);
        });
    }
    let wait_child = |child: &Arc<Mutex<Option<Option<std::process::Child>>>>| loop {
        match &mut *child.lock().unwrap() {
            Some(Some(c)) => {
                let _ = c.wait();
                return;
            }
            Some(None) => return,
            None => {}
        }
        std::thread::sleep(Duration::from_millis(100));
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
        wait_child(&child);
        return;
    }
    let Ok(splash) = Splash::new() else {
        wait_child(&child);
        return;
    };
    let started = Instant::now();
    let w = splash.as_weak();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(s) = w.upgrade() else { return };
        s.set_level((started.elapsed().as_millis() as f32 / 600.0).min(1.0));
        let gone = match &mut *child.lock().unwrap() {
            Some(Some(c)) => !matches!(c.try_wait(), Ok(None)),
            Some(None) => true,
            None => false,
        };
        // the splash stays at least as long as its flame takes to fill, so it is seen even when the app is quick
        let shown = started.elapsed() > Duration::from_millis(700);
        let done = (ready.exists() && shown) || gone || started.elapsed() > Duration::from_secs(120);
        if done {
            let _ = std::fs::remove_file(&ready);
            let _ = slint::quit_event_loop();
        }
    });
    let _ = splash.show();
    let _ = slint::run_event_loop_until_quit();
}

/// The running Hearth's data folder, as hearth-core's store::data_dir() finds it.
fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("HLM_DATA_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(d));
    }
    directories::ProjectDirs::from("", "", "Hearth Live Messenger").map(|p| p.data_dir().to_path_buf())
}

/// Ask a running Hearth (its port in instance.port) to show its contact list. True when it answered.
fn hand_off() -> bool {
    use std::io::{BufRead, BufReader, Write};
    let Some(port) = data_dir().and_then(|d| std::fs::read_to_string(d.join("instance.port")).ok()).and_then(|s| s.trim().parse::<u16>().ok()) else {
        return false;
    };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else { return false };
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
    }
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    if s.write_all(b"show\n").is_err() {
        return false;
    }
    let mut line = String::new();
    BufReader::new(&s).read_line(&mut line).is_ok() && line.trim() == "hearth"
}
