//! Start-up timing, written to startup.log in the data folder: how long Windows took before our code ran (antivirus
//! scans of a new exe happen there), then window built, shown and first painted. Each start overwrites the file.
use std::cell::Cell;
use std::io::Write;
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub fn mark(what: &str) {
    let t0 = *T0.get_or_init(std::time::Instant::now);
    let mut log = LOG.lock().unwrap();
    if log.is_empty() {
        if let Some(ms) = before_main_ms() {
            log.push(format!("process start -> main: {ms} ms"));
        }
    }
    log.push(format!("{what}: +{} ms", t0.elapsed().as_millis()));
    let path = hearth_core::store::data_dir().join("startup.log");
    let _ = std::fs::create_dir_all(hearth_core::store::data_dir());
    if let Ok(mut f) = std::fs::File::create(path) {
        let _ = writeln!(f, "{}", log.join("\n"));
    }
}

/// Tells the launcher (which shows the splash) that our window is up.
fn tell_launcher() {
    if let Some(p) = std::env::var_os("HEARTH_READY_FILE") {
        let _ = std::fs::write(p, b"1");
    }
}

pub fn watch_first_frame(w: &slint::Window) {
    let done = Cell::new(false);
    let r = w.set_rendering_notifier(move |state, _| {
        if matches!(state, slint::RenderingState::AfterRendering) && !done.replace(true) {
            mark("first frame");
            tell_launcher();
        }
    });
    if r.is_err() {
        // the software renderer has no notifier: the event loop's first turn comes right after the first paint
        slint::Timer::single_shot(std::time::Duration::from_millis(1), || {
            mark("event loop running");
            tell_launcher();
        });
    }
}

#[cfg(windows)]
fn before_main_ms() -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = || FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u, mut now) = (z(), z(), z(), z(), z());
    let ft = |f: &FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) == 0 {
            return None;
        }
        GetSystemTimeAsFileTime(&mut now);
    }
    Some(ft(&now).saturating_sub(ft(&c)) / 10_000)
}

#[cfg(not(windows))]
fn before_main_ms() -> Option<u64> {
    None
}
