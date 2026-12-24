//! Built-in updates, as Hearth Live Messenger for Android does them: the newest `desktop-v…` release on GitHub is checked at start and
//! every hour; a newer one is offered in a popup (or a notification while Hearth sits in the tray), downloaded with
//! a progress bar and installed: Windows runs the Hearth installer quietly (`--update`), an AppImage replaces
//! itself, the Arch package goes through `pkexec pacman -U`. Hearth then starts again. Anything else (a build run
//! from a folder) opens the release page instead.
use crate::app::{ui, App};
use crate::MainState;
use parking_lot::Mutex;
use slint::ComponentHandle;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The popup's key in the app's one dialog.
pub const KEY: &str = "update";
const REPO: &str = "modnite/hearth-live-messenger";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// The file for this install (empty for a manual install).
    pub url: String,
    pub name: String,
    pub size: u64,
    pub page: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Windows,
    AppImage,
    Arch,
    Manual,
}

static AVAILABLE: Mutex<Option<Release>> = Mutex::new(None);
static OFFERED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static STATUS: Mutex<String> = Mutex::new(String::new());
static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static CHECKING: AtomicBool = AtomicBool::new(false);

/// How this copy of Hearth was installed, which says what to download and how to put it in place.
pub fn kind() -> Kind {
    if cfg!(windows) {
        return Kind::Windows;
    }
    let exe = std::env::current_exe().unwrap_or_default();
    // Another AppImage (a terminal, say) that started this Hearth leaves these variables behind too: the program has to be in it.
    let inside = std::env::var_os("APPDIR").filter(|d| !d.is_empty()).is_some_and(|d| exe.starts_with(d));
    if inside && std::env::var_os("APPIMAGE").is_some_and(|p| Path::new(&p).is_file()) {
        return Kind::AppImage;
    }
    if exe.starts_with("/usr/") && Path::new("/usr/bin/pacman").exists() {
        return Kind::Arch;
    }
    Kind::Manual
}

/// "desktop-v2.1.3", "v2.1.3" and "2.1.3-1" are all [2, 1, 3].
fn parse(v: &str) -> Vec<u32> {
    let v = v.trim().trim_start_matches("desktop-").trim_start_matches(['v', 'V']);
    v.split('-').next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse(latest), parse(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// The newest desktop release in GitHub's list that has a file for this kind of install. The repository also holds
/// Android releases, so only `desktop-v…` tags count; drafts and prereleases are skipped.
pub fn newest(json: &str, kind: Kind) -> Option<Release> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    list.iter()
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            if !tag.starts_with("desktop-v") || r["draft"].as_bool() == Some(true) || r["prerelease"].as_bool() == Some(true) {
                return None;
            }
            let wanted = |n: &str| match kind {
                Kind::Windows => n.ends_with("Setup.exe"),
                Kind::AppImage => n.ends_with(".AppImage"),
                Kind::Arch => n.ends_with(".pkg.tar.zst"),
                Kind::Manual => false,
            };
            let asset = r["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(wanted)));
            if asset.is_none() && kind != Kind::Manual {
                return None;
            }
            Some(Release {
                version: tag.trim_start_matches("desktop-v").to_string(),
                notes: r["body"].as_str().unwrap_or("").trim().to_string(),
                url: asset.and_then(|a| a["browser_download_url"].as_str()).unwrap_or("").to_string(),
                name: asset.and_then(|a| a["name"].as_str()).unwrap_or("").to_string(),
                size: asset.and_then(|a| a["size"].as_u64()).unwrap_or(0),
                page: r["html_url"].as_str().unwrap_or("").to_string(),
            })
        })
        .reduce(|a, b| if is_newer(&b.version, &a.version) { b } else { a })
}

/// The newer version that is ready, if any.
pub fn available() -> Option<String> {
    AVAILABLE.lock().as_ref().map(|r| r.version.clone())
}

/// The About page's row while nothing newer is known.
pub fn status() -> String {
    let s = STATUS.lock().clone();
    if s.is_empty() { "Check for updates".into() } else { s }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent(format!("Hearth-Live-Messenger/{CURRENT}")).build().unwrap_or_default()
}

