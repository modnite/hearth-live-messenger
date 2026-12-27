//! Hearth Live Messenger installer (Windows). One exe that carries the app (xz-packed by build.rs), installs it
//! per user (no admin), adds shortcuts and an Apps & features entry, and copies itself in as the uninstaller
//! (`--uninstall`). Built without a payload (or on Linux) it only plays the screens, for trying the look.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static REMOVED: AtomicBool = AtomicBool::new(false);

slint::include_modules!();

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
#[allow(dead_code)]
struct Choice {
    folder: String,
    desktop: bool,
    autostart: bool,
}

fn main() -> anyhow::Result<()> {
    // `--check`: what the build script runs on the finished installer. Unpacks in memory only, installs nothing.
    if std::env::args().any(|a| a == "--check") {
        let want = ["hearth-app.exe", "Hearth Live Messenger.exe", "hearthmedia.dll", "hearthmedia-licenses.txt"];
        let good = unpack().is_ok_and(|f| f.iter().map(|x| x.0.as_str()).eq(want) && f.iter().all(|x| !x.1.is_empty()));
        std::process::exit(if good { 0 } else { 1 });
    }
    // the elevated copy the installer starts for the Defender exclusion: `--defender=Add|Remove "<folder>"`
    #[cfg(windows)]
    if let Some(method) = std::env::args().find_map(|a| a.strip_prefix("--defender=").map(str::to_string)) {
        let folder = std::env::args().last().unwrap_or_default();
        let ok = (method == "Add" || method == "Remove") && !folder.starts_with("--") && sys::defender_exclusion(&method, &folder).is_ok();
        std::process::exit(if ok { 0 } else { 1 });
    }
    // `--update [--wait=PID]`: what the app's built-in updater runs. No window: wait for the app to close, install
    // over the earlier install with its earlier choices, start Hearth again.
    if std::env::args().any(|a| a == "--update") {
        if let Some(pid) = std::env::args().find_map(|a| a.strip_prefix("--wait=").and_then(|v| v.parse::<u32>().ok())) {
            sys::wait_for(pid);
        }
        let e = sys::existing();
        let choice = Choice { folder: e.folder, desktop: e.desktop, autostart: e.autostart };
        let result = install(&choice, &|_| {});
        sys::launch(&choice.folder);
        return result;
    }
    let mut sel = slint::BackendSelector::new().backend_name("winit".into());
    if std::env::var_os("SLINT_BACKEND").is_none() {
        sel = sel.renderer_name("software".into());
    }
    // Slint's `icon` only sets the small window icon: give winit the Hearth icon for the taskbar too
    let icon = image::load_from_memory(include_bytes!("../ui/hearth-256.png")).ok().and_then(|i| {
        let i = i.resize(64, 64, image::imageops::FilterType::Triangle).to_rgba8();
        let (w, h) = i.dimensions();
        slint::winit_030::winit::window::Icon::from_rgba(i.into_raw(), w, h).ok()
    });
    let sel = sel.with_winit_window_attributes_hook(move |a| {
        let a = a.with_window_icon(icon.clone());
        #[cfg(windows)]
        let a = {
            use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
            a.with_taskbar_icon(icon.clone())
        };
        a
    });
    sel.select()?;

    let uninstall = std::env::args().any(|a| a == "--uninstall");
    let ui = SetupWindow::new()?;
    ui.set_version(VERSION.into());
    let existing = sys::existing();
    ui.set_folder(existing.folder.clone().into());
    ui.set_desktop_shortcut(existing.desktop);
    ui.set_start_with_windows(existing.autostart);
    if uninstall {
        ui.set_page(5);
    }
    // demo: `--page=N` shows a page as is (for screenshots)
    if let Some(p) = std::env::args().find_map(|a| a.strip_prefix("--page=").and_then(|v| v.parse::<i32>().ok())) {
        ui.set_page(p);
        if p == 2 {
            ui.set_progress(0.55);
        }
        if p == 4 {
            ui.set_error("Hearth is still open. Close it and try again.".into());
        }
    }

    let w = ui.as_weak();
    ui.on_close_setup(move || {
        if let Some(ui) = w.upgrade() {
            let _ = ui.hide();
        }
    });

    let w = ui.as_weak();
    ui.on_drag(move |dx, dy| {
        let Some(ui) = w.upgrade() else { return };
        let win = ui.window();
        let s = win.scale_factor();
        let p = win.position();
        win.set_position(slint::PhysicalPosition::new(p.x + (dx * s) as i32, p.y + (dy * s) as i32));
    });

    let w = ui.as_weak();
    ui.on_install(move || {
        let Some(ui) = w.upgrade() else { return };
        let choice = Choice {
            folder: ui.get_folder().trim().to_string(),
            desktop: ui.get_desktop_shortcut(),
            autostart: ui.get_start_with_windows(),
        };
        ui.set_progress(0.0);
        ui.set_page(2);
        let w = w.clone();
        std::thread::spawn(move || {
            let report = {
                let w = w.clone();
                move |f: f32| {
                    let w = w.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = w.upgrade() {
                            ui.set_progress(f.clamp(0.0, 1.0));
                        }
                    });
                }
            };
            let result = install(&choice, &report);
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = w.upgrade() else { return };
                match result {
                    Ok(()) => {
                        ui.set_progress(1.0);
                        ui.set_page(3);
                    }
                    Err(e) => {
                        ui.set_error(e.to_string().into());
                        ui.set_page(4);
                    }
                }
            });
        });
    });

    let w = ui.as_weak();
    ui.on_open_app(move || {
        if let Some(ui) = w.upgrade() {
            sys::launch(ui.get_folder().trim());
            let _ = ui.hide();
        }
    });

    let w = ui.as_weak();
    ui.on_uninstall(move || {
        let Some(ui) = w.upgrade() else { return };
        match sys::uninstall() {
            Ok(()) => {
                REMOVED.store(true, Ordering::SeqCst);
                ui.set_page(6);
            }
            Err(e) => {
                ui.set_error(e.to_string().into());
                ui.set_page(4);
            }
        }
    });

    ui.run()?;
    if uninstall && REMOVED.load(Ordering::SeqCst) {
        sys::remove_self_later();
    }
    Ok(())
}

