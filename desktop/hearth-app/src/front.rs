//! Bringing windows to the front, and one Hearth at a time.
//!
//! `raise` is what every "open X" path uses when X may already be open: show it, restore it if minimized and give it
//! the focus (on Windows winit gets past the foreground lock). `claim` keeps a single running Hearth: a second start
//! (the pinned taskbar icon, the Start menu, a desktop shortcut) asks the running one to bring its contact list
//! forward and quits. The installer asks it to quit the same way before it replaces the files.
use slint::winit_030::WinitWindowAccessor;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

pub fn raise(w: &slint::Window) {
    let _ = w.show();
    w.set_minimized(false);
    w.with_winit_window(|ww| {
        ww.set_minimized(false);
        ww.focus_window();
    });
}

fn port_file() -> std::path::PathBuf {
    hearth_core::store::data_dir().join("instance.port")
}

/// True when this is the only Hearth running. Otherwise the running one was asked to come forward.
pub fn claim() -> bool {
    if let Some(port) = std::fs::read_to_string(port_file()).ok().and_then(|s| s.trim().parse::<u16>().ok()) {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        if let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
            // let the running Hearth take the foreground (Windows only lets the process the person started do that)
            #[cfg(windows)]
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
            }
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            if s.write_all(b"show\n").is_ok() {
                let mut line = String::new();
                if BufReader::new(&s).read_line(&mut line).is_ok() && line.trim() == "hearth" {
                    return false;
                }
            }
        }
    }
    let Ok(l) = TcpListener::bind(("127.0.0.1", 0)) else { return true };
    let Ok(addr) = l.local_addr() else { return true };
    let _ = std::fs::create_dir_all(hearth_core::store::data_dir());
    let _ = std::fs::write(port_file(), addr.port().to_string());
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            if BufReader::new(&s).read_line(&mut line).is_err() {
                continue;
            }
            match line.trim() {
                "show" => {
                    let _ = s.write_all(b"hearth\n");
                    crate::app::ui(|app| app.show_main());
                }
                // the installer, before it replaces the files
                "quit" => {
                    let _ = s.write_all(b"hearth\n");
                    crate::app::ui(|app| app.exit());
                }
                _ => {}
            }
        }
    });
    true
}
