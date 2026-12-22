//! Look and behaviour settings kept on this computer (the account's own settings live on the server).
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: i32,           // 0 Light, 1 Dark, 2 Black
    pub accent: i32,
    pub accent_custom: String, // "#rrggbb" of the tenth swatch, "your colour" (accent 9)
    pub says: bool,           // "Name says:" lines in 1:1 chats
    pub tiles: bool,
    pub compact: bool,
    pub footer: bool,
    pub sounds: bool,         // notification chime and ringtone
    pub chat_sounds: bool,    // in a chat: arriving, sent, typing; nudge; call end
    pub notify: bool,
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
    pub mirror_me: bool,       // in a call I see myself like in a mirror (Android's switch)
    pub call_background: String, // "off", "blur" or "remove": the room behind me in calls
    pub call_colour: i32,      // which of the colours stands behind me with "remove"
    pub call_fit: bool,        // people's video shown whole (Fit) instead of filling its tile (Fill)
    pub send_hd: bool,         // photos go in HD unless told otherwise (Android's switch)
    pub update_notify: bool,   // "Tell me about updates" (Android's switch)
    pub update_notified: String, // the version a notification was last shown for
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            theme: 0, accent: 0, accent_custom: String::new(), says: true, tiles: true, compact: false, footer: true, sounds: true, chat_sounds: true, notify: true, taskbar: true,
            shake_on_nudge: true, keep_running: true, away_minutes: 10, mic: None, speaker: None, camera: None,
            collapsed: vec![], wallpaper: "default".into(), doodles: true, wallpaper_dim: 0, list_w: 310.0, list_h: 700.0,
            share_quality: "Everyday".into(), mirror_me: true, call_background: "off".into(), call_colour: 0, call_fit: false, send_hd: false, update_notify: true, update_notified: String::new(),
        }
    }
}

fn path() -> PathBuf {
    hearth_core::store::data_dir().join("desktop-prefs.json")
}

impl Prefs {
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