/// Unpacks and writes the app, then the shortcuts and registry. Takes at least about a second and a half so the
/// hearth visibly fills.
fn install(c: &Choice, report: &dyn Fn(f32)) -> anyhow::Result<()> {
    let started = Instant::now();
    let pace = |f: f32| {
        // keep the fill moving at a readable speed
        let want = Duration::from_millis((f * 1500.0) as u64);
        if let Some(rest) = want.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
        report(f);
    };
    if c.folder.is_empty() {
        anyhow::bail!("Pick a folder to install into.");
    }
    sys::close_running();
    // one Windows admin prompt on the first install: Defender skips the install folder from then on, so neither the
    // install nor each start waits for a scan of the large app (declined: the scan runs during warm_up below)
    sys::exclude_from_defender(&c.folder);
    pace(0.05);
    let files = unpack()?;
    pace(0.3);
    sys::write_app(&c.folder, &files, &|f| pace(0.3 + 0.3 * f))?;
    pace(0.6);
    // the antivirus scan of the new app happens here, under the flame, not at the first start
    sys::warm_up(&c.folder, &|f| report(0.6 + 0.3 * f));
    pace(0.9);
    sys::register(c, files.iter().map(|f| f.1.len() as u64).sum())?;
    pace(1.0);
    Ok(())
}

/// The packed files: per file a u32 name length, the name, a u64 data length, the data (all xz-compressed).
fn unpack() -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    if PAYLOAD.is_empty() {
        return Ok(vec![]);
    }
    let raw = {
        use std::io::Read;
        let mut raw = vec![];
        lzma_rust2::XzReader::new(PAYLOAD, false).read_to_end(&mut raw).map_err(|e| anyhow::anyhow!("The installer is damaged ({e})."))?;
        raw
    };
    let mut out = vec![];
    let mut at = 0usize;
    let bad = || anyhow::anyhow!("The installer is damaged.");
    while at < raw.len() {
        let n = u32::from_le_bytes(raw.get(at..at + 4).ok_or_else(bad)?.try_into()?) as usize;
        at += 4;
        let name = String::from_utf8(raw.get(at..at + n).ok_or_else(bad)?.to_vec())?;
        at += n;
        let len = u64::from_le_bytes(raw.get(at..at + 8).ok_or_else(bad)?.try_into()?) as usize;
        at += 8;
        out.push((name, raw.get(at..at + len).ok_or_else(bad)?.to_vec()));
        at += len;
    }
    Ok(out)
}

