//! Choosing, saving, opening and dropping files. Windows does most of this by itself; on Linux it goes through the desktop's
//! file portal, or through zenity or kdialog where the desktop has no file portal (sway, Hyprland and plain window managers).
#[cfg(target_os = "linux")]
use crate::app::ui;
use std::path::PathBuf;

/// Opens a link, file or folder with the system's app for it. Starting that app can take a moment, so not on the caller's thread.
pub fn open(what: impl AsRef<std::ffi::OsStr>) {
    let what = what.as_ref().to_os_string();
    #[cfg(windows)]
    let _ = open::that_detached(what);
    #[cfg(not(windows))]
    std::thread::spawn(move || {
        if let Err(e) = open::that_detached(&what) {
            log::warn!("open {}: {e}", what.to_string_lossy());
        }
    });
}

/// What a file dialog is asked for.
#[derive(Clone, Default)]
pub struct Ask {
    pub title: &'static str,
    /// What the filter is called, and the endings it lets through.
    pub kinds: (&'static str, &'static [&'static str]),
}

pub async fn pick(ask: Ask) -> Option<PathBuf> {
    pick_some(ask, false).await.pop()
}

pub async fn pick_many(ask: Ask) -> Vec<PathBuf> {
    pick_some(ask, true).await
}

fn dialog(ask: &Ask) -> rfd::AsyncFileDialog {
    let mut d = rfd::AsyncFileDialog::new();
    if !ask.title.is_empty() {
        d = d.set_title(ask.title);
    }
    if !ask.kinds.1.is_empty() {
        #[cfg(target_os = "linux")]
        {
            d = d.add_filter(ask.kinds.0, &any_case(ask.kinds.1));
        }
        #[cfg(not(target_os = "linux"))]
        {
            d = d.add_filter(ask.kinds.0, ask.kinds.1);
        }
    }
    d
}

#[cfg(not(target_os = "linux"))]
async fn pick_some(ask: Ask, many: bool) -> Vec<PathBuf> {
    let d = dialog(&ask);
    let l = if many { d.pick_files().await } else { d.pick_file().await.map(|f| vec![f]) };
    l.unwrap_or_default().iter().map(|f| f.path().to_path_buf()).collect()
}

#[cfg(not(target_os = "linux"))]
pub async fn save(name: &str, ask: Ask) -> Option<PathBuf> {
    dialog(&ask).set_file_name(name).save_file().await.map(|f| f.path().to_path_buf())
}

#[cfg(target_os = "linux")]
async fn pick_some(ask: Ask, many: bool) -> Vec<PathBuf> {
    let from = last_folder("open");
    let l = if portal().await {
        let mut d = dialog(&ask);
        if let Some(f) = &from {
            d = d.set_directory(f);
        }
        let d = over_window(d).await;
        let l = if many { d.pick_files().await } else { d.pick_file().await.map(|f| vec![f]) };
        l.unwrap_or_default().iter().map(|f| f.path().to_path_buf()).collect()
    } else {
        let from = from.or_else(home).unwrap_or_default();
        program(ask, from, if many { Way::Many } else { Way::One }).await
    };
    keep_folder("open", l.first());
    l
}

#[cfg(target_os = "linux")]
pub async fn save(name: &str, ask: Ask) -> Option<PathBuf> {
    let to = last_folder("save").or_else(hearth_core::store::downloads_dir).or_else(home).unwrap_or_default();
    let file = if portal().await {
        over_window(dialog(&ask).set_file_name(name).set_directory(&to)).await.save_file().await.map(|f| f.path().to_path_buf())
    } else {
        program(ask, to.join(name), Way::Save).await.pop()
    };
    keep_folder("save", file.as_ref());
    file
}

/// Filters are case-sensitive on Linux, and cameras write "IMG_0001.JPG".
#[cfg(target_os = "linux")]
fn any_case(ends: &[&str]) -> Vec<String> {
    ends.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect()
}

#[cfg(target_os = "linux")]
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// The folder the last dialog of this kind ended in, as Windows remembers it.
#[cfg(target_os = "linux")]
fn last_folder(kind: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let b = std::fs::read(hearth_core::store::data_dir().join(format!("last-{kind}-folder"))).ok()?;
    Some(PathBuf::from(std::ffi::OsString::from_vec(b))).filter(|p| p.is_dir())
}

#[cfg(target_os = "linux")]
fn keep_folder(kind: &str, file: Option<&PathBuf>) {
    use std::os::unix::ffi::OsStrExt;
    if let Some(dir) = file.and_then(|f| f.parent()) {
        let _ = hearth_core::store::write_atomic(&hearth_core::store::data_dir().join(format!("last-{kind}-folder")), dir.as_os_str().as_bytes());
    }
}

/// The desktop has a file portal. One that is running without a file dialog behind it (only the wlroots part, on sway and Hyprland)
/// does not offer the interface.
#[cfg(target_os = "linux")]
async fn portal() -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let ask = || -> zbus::Result<bool> {
            let bus = zbus::blocking::Connection::session()?;
            let p = zbus::blocking::Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.FileChooser")?;
            Ok(p.get_property::<u32>("version")? > 0)
        };
        let _ = tx.send(ask().unwrap_or(false));
    });
    // the first question starts the portal, which can hang where it was set up badly
    tokio::time::timeout(std::time::Duration::from_secs(6), rx).await.is_ok_and(|r| r.unwrap_or(false))
}

