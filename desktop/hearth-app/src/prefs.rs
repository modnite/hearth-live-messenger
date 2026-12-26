//! Look and behaviour settings kept on this computer (the account's own settings live on the server).
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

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

pub fn path() -> PathBuf {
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
        std::fs::read(path()).map(|b| Prefs::read(&b)).unwrap_or_default()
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
        let Ok(b) = serde_json::to_vec_pretty(self) else { return };
        if let Err(e) = hearth_core::store::write_atomic(&path(), &b) {
            log::warn!("the settings could not be saved: {e}");
        }
    }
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
}