/// What an earlier install chose, so an update keeps it.
struct Existing {
    folder: String,
    desktop: bool,
    autostart: bool,
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    pub fn existing() -> Existing {
        Existing { folder: "~/.local/share/hearth-live-messenger".into(), desktop: true, autostart: false }
    }
    pub fn write_app(_folder: &str, _files: &[(String, Vec<u8>)], report: &dyn Fn(f32)) -> anyhow::Result<()> {
        for i in 0..=20 {
            report(i as f32 / 20.0);
        }
        Ok(())
    }
    pub fn register(_c: &Choice, _size: u64) -> anyhow::Result<()> {
        Ok(())
    }
    pub fn launch(_folder: &str) {}
    pub fn wait_for(_pid: u32) {}
    pub fn close_running() {}
    pub fn exclude_from_defender(_folder: &str) {}
    pub fn warm_up(_folder: &str, report: &dyn Fn(f32)) {
        report(1.0);
    }
    pub fn uninstall() -> anyhow::Result<()> {
        Ok(())
    }
    pub fn remove_self_later() {}
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use winreg::enums::*;
    use winreg::RegKey;

    const EXE: &str = "Hearth Live Messenger.exe";
    const UNINSTALLER: &str = "Uninstall Hearth.exe";
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HearthLiveMessenger";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_NAME: &str = "Hearth Live Messenger";
    const LINK: &str = "Hearth Live Messenger.lnk";
    const DETACHED: u32 = 0x0000_0008 | 0x0800_0000; // DETACHED_PROCESS | CREATE_NO_WINDOW

    fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    fn default_folder() -> String {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
        base.join("Programs").join("Hearth").to_string_lossy().into_owned()
    }