/// Keeps the dialog above the window it was asked for in (GNOME would only say that a window is ready otherwise).
#[cfg(target_os = "linux")]
async fn over_window(d: rfd::AsyncFileDialog) -> rfd::AsyncFileDialog {
    use slint::winit_030::WinitWindowAccessor;
    use slint::ComponentHandle;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let plain = d.clone();
    let _ = slint::invoke_from_event_loop(move || {
        let over = |w: &slint::Window| w.with_winit_window(|w| w.has_focus().then(|| d.clone().set_parent(w))).flatten();
        let mut found = None;
        let mut look = |w: &slint::Window| found = found.take().or_else(|| over(w));
        CHATS.with_borrow(|l| l.iter().filter_map(|(w, _)| w.upgrade()).for_each(|w| look(w.window())));
        crate::viewer::with_window(&mut look);
        crate::send::with_windows(&mut look);
        if let Some(d) = found {
            let _ = tx.send(d);
            return;
        }
        ui(move |app| {
            let over = |w: &slint::Window| w.with_winit_window(|w| w.has_focus().then(|| d.clone().set_parent(w))).flatten();
            let found = over(app.main.window()).or_else(|| over(app.options.borrow().as_ref()?.win.window()));
            let _ = tx.send(found.unwrap_or(d));
        });
    });
    rx.await.unwrap_or(plain)
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq)]
enum Way {
    One,
    Many,
    Save,
}

/// zenity (GTK) or kdialog (KDE), whichever is there; the person is told when neither is.
#[cfg(target_os = "linux")]
async fn program(ask: Ask, start: PathBuf, way: Way) -> Vec<PathBuf> {
    let r = tokio::task::spawn_blocking(move || {
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
        for name in if kde { ["kdialog", "zenity"] } else { ["zenity", "kdialog"] } {
            let Ok(o) = std::process::Command::new(name).args(arguments(name, &ask, &start, way)).stdin(std::process::Stdio::null()).output() else { continue };
            return Some(paths(&o.stdout));
        }
        None
    })
    .await;
    match r {
        Ok(Some(l)) => l,
        _ => {
            ui(|app| app.alert("There is no file window", "Install xdg-desktop-portal-gtk, zenity or kdialog to choose files."));
            vec![]
        }
    }
}

#[cfg(target_os = "linux")]
fn arguments(name: &str, ask: &Ask, start: &std::path::Path, way: Way) -> Vec<std::ffi::OsString> {
    let globs = any_case(ask.kinds.1).iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
    let mut a: Vec<std::ffi::OsString> = vec![];
    if !ask.title.is_empty() {
        a.extend(["--title".into(), ask.title.into()]);
    }
    if name == "zenity" {
        a.push("--file-selection".into());
        match way {
            Way::One => {}
            Way::Many => a.extend(["--multiple".into(), "--separator=\n".into()]),
            Way::Save => a.extend(["--save".into(), "--confirm-overwrite".into()]),
        }
        // it opens the folder that the file it is given would be in
        let start = if way == Way::Save { start.into() } else { start.join(".none") };
        a.extend(["--filename".into(), start.into()]);
        if !globs.is_empty() {
            a.push(format!("--file-filter={} | {globs}", ask.kinds.0).into());
        }
    } else {
        if way == Way::Many {
            a.extend(["--multiple".into(), "--separate-output".into()]);
        }
        a.push(if way == Way::Save { "--getsavefilename" } else { "--getopenfilename" }.into());
        a.push(start.into());
        if !globs.is_empty() {
            a.push(format!("{} ({globs})", ask.kinds.0).into());
        }
    }
    a
}