async fn fetch() -> anyhow::Result<Option<Release>> {
    let r = client()
        .get(format!("https://api.github.com/repos/{REPO}/releases?per_page=30"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if !r.status().is_success() {
        anyhow::bail!("GitHub answered {}", r.status().as_u16());
    }
    let body = r.text().await?;
    Ok(newest(&body, kind()).filter(|r| is_newer(&r.version, CURRENT)))
}

/// Check at start (after the window settles) and then every hour, quietly.
pub fn start(_app: &Rc<App>) {
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        loop {
            check(false).await;
            tokio::time::sleep(std::time::Duration::from_secs(60 * 60)).await;
        }
    });
}

/// The About page's Check button.
pub fn check_now() {
    tokio::spawn(check(true));
}

async fn check(asked: bool) {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    if asked {
        *STATUS.lock() = "Checking…".into();
        ui(refresh_options);
    }
    let result = fetch().await;
    CHECKING.store(false, Ordering::SeqCst);
    match result {
        Ok(found) => {
            *STATUS.lock() = if asked && found.is_none() { "You have the latest version".into() } else { String::new() };
            let changed = *AVAILABLE.lock() != found;
            *AVAILABLE.lock() = found.clone();
            ui(move |app| {
                refresh_options(app);
                if found.is_some() && (changed || asked) {
                    announce(app, asked);
                }
            });
        }
        Err(e) => {
            log::warn!("update check failed: {e}");
            if asked {
                *STATUS.lock() = "Could not check for updates".into();
                ui(refresh_options);
            }
        }
    }
}

fn refresh_options(app: &Rc<App>) {
    if let Some(o) = app.options.borrow().clone() {
        if o.win.get_page() == crate::options::ABOUT {
            o.refresh(app);
        }
    }
}

/// A newer version was found: the popup when the contact list is showing, else a notification (once per version,
/// when "Tell me about updates" is on).
fn announce(app: &Rc<App>, asked: bool) {
    let Some(r) = AVAILABLE.lock().clone() else { return };
    if asked || app.main.window().is_visible() {
        offer(app, asked);
        return;
    }
    let mut p = app.prefs.borrow_mut();
    if p.update_notify && p.update_notified != r.version {
        p.update_notified = r.version.clone();
        p.save();
        crate::notify::update(&r.version);
    }
}

/// Show the update popup. Without `force` it shows once per version per run, and never over another popup.
pub fn offer(app: &Rc<App>, force: bool) {
    let Some(r) = AVAILABLE.lock().clone() else { return };
    let s = app.main.global::<MainState>();
    if s.get_dialog_open() && s.get_dialog_key() == KEY {
        app.show_main();
        return;
    }
    {
        let mut offered = OFFERED.lock();
        let offered = offered.get_or_insert_with(HashSet::new);
        if !force && (offered.contains(&r.version) || s.get_dialog_open()) {
            return;
        }
        offered.insert(r.version.clone());
    }
    app.prompt(KEY, &format!("Hearth {} is available", r.version), &body(&r), "", "", "Update");
    s.set_dialog_cancel("Later".into());
    if force {
        app.show_main();
    }
}

/// The popup's text: the release notes and the download's size, as on Android.
fn body(r: &Release) -> String {
    let mut body: String = r.notes.chars().take(600).collect();
    if r.size > 0 {
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(&format!("Download: {:.0} MB", r.size as f64 / 1_048_576.0));
    }
    body
}

/// The popup's Update: download with the bar, then put the new version in place and start it.
pub fn install(app: &Rc<App>) {
    let Some(r) = AVAILABLE.lock().clone() else { return };
    let s = app.main.global::<MainState>();
    if kind() == Kind::Manual || r.url.is_empty() {
        crate::files::open(&r.page);
        s.set_dialog_open(false);
        return;
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    CANCEL.store(false, Ordering::SeqCst);
    s.set_dialog_error(Default::default());
    s.set_dialog_progress(0.0);
    s.set_dialog_body("Downloading 0%".into());
    s.set_dialog_cancel("Cancel".into());
    tokio::spawn(async move {
        let result = async {
            let file = download(&r).await?;
            put_in_place(&file).await
        }
        .await;
        BUSY.store(false, Ordering::SeqCst);
        ui(move |app| match result {
            Ok(()) => app.exit(),
            Err(e) => {
                let s = app.main.global::<MainState>();
                if CANCEL.load(Ordering::SeqCst) || s.get_dialog_key() != KEY {
                    return;
                }
                log::warn!("update failed: {e}");
                s.set_dialog_progress(-2.0);
                s.set_dialog_body(body(&r).into());
                s.set_dialog_cancel("Later".into());
                s.set_dialog_error(e.to_string().into());
                s.set_dialog_open(true);
            }
        });
    });
}

/// Where the download goes: next to the AppImage (so the swap is a rename on one disk), else the temp folder. A package that the
/// administrator is going to install must not lie where anybody can put another one in its place.
fn target(r: &Release) -> anyhow::Result<PathBuf> {
    let dir = match kind() {
        Kind::AppImage => PathBuf::from(std::env::var_os("APPIMAGE").unwrap_or_default())
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| anyhow::anyhow!("Can't find the AppImage's folder"))?,
        Kind::Arch => hearth_core::store::data_dir().join("update"),
        _ => std::env::temp_dir().join("hearth-update"),
    };
    std::fs::create_dir_all(&dir)?;
    let name = match kind() {
        Kind::AppImage => format!(".{}.new", r.name),
        _ => r.name.clone(),
    };
    Ok(dir.join(name))
}