    pub fn existing() -> Existing {
        let key = hkcu().open_subkey(KEY).ok();
        let folder = key
            .as_ref()
            .and_then(|k| k.get_value::<String, _>("InstallLocation").ok())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_folder);
        let desktop = key
            .as_ref()
            .map(|k| k.get_value::<String, _>("DesktopLink").map(|p| !p.is_empty()).unwrap_or(false))
            .unwrap_or(true);
        let autostart =
            hkcu().open_subkey(RUN).ok().and_then(|k| k.get_value::<String, _>(RUN_NAME).ok()).is_some();
        Existing { folder, desktop, autostart }
    }

    fn start_menu() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"))
    }

    pub fn write_app(folder: &str, files: &[(String, Vec<u8>)], report: &dyn Fn(f32)) -> anyhow::Result<()> {
        let dir = Path::new(folder);
        std::fs::create_dir_all(dir).map_err(|e| anyhow::anyhow!("Can't use that folder ({e})."))?;
        // leftovers from an update made while Hearth was running
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                if e.path().extension().is_some_and(|x| x == "old") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let total: usize = files.iter().map(|f| f.1.len()).sum::<usize>().max(1);
        let mut done = 0usize;
        for (name, data) in files {
            let target = dir.join(name);
            // a running exe can't be overwritten but can be renamed
            if target.exists() && std::fs::remove_file(&target).is_err() {
                let old = dir.join(format!("{name}.{}.old", std::process::id()));
                std::fs::rename(&target, &old).map_err(|_| anyhow::anyhow!("Hearth is still open. Close it and try again."))?;
            }
            let tmp = dir.join(format!("{name}.part"));
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&tmp)?;
                for part in data.chunks(1 << 20) {
                    f.write_all(part)?;
                    done += part.len();
                    report(done as f32 / total as f32);
                }
                f.sync_all()?;
            }
            std::fs::rename(&tmp, &target)?;
        }
        // this exe becomes the uninstaller
        if let Ok(me) = std::env::current_exe() {
            let target = dir.join(UNINSTALLER);
            if me != target {
                let _ = std::fs::copy(&me, &target);
            }
        }
        Ok(())
    }

    /// Hearth's app id (the app sets the same on its windows): a shortcut that carries it shares the taskbar
    /// button with the running app, so clicking the pinned icon brings Hearth forward instead of a second button.
    const AUMID: &str = "Hearth.LiveMessenger";

    fn link(target: &Path, at: &Path) -> anyhow::Result<()> {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
        use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        if let Some(p) = at.parent() {
            std::fs::create_dir_all(p)?;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            sl.SetPath(&HSTRING::from(target.as_os_str()))?;
            if let Some(dir) = target.parent() {
                sl.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
            }
            sl.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
            let ps: IPropertyStore = sl.cast()?;
            ps.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(AUMID))?;
            ps.Commit()?;
            let pf: IPersistFile = sl.cast()?;
            pf.Save(&HSTRING::from(at.as_os_str()), true)?;
        }
        Ok(())
    }

    /// A Hearth icon already pinned to the taskbar (pinned before shortcuts carried the app id): give it the id too.
    fn fix_pinned(exe: &Path) {
        let Some(dir) = dirs::data_dir().map(|d| d.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")) else { return };
        for name in [LINK, "Hearth.lnk"] {
            let p = dir.join(name);
            // only our own pin: the older Windows client's pin can have the same name
            // (a pin made from a running window points at hearth-app.exe itself)
            let app = exe.with_file_name("hearth-app.exe");
            if p.exists() && link_target(&p).is_some_and(|t| t.eq_ignore_ascii_case(&exe.to_string_lossy()) || t.eq_ignore_ascii_case(&app.to_string_lossy())) {
                let _ = link(exe, &p);
            }
        }
    }

    fn link_target(at: &Path) -> Option<String> {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let pf: IPersistFile = sl.cast().ok()?;
            pf.Load(&HSTRING::from(at.as_os_str()), STGM_READ).ok()?;
            let mut buf = [0u16; 1024];
            sl.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..n]))
        }
    }

    pub fn register(c: &Choice, size: u64) -> anyhow::Result<()> {
        let dir = Path::new(&c.folder);
        let exe = dir.join(EXE);
        let (key, _) = hkcu().create_subkey(KEY)?;
        let old_desktop: String = key.get_value("DesktopLink").unwrap_or_default();

        if let Some(sm) = start_menu() {
            let _ = link(&exe, &sm.join(LINK));
        }
        fix_pinned(&exe);
        // desktop shortcut: don't overwrite one that isn't ours (the older Windows client uses the same name)
        let mut desktop_link = String::new();
        if let Some(desk) = dirs::desktop_dir() {
            let plain = desk.join(LINK);
            let path = if !old_desktop.is_empty() {
                PathBuf::from(&old_desktop)
            } else if plain.exists() {
                desk.join("Hearth.lnk")
            } else {
                plain
            };
            if c.desktop {
                if link(&exe, &path).is_ok() {
                    desktop_link = path.to_string_lossy().into_owned();
                }
            } else if !old_desktop.is_empty() {
                let _ = std::fs::remove_file(&old_desktop);
            }
        }

        let (run, _) = hkcu().create_subkey(RUN)?;
        if c.autostart {
            run.set_value(RUN_NAME, &format!("\"{}\"", exe.display()))?;
        } else {
            let _ = run.delete_value(RUN_NAME);
        }

        let uninst = dir.join(UNINSTALLER);
        key.set_value("DisplayName", &"Hearth Live Messenger")?;
        key.set_value("DisplayVersion", &VERSION)?;
        key.set_value("Publisher", &"Hearth")?;
        key.set_value("DisplayIcon", &exe.to_string_lossy().into_owned())?;
        key.set_value("InstallLocation", &c.folder)?;
        key.set_value("UninstallString", &format!("\"{}\" --uninstall", uninst.display()))?;
        key.set_value("DesktopLink", &desktop_link)?;
        key.set_value("NoModify", &1u32)?;
        key.set_value("NoRepair", &1u32)?;
        key.set_value("EstimatedSize", &((size / 1024) as u32))?;
        refresh_icons();
        Ok(())
    }

    /// Windows keeps icons by file name, so after an update the shortcuts and the taskbar would go on showing the old
    /// version's icon: ask Explorer to read them again.
    fn refresh_icons() {
        use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_FLUSHNOWAIT, SHCNF_IDLIST};
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST | SHCNF_FLUSHNOWAIT, None, None) };
    }

    /// Only one Hearth runs, and its files can't be replaced while it does: ask it to quit (it leaves a call
    /// cleanly), and end it if it is still there after five seconds. Only hearth-app.exe: the older Windows client's
    /// exe can share the launcher's name.
    pub fn close_running() {
        use std::io::{BufRead, BufReader, Write};
        let running = || {
            std::process::Command::new("tasklist")
                .args(["/FI", "IMAGENAME eq hearth-app.exe", "/NH"])
                .creation_flags(0x0800_0000)
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("hearth-app.exe"))
                .unwrap_or(false)
        };
        if !running() {
            return;
        }
        let port = dirs::data_dir()
            .map(|d| d.join("Hearth Live Messenger").join("data").join("instance.port"))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<u16>().ok());
        if let Some(port) = port {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            if let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = s.write_all(b"quit\n");
                let _ = BufReader::new(&s).read_line(&mut String::new());
            }
        }
        let start = Instant::now();
        while running() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(250));
        }
        if running() {
            let _ = std::process::Command::new("taskkill").args(["/F", "/T", "/IM", "hearth-app.exe"]).creation_flags(0x0800_0000).status();
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// Run the new exes once (they quit at once with --warmup) so Windows' antivirus scans them now, while the
    /// hearth fills, instead of holding up the first start for 15 s or more. At most a minute.
    pub fn warm_up(folder: &str, report: &dyn Fn(f32)) {
        let started = Instant::now();
        // the fill creeps on while the scan runs (no way to know how long it takes), then jumps to the end
        let creep = || report(1.0 - (-started.elapsed().as_secs_f32() / 8.0).exp());
        for name in [EXE, "hearth-app.exe"] {
            let exe = Path::new(folder).join(name);
            if !exe.exists() {
                continue;
            }
            if let Ok(mut c) = std::process::Command::new(&exe).arg("--warmup").creation_flags(0x0800_0000).spawn() {
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(60) {
                    if !matches!(c.try_wait(), Ok(None)) {
                        break;
                    }
                    creep();
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        report(1.0);
    }

    const EXCLUDED: &str = "DefenderExclusion";

    /// Run this installer again as administrator (the one Windows admin prompt, showing Hearth's installer, not
    /// PowerShell) with `args`, and wait. True when it succeeded.
    fn elevated_self(args: &str) -> bool {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
        use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
        let Ok(me) = std::env::current_exe() else { return false };
        let verb = HSTRING::from("runas");
        let file = HSTRING::from(me.as_os_str());
        let params = HSTRING::from(args);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            // declining the prompt fails here
            if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
                return false;
            }
            WaitForSingleObject(info.hProcess, INFINITE);
            let mut code = 1u32;
            let ok = GetExitCodeProcess(info.hProcess, &mut code).is_ok() && code == 0;
            let _ = CloseHandle(info.hProcess);
            ok
        }
    }

    /// Defender's own API (WMI, ROOT\\Microsoft\\Windows\\Defender, MSFT_MpPreference.Add / .Remove with
    /// ExclusionPath), as `Add-MpPreference` does underneath. Needs administrator: runs in the elevated copy.
    pub fn defender_exclusion(method: &str, folder: &str) -> windows::core::Result<()> {
        use windows::core::{BSTR, PCWSTR, HSTRING};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
            EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
        };
        use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
        use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
        use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_BSTR};
        use windows::Win32::System::Wmi::{IWbemClassObject, IWbemLocator, WbemLocator, WBEM_FLAG_RETURN_WBEM_COMPLETE, WBEM_GENERIC_FLAG_TYPE};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = CoInitializeSecurity(None, -1, None, None, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE, None);
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let svc = loc.ConnectServer(&BSTR::from("ROOT\\Microsoft\\Windows\\Defender"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
            CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let class_name = BSTR::from("MSFT_MpPreference");
            let mut class: Option<IWbemClassObject> = None;
            svc.GetObject(&class_name, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut class), None)?;
            let class = class.ok_or_else(windows::core::Error::empty)?;
            let mut in_def: Option<IWbemClassObject> = None;
            let m = HSTRING::from(method);
            class.GetMethod(PCWSTR(m.as_ptr()), 0, &mut in_def, std::ptr::null_mut())?;
            let params = in_def.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;
            // ExclusionPath is a string array
            let sa = SafeArrayCreateVector(VT_BSTR, 0, 1);
            let path = BSTR::from(folder);
            SafeArrayPutElement(sa, &0i32, path.as_ptr() as *const core::ffi::c_void)?;
            let mut v = VARIANT::default();
            (*v.Anonymous.Anonymous).vt = VT_ARRAY | VT_BSTR;
            (*v.Anonymous.Anonymous).Anonymous.parray = sa;
            let name = HSTRING::from("ExclusionPath");
            params.Put(PCWSTR(name.as_ptr()), 0, &v, 0)?;
            svc.ExecMethod(&class_name, &BSTR::from(method), WBEM_GENERIC_FLAG_TYPE(0), None, &params, None, None)?;
        }
        Ok(())
    }

    /// Ask once (the admin prompt) for a Defender exclusion of the install folder; remembered per folder so updates
    /// don't ask again. Declined or blocked: nothing changes and the install-time scan covers it.
    pub fn exclude_from_defender(folder: &str) {
        let Ok((key, _)) = hkcu().create_subkey(r"Software\Hearth Live Messenger") else { return };
        if key.get_value::<String, _>(EXCLUDED).is_ok_and(|f| f.eq_ignore_ascii_case(folder)) {
            return;
        }
        if elevated_self(&format!("--defender=Add \"{folder}\"")) {
            let _ = key.set_value(EXCLUDED, &folder.to_string());
        }
    }

    /// The uninstaller takes the exclusion away again (another admin prompt), if the install added one.
    fn remove_defender_exclusion() {
        let Ok(key) = hkcu().open_subkey_with_flags(r"Software\Hearth Live Messenger", KEY_ALL_ACCESS) else { return };
        let Ok(folder) = key.get_value::<String, _>(EXCLUDED) else { return };
        if elevated_self(&format!("--defender=Remove \"{folder}\"")) {
            let _ = key.delete_value(EXCLUDED);
        }
    }

    /// Wait (at most 20 s) for the app that started the update to close.
    pub fn wait_for(pid: u32) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, 20_000);
                CloseHandle(h);
            }
        }
    }

    pub fn launch(folder: &str) {
        let exe = Path::new(folder).join(EXE);
        let _ = std::process::Command::new(&exe).current_dir(folder).creation_flags(DETACHED).spawn();
    }

    pub fn uninstall() -> anyhow::Result<()> {
        let Ok(key) = hkcu().open_subkey(KEY) else { return Ok(()) };
        let folder: String = key.get_value("InstallLocation").unwrap_or_default();
        let desktop: String = key.get_value("DesktopLink").unwrap_or_default();
        close_running();
        if !folder.is_empty() {
            for name in ["hearth-app.exe", EXE, "hearthmedia.dll", "hearthmedia-licenses.txt"] {
                let f = Path::new(&folder).join(name);
                if f.exists() && std::fs::remove_file(&f).is_err() {
                    anyhow::bail!("Hearth is still open. Close it and try again.");
                }
            }
        }
        if !desktop.is_empty() {
            let _ = std::fs::remove_file(&desktop);
        }
        if let Some(sm) = start_menu() {
            let _ = std::fs::remove_file(sm.join(LINK));
        }
        if let Ok(run) = hkcu().open_subkey_with_flags(RUN, KEY_WRITE) {
            let _ = run.delete_value(RUN_NAME);
        }
        let _ = hkcu().delete_subkey_all(KEY);
        remove_defender_exclusion();
        Ok(())
    }

    /// The uninstaller can't delete itself while running: a hidden cmd waits a moment, then removes it and the folder
    /// (only if empty of anything else).
    pub fn remove_self_later() {
        let Ok(me) = std::env::current_exe() else { return };
        if me.file_name().is_none_or(|n| n != UNINSTALLER) {
            return;
        }
        let Some(dir) = me.parent() else { return };
        let script = format!(
            "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & del /f /q \"{}\\*.old\" & rmdir \"{}\"",
            me.display(),
            dir.display(),
            dir.display()
        );
        let _ = std::process::Command::new("cmd").args(["/C", &script]).creation_flags(DETACHED).spawn();
    }
}

#[cfg(test)]
mod tests {
    // run with HEARTH_PAYLOAD and HEARTH_LAUNCHER set to check the packing round-trips
    #[test]
    fn unpacks() {
        let files = super::unpack().unwrap();
        for (name, data) in &files {
            println!("{name}: {} bytes", data.len());
        }
        if !super::PAYLOAD.is_empty() {
            assert_eq!(files.len(), 4);
            assert_eq!(files[1].0, "Hearth Live Messenger.exe");
            assert_eq!(files[2].0, "hearthmedia.dll");
        }
    }
}