/// One path a line, as both programs print them.
#[cfg(target_os = "linux")]
fn paths(out: &[u8]) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    out.split(|b| *b == b'\n').filter(|l| l.starts_with(b"/")).map(|l| std::ffi::OsStr::from_bytes(l).into()).collect()
}

thread_local! {
    /// The open chats, for files dropped on them.
    static CHATS: std::cell::RefCell<Vec<(slint::Weak<crate::ConversationWindow>, String)>> = const { std::cell::RefCell::new(vec![]) };
    /// Files of the drop that is arriving.
    static ARRIVING: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(vec![]) };
}

pub fn takes_drops(win: &crate::ConversationWindow, room: &str) {
    use slint::ComponentHandle;
    CHATS.with_borrow_mut(|l| {
        l.retain(|(w, _)| w.upgrade().is_some());
        l.push((win.as_weak(), room.into()));
    });
}

/// One file of a drop on Windows and X11: winit tells them one at a time (and has none on Wayland, see clipboard.rs).
pub fn drop_event(id: slint::winit_030::winit::window::WindowId, event: &slint::winit_030::winit::event::WindowEvent) {
    let slint::winit_030::winit::event::WindowEvent::DroppedFile(f) = event else { return };
    let first = ARRIVING.with_borrow_mut(|l| {
        l.push(f.clone());
        l.len() == 1
    });
    if first {
        slint::Timer::single_shot(std::time::Duration::from_millis(50), move || dropped(ARRIVING.take(), move |w| w.id() == id));
    }
}

/// Listens for dropped files on Windows; on Linux clipboard::wayland::Watch does it, as Slint takes only one listener.
#[cfg(windows)]
pub struct Drops;

#[cfg(windows)]
impl slint::winit_030::CustomApplicationHandler for Drops {
    fn window_event(
        &mut self,
        _: &slint::winit_030::winit::event_loop::ActiveEventLoop,
        id: slint::winit_030::winit::window::WindowId,
        _: Option<&slint::winit_030::winit::window::Window>,
        _: Option<&slint::Window>,
        event: &slint::winit_030::winit::event::WindowEvent,
    ) -> slint::winit_030::EventResult {
        drop_event(id, event);
        slint::winit_030::EventResult::Propagate
    }
}

/// Files dropped on the window that `is` picks: in a chat they open the send window, as the paperclip does, and in the
/// send window they join what waits there. From any thread.
pub fn dropped(files: Vec<PathBuf>, is: impl Fn(&slint::winit_030::winit::window::Window) -> bool + Send + 'static) {
    use slint::winit_030::WinitWindowAccessor;
    use slint::ComponentHandle;
    let _ = slint::invoke_from_event_loop(move || {
        let files: Vec<_> = files.into_iter().filter(|f| f.is_file()).collect();
        if crate::send::dropped(&files, &is) {
            return;
        }
        let chat = CHATS.with_borrow(|l| {
            let mut open = l.iter().filter_map(|(w, room)| Some((w.upgrade()?, room.clone())));
            open.find(|(w, _)| w.window().with_winit_window(&is) == Some(true))
        });
        let Some((win, room)) = chat.filter(|(w, _)| !w.get_blocked()) else { return };
        crate::send::open(&room, &win.get_peer_name(), crate::send::files(files), crate::prefs::Prefs::load().send_hd);
    });
}

/// The files of a dragged "text/uri-list".
#[cfg(target_os = "linux")]
pub fn from_uris(list: &str) -> Vec<PathBuf> {
    list.lines().filter(|l| l.starts_with("file:")).filter_map(|l| reqwest::Url::parse(l.trim()).ok()?.to_file_path().ok()).collect()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn uris() {
        let l = from_uris("# copied\r\nfile:///tmp/a%20b.png\r\nhttps://example.org/\r\nfile:///tmp/%C3%A9.txt\r\n");
        assert_eq!(l, [PathBuf::from("/tmp/a b.png"), PathBuf::from("/tmp/é.txt")]);
    }

    #[test]
    fn program_answers() {
        assert_eq!(paths(b"/tmp/a|b.png\n/tmp/c d.jpg\n"), [PathBuf::from("/tmp/a|b.png"), PathBuf::from("/tmp/c d.jpg")]);
        assert!(paths(b"").is_empty());
        let a = arguments("zenity", &Ask { title: "", kinds: ("Text", &["txt"]) }, std::path::Path::new("/tmp/x"), Way::One);
        assert_eq!(a.last().unwrap(), "--file-filter=Text | *.txt *.TXT");
    }
}