async fn download(r: &Release) -> anyhow::Result<PathBuf> {
    use std::io::Write;
    let file = target(r)?;
    let part = file.with_extension("part");
    let mut resp = client().get(&r.url).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("The download failed ({})", resp.status().as_u16());
    }
    let total = resp.content_length().filter(|n| *n > 0).unwrap_or(r.size).max(1);
    let mut out = std::fs::File::create(&part).map_err(|e| match (kind(), part.parent()) {
        (Kind::AppImage, Some(dir)) => anyhow::anyhow!("Hearth can't be replaced in {} ({e}). Move it to a folder of yours and try again.", dir.display()),
        _ => e.into(),
    })?;
    let mut done = 0u64;
    let mut shown = -1i32;
    while let Some(chunk) = resp.chunk().await? {
        if CANCEL.load(Ordering::SeqCst) {
            drop(out);
            let _ = std::fs::remove_file(&part);
            anyhow::bail!("cancelled");
        }
        out.write_all(&chunk)?;
        done += chunk.len() as u64;
        let pct = ((done as f64 / total as f64) * 100.0).min(100.0) as i32;
        if pct != shown {
            shown = pct;
            ui(move |app| {
                let s = app.main.global::<MainState>();
                // closing the popup (Cancel, Escape, a click outside) stops the download
                if !s.get_dialog_open() || s.get_dialog_key() != KEY {
                    CANCEL.store(true, Ordering::SeqCst);
                    return;
                }
                s.set_dialog_progress(pct as f32 / 100.0);
                s.set_dialog_body(format!("Downloading {pct}%").into());
            });
        }
    }
    out.sync_all()?;
    drop(out);
    if r.size > 0 && done != r.size {
        let _ = std::fs::remove_file(&part);
        anyhow::bail!("The download was incomplete");
    }
    std::fs::rename(&part, &file)?;
    ui(|app| app.main.global::<MainState>().set_dialog_body("Installing…".into()));
    Ok(file)
}

/// Install the downloaded file and start the new Hearth (Windows: the installer starts it once this one closes).
async fn put_in_place(file: &Path) -> anyhow::Result<()> {
    match kind() {
        Kind::Windows => {
            let _ = file;
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                std::process::Command::new(file)
                    .arg("--update")
                    .arg(format!("--wait={}", std::process::id()))
                    .creation_flags(0x0000_0008 | 0x0000_0200) // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
                    .spawn()?;
            }
            Ok(())
        }
        #[cfg(unix)]
        Kind::AppImage => {
            use std::os::unix::fs::PermissionsExt;
            let app = PathBuf::from(std::env::var_os("APPIMAGE").unwrap_or_default());
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
            std::fs::rename(file, &app).map_err(|e| anyhow::anyhow!("Can't replace the AppImage ({e})"))?;
            restart(&app)
        }
        #[cfg(unix)]
        Kind::Arch => {
            let f = file.to_path_buf();
            let o = tokio::task::spawn_blocking(move || {
                std::process::Command::new("pkexec").args(["pacman", "-U", "--noconfirm"]).arg(&f).stdin(std::process::Stdio::null()).output()
            })
            .await?;
            let (code, said) = match &o {
                Ok(o) => (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned()),
                Err(_) => (127, String::new()), // no pkexec
            };
            if let Some(why) = not_installed(code, &said, Path::new("/var/lib/pacman/db.lck").exists(), file) {
                if code != 127 {
                    let _ = std::fs::remove_file(file);
                }
                anyhow::bail!(why);
            }
            let _ = std::fs::remove_file(file);
            restart(Path::new("/usr/bin/hearth-live-messenger"))
        }
        _ => Ok(()),
    }
}

