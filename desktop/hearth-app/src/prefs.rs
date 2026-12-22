//! Look and behaviour settings kept on this computer (the account's own settings live on the server).
use serde::{Deserialize, Serialize};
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
    pub send_hd: bool,         // photos go in HD unless told otherwise (Android's switch)
    pub update_notify: bool,   // "Tell me about updates" (Android's switch)
    pub update_notified: String, // the version a notification was last shown for
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: SYSTEM_THEME, accent: 0, accent_custom: String::new(), says: true, tiles: true, compact: false, footer: true, sounds: true, chat_sounds: true, notify: true, notify_text: true,
            shake_on_nudge: true, keep_running: true, away_minutes: 10, mic: None, speaker: None, camera: None,
            collapsed: vec![], wallpaper: "default".into(), doodles: true, wallpaper_dim: 0, list_w: 310.0, list_h: 700.0,
            share_quality: "Everyday".into(), enter_sends: true, send_hd: false, update_notify: true, update_notified: String::new(),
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

    pub fn load() -> Prefs {
        std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::create_dir_all(hearth_core::store::data_dir());
            let _ = hearth_core::store::write_atomic(&path(), &b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
