//! Look and behaviour settings kept on this computer (the account's own settings live on the server).
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: i32,           // 0 Light, 1 Dark, 2 Black, 3 same as the computer (the default; a saved theme stays)
    pub accent: i32,
    pub accent_custom: String, // "#rrggbb" of the tenth swatch, "your colour" (accent 9)
    pub says: bool,           // "Name says:" lines in 1:1 chats
    pub tiles: bool,
    pub compact: bool,
    pub footer: bool,
    pub sounds: bool,         // notification chime and ringtone
    pub chat_sounds: bool,    // in a chat: arriving, sent, typing; nudge; call end
    pub notify: bool,
    pub notify_text: bool,    // notifications show the message (Android's "Show message text")
    pub taskbar: bool,        // light up the taskbar button when a message arrives
    pub shake_on_nudge: bool,
    pub keep_running: bool,
    pub away_minutes: i32,
    pub mic: Option<String>,
    pub speaker: Option<String>,
    pub camera: Option<String>,
    pub collapsed: Vec<String>,
    pub wallpaper: String,    // "default", "accent" or "photo" (Android's chat wallpaper)
    pub doodles: bool,
    pub wallpaper_dim: i32,   // 0 to 70
    pub list_w: f32,
    pub list_h: f32,
    pub share_quality: String, // "Gaming", "Everyday" or "Sharp" (Android's screen sharing qualities)
    pub enter_sends: bool,     // Android's switch; off: Enter adds a line and Ctrl+Enter sends
    pub emoji_use: Vec<(String, u32)>, // reactions I used, and how often, for the quick ones
    pub mirror_me: bool,       // in a call I see myself like in a mirror (Android's switch)
    pub call_background: String, // "off", "blur" or "remove": the room behind me in calls
    pub call_colour: i32,      // which of the colours stands behind me with "remove"
    pub call_fit: bool,        // people's video shown whole (Fit) instead of filling its tile (Fill)
    pub less_noise: bool,      // background noise is taken out of my microphone in calls
    pub call_on_top: bool,     // the call window stays above other windows (not on Wayland)
    pub send_hd: bool,         // photos and videos go in HD unless told otherwise (Android's switch)
    pub update_notify: bool,   // "Tell me about updates" (Android's switch)
    pub crash_reports: bool,   // "Send crash reports" (Android's switch)
    pub status: String,        // the last one picked here, which the sign-in form offers again
    pub update_notified: String, // the version a notification was last shown for
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: SYSTEM_THEME, accent: 0, accent_custom: String::new(), says: true, tiles: true, compact: false, footer: true, sounds: true, chat_sounds: true, notify: true, notify_text: true, taskbar: true,
            status: "online".into(), shake_on_nudge: true, keep_running: true, away_minutes: 10, mic: None, speaker: None, camera: None,
            collapsed: vec![], wallpaper: "default".into(), doodles: true, wallpaper_dim: 0, list_w: 310.0, list_h: 700.0,
            share_quality: "Everyday".into(), mirror_me: true, call_background: "off".into(), call_colour: 0, call_fit: false, less_noise: true, call_on_top: false, enter_sends: true, emoji_use: vec![], send_hd: false, update_notify: true, crash_reports: true, update_notified: String::new(),
        }
    }
}

fn path() -> PathBuf {
    hearth_core::store::data_dir().join("desktop-prefs.json")
}

/// `Prefs::theme`: follow the computer's light or dark.
pub const SYSTEM_THEME: i32 = 3;

impl Prefs {
    /// The theme to draw: 0 Light, 1 Dark, 2 Black.
    pub fn look(&self, computer_is_dark: bool) -> i32 {
        match self.theme {
            1 | 2 => self.theme,
            SYSTEM_THEME if computer_is_dark => 1,
            _ => 0,
        }
    }

    /// The six quick reactions: the ones used most, then the usual ones (Android's Prefs.topSix).
    pub fn quick_reactions(&self) -> Vec<String> {
        let mut used: Vec<&(String, u32)> = self.emoji_use.iter().collect();
        used.sort_by_key(|e| std::cmp::Reverse(e.1));
        let mut six: Vec<String> = vec![];
        for e in used.into_iter().map(|e| e.0.as_str()).chain(["👍", "❤️", "😂", "😮", "😢", "🙏"]) {
            if six.len() < 6 && !six.iter().any(|s| s == e) {
                six.push(e.to_string());
            }
        }
        six
    }

    /// Counts a reaction. Only the 60 most used are kept.
    pub fn use_emoji(&mut self, emoji: &str) {
        match self.emoji_use.iter_mut().find(|e| e.0 == emoji) {
            Some(e) => e.1 += 1,
            None => self.emoji_use.push((emoji.to_string(), 1)),
        }
        if self.emoji_use.len() > 60 {
            if let Some(i) = (0..self.emoji_use.len()).min_by_key(|&i| self.emoji_use[i].1) {
                self.emoji_use.remove(i);
            }
        }
    }