/// What went wrong when `pkexec pacman -U` ended with `code`, `None` when nothing did.
#[allow(dead_code)]
fn not_installed(code: i32, said: &str, locked: bool, file: &Path) -> Option<String> {
    match code {
        0 => None,
        126 => Some("The package wasn't installed".into()),
        // not allowed, or nothing here can ask for the password (no polkit agent running)
        127 => Some(format!("Hearth can't ask for your password here. Install it with: sudo pacman -U \"{}\"", file.display())),
        _ if locked => Some("Another package manager is running. Try again when it has finished.".into()),
        _ => {
            let why = said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            Some(format!("The package wasn't installed. {why}").trim_end().into())
        }
    }
}

/// Start `exe` once this Hearth has quit (a second one would only bring this one to the front and leave).
#[cfg(unix)]
fn restart(exe: &Path) -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    std::process::Command::new("sh")
        .args(["-c", "n=0; while kill -0 \"$1\" 2>/dev/null && [ $n -lt 100 ]; do sleep 0.1; n=$((n+1)); done; exec \"$0\""])
        .arg(exe)
        .arg(std::process::id().to_string())
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .env_remove("HEARTH_READY_FILE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_not_installed() {
        let f = Path::new("/home/a/hearth.pkg.tar.zst");
        assert_eq!(not_installed(0, "", true, f), None);
        assert!(not_installed(127, "", false, f).unwrap().contains(r#"sudo pacman -U "/home/a/hearth.pkg.tar.zst""#));
        assert!(not_installed(1, "error: x", true, f).unwrap().starts_with("Another package manager"));
        assert!(not_installed(1, "error: one\nerror: two\n\n", false, f).unwrap().ends_with("error: two"));
    }

    #[cfg(unix)]
    #[test]
    fn restarts() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("hearth restart {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, out) = (d.join("new hearth"), d.join("out"));
        std::fs::write(&exe, format!("#!/bin/sh\necho started > '{}'\n", out.display())).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        restart(&exe).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(!out.exists(), "waits for this process");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn versions() {
        assert!(is_newer("desktop-v2.1.3", "2.1.2"));
        assert!(is_newer("2.10.0", "2.9.9"));
        assert!(!is_newer("2.1.2", "2.1.2"));
        assert!(!is_newer("2.1.1", "2.1.2"));
        assert!(is_newer("2.2", "2.1.9"));
    }

    #[test]
    fn picks_desktop_asset() {
        let json = r#"[
          {"tag_name":"android-v1.30.0","draft":false,"prerelease":false,"body":"","html_url":"a","assets":[{"name":"Hearth.apk","browser_download_url":"x","size":1}]},
          {"tag_name":"desktop-v2.1.2","draft":false,"prerelease":false,"body":"old","html_url":"p2","assets":[
             {"name":"Hearth-Live-Messenger-Setup.exe","browser_download_url":"w2","size":5},
             {"name":"Hearth-Live-Messenger-x86_64.AppImage","browser_download_url":"l2","size":6}]},
          {"tag_name":"desktop-v2.1.3","draft":false,"prerelease":false,"body":"new","html_url":"p3","assets":[
             {"name":"Hearth-Live-Messenger-Setup.exe","browser_download_url":"w3","size":7},
             {"name":"hearth-live-messenger-2.1.3-1-x86_64.pkg.tar.zst","browser_download_url":"a3","size":8}]},
          {"tag_name":"desktop-v2.2.0","draft":true,"prerelease":false,"body":"","html_url":"p4","assets":[]}
        ]"#;
        let w = newest(json, Kind::Windows).unwrap();
        assert_eq!((w.version.as_str(), w.url.as_str(), w.size), ("2.1.3", "w3", 7));
        // 2.1.3 has no AppImage: the newest that does is 2.1.2
        assert_eq!(newest(json, Kind::AppImage).unwrap().url, "l2");
        assert_eq!(newest(json, Kind::Arch).unwrap().url, "a3");
        assert_eq!(newest(json, Kind::Manual).unwrap().page, "p3");
    }
}