    pub fn load() -> Prefs {
        FILE.lock().get_or_insert_with(|| File::at(path())).load()
    }

    /// The saved settings. One that this version can't read goes back to its default and the rest stay.
    fn read(bytes: &[u8]) -> Prefs {
        if let Ok(p) = serde_json::from_slice(bytes) {
            return p;
        }
        log::warn!("some saved settings could not be read");
        let (Ok(Value::Object(saved)), Ok(Value::Object(mut good))) = (serde_json::from_slice(bytes), serde_json::to_value(Prefs::default())) else {
            return Prefs::default();
        };
        for (k, v) in saved {
            let Some(usual) = good.insert(k.clone(), v) else {
                good.remove(&k);
                continue;
            };
            if Prefs::deserialize(Value::Object(good.clone())).is_err() {
                good.insert(k, usual);
            }
        }
        serde_json::from_value(Value::Object(good)).unwrap_or_default()
    }

    pub fn save(&self) {
        FILE.lock().get_or_insert_with(|| File::at(path())).save(self);
    }
}

/// Settings were saved on this computer before.
pub fn saved_before() -> bool {
    path().exists() || copy_of(&path()).exists()
}

static FILE: Mutex<Option<File>> = parking_lot::const_mutex(None);

fn copy_of(path: &Path) -> PathBuf {
    path.with_extension("copy.json")
}

/// The settings file and a second copy of it. A file that is locked, broken or gone must never turn into the usual settings for good, and
/// another Hearth that still runs (the old version during an update) must not put back what was changed since it started.
struct File {
    path: PathBuf,
    /// What this Hearth last read or wrote: only what differs from it was changed here.
    known: Option<Map<String, Value>>,
}

impl File {
    fn at(path: PathBuf) -> File {
        File { path, known: None }
    }

    fn load(&mut self) -> Prefs {
        let p = self.on_disk().map(|m| Prefs::read(Value::Object(m).to_string().as_bytes())).unwrap_or_default();
        if self.known.is_none() {
            self.known = fields(&p);
        }
        p
    }

    /// What is saved: the file, or its copy when the file can't be read.
    fn on_disk(&self) -> Option<Map<String, Value>> {
        let copy = copy_of(&self.path);
        read_fields(&self.path).or_else(|| {
            let m = read_fields(&copy)?;
            log::warn!("the settings came from their copy");
            Some(m)
        })
    }

    fn save(&mut self, p: &Prefs) {
        let Some(now) = fields(p) else { return };
        let known = self.known.clone().or_else(|| fields(&Prefs::default())).unwrap_or_default();
        let mut all = self.on_disk().unwrap_or_default();
        for (k, v) in &now {
            if !all.contains_key(k) || known.get(k) != Some(v) {
                all.insert(k.clone(), v.clone());
            }
        }
        let Ok(b) = serde_json::to_vec_pretty(&all) else { return };
        let copied = put(&copy_of(&self.path), &b);
        match put(&self.path, &b) {
            // What could not be saved still counts as changed, so the next save tries it again.
            Ok(()) => self.known = Some(now),
            Err(e) => log::warn!("the settings could not be saved: {e} (copy: {copied:?})"),
        }
    }
}

fn fields(p: &Prefs) -> Option<Map<String, Value>> {
    match serde_json::to_value(p) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// An antivirus or a sync program can hold a file for a moment, most of all right after an update.
const TRIES: u32 = 6;
const PAUSE: Duration = Duration::from_millis(50);

fn read_fields(path: &Path) -> Option<Map<String, Value>> {
    for n in 1..=TRIES {
        match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(Value::Object(m)) => return Some(m),
                _ => {
                    log::warn!("{} is not a settings file ({} bytes)", path.display(), b.len());
                    return None;
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) if n == TRIES => log::warn!("{} could not be read: {e}", path.display()),
            Err(_) => std::thread::sleep(PAUSE),
        }
    }
    None
}

fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut r = hearth_core::store::write_atomic(path, bytes);
    for _ in 1..TRIES {
        if r.is_ok() {
            break;
        }
        std::thread::sleep(PAUSE);
        r = hearth_core::store::write_atomic(path, bytes);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_reactions_are_the_most_used_then_the_usual_ones() {
        let mut p = Prefs::default();
        assert_eq!(p.quick_reactions(), ["👍", "❤️", "😂", "😮", "😢", "🙏"]);
        p.use_emoji("🔥");
        p.use_emoji("😢");
        p.use_emoji("😢");
        assert_eq!(p.quick_reactions(), ["😢", "🔥", "👍", "❤️", "😂", "😮"]);
        for i in 0..80 {
            p.use_emoji(&i.to_string());
        }
        assert_eq!(p.emoji_use.len(), 60);
        assert_eq!(p.quick_reactions()[0], "😢");
    }

    #[test]
    fn one_unreadable_setting_does_not_reset_the_others() {
        let p = Prefs::read(br#"{"doodles":false,"theme":"dark","send_hd":true,"list_w":null,"gone":1,"accent":4}"#);
        assert_eq!((p.doodles, p.send_hd, p.accent), (false, true, 4));
        assert_eq!((p.theme, p.list_w), (SYSTEM_THEME, 310.0));
        assert!(Prefs::read(b"not json").doodles);
    }

    #[test]
    fn a_saved_theme_stays_and_the_default_follows_the_computer() {
        let new = Prefs::default();
        assert_eq!((new.look(false), new.look(true)), (0, 1));
        let light: Prefs = serde_json::from_str(r#"{"theme":0}"#).unwrap();
        assert_eq!((light.look(false), light.look(true)), (0, 0));
        let black = Prefs { theme: 2, ..Prefs::default() };
        assert_eq!((black.look(false), black.look(true)), (2, 2));
    }

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("hearth-prefs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self) -> PathBuf {
            self.0.join("desktop-prefs.json")
        }
        /// Hearth starts.
        fn start(&self) -> (File, Prefs) {
            let mut f = File::at(self.file());
            let p = f.load();
            (f, p)
        }
        /// Doodles off and HD on, as Bryan has them.
        fn chosen(name: &str) -> Dir {
            let d = Dir::new(name);
            let (mut f, mut p) = d.start();
            p.doodles = false;
            p.send_hd = true;
            f.save(&p);
            d
        }
        fn kept(&self) {
            let p = self.start().1;
            assert_eq!((p.doodles, p.send_hd), (false, true));
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_broken_or_missing_file_comes_back_from_its_copy() {
        for bad in [Some(&b""[..]), Some(&[0u8; 700][..]), Some(b"{\"doodles\": fal"), None] {
            let d = Dir::chosen("broken");
            match bad {
                Some(b) => std::fs::write(d.file(), b).unwrap(),
                None => std::fs::remove_file(d.file()).unwrap(),
            }
            let (mut f, mut p) = d.start();
            assert_eq!((p.doodles, p.send_hd), (false, true));
            p.status = "busy".into();
            f.save(&p);
            std::fs::remove_file(copy_of(&d.file())).unwrap();
            d.kept();
        }
    }

    #[test]
    fn a_file_that_opens_late_is_not_replaced_by_the_usual_settings() {
        let d = Dir::chosen("late");
        // neither can be read while Hearth starts (a folder in its place can't), and both are back afterwards
        let (file, copy) = (d.file(), copy_of(&d.file()));
        for p in [&file, &copy] {
            std::fs::rename(p, p.with_extension("held")).unwrap();
            std::fs::create_dir(p).unwrap();
        }
        let (mut f, mut p) = d.start();
        assert!(p.doodles);
        for p in [&file, &copy] {
            std::fs::remove_dir(p).unwrap();
        }
        std::fs::rename(file.with_extension("held"), &file).unwrap();
        p.status = "away".into();
        f.save(&p);
        d.kept();
        assert_eq!(d.start().1.status, "away");
    }

    #[test]
    fn another_hearth_that_still_runs_does_not_put_old_settings_back() {
        let d = Dir::new("two");
        let (mut old, mut was) = d.start();
        let (mut new, mut p) = d.start();
        p.doodles = false;
        p.send_hd = true;
        new.save(&p);
        was.status = "busy".into();
        old.save(&was);
        d.kept();
        assert_eq!(d.start().1.status, "busy");
        // and one that was changed back on purpose stays changed
        p.doodles = true;
        new.save(&p);
        assert!(d.start().1.doodles);
    }

    #[test]
    fn a_save_that_failed_is_made_up_for_by_the_next() {
        let d = Dir::chosen("unsaved");
        let (mut f, mut p) = d.start();
        let held = d.0.join("desktop-prefs.json.tmp");
        std::fs::create_dir(&held).unwrap();
        p.accent = 4;
        f.save(&p);
        std::fs::remove_dir(&held).unwrap();
        f.save(&p);
        d.kept();
        assert_eq!(d.start().1.accent, 4);
    }

    #[test]
    fn what_a_newer_version_saved_stays_in_the_file() {
        let d = Dir::new("newer");
        std::fs::write(d.file(), br#"{"doodles":false,"send_hd":true,"from_later":7}"#).unwrap();
        let (mut f, mut p) = d.start();
        p.accent = 2;
        f.save(&p);
        assert_eq!(read_fields(&d.file()).unwrap()["from_later"], 7);
        d.kept();
    }
}
