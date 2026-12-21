//! Noto Color Emoji (11 MB) is not built into the app: it is downloaded once, on first start, into the data folder
//! and registered with Slint from there. Until it is there emoji use the system's emoji font.
use slint::fontique_012::fontique;
use std::path::PathBuf;

/// The font as it was bundled before 2.1.3 (the commit pins this exact file, which emoji_groups.txt matches).
const URL: &str = "https://raw.githubusercontent.com/modnite/hearth-live-messenger/2f9f496484ff276d08b42c88f7dfa78c63f624e7/desktop/hearth-app/ui/fonts/NotoColorEmoji.ttf";
const SIZE: u64 = 10_788_068;

fn path() -> PathBuf {
    hearth_core::store::data_dir().join("fonts").join("NotoColorEmoji.ttf")
}

fn register(bytes: Vec<u8>) {
    let mut c = slint::fontique_012::shared_collection();
    c.register_fonts(fontique::Blob::new(std::sync::Arc::new(bytes)), None);
}

/// On the UI thread, once the backend is up: register the cached font, or fetch it in the background.
pub fn load() {
    let p = path();
    if std::fs::metadata(&p).map(|m| m.len() == SIZE).unwrap_or(false) {
        if let Ok(b) = std::fs::read(&p) {
            register(b);
            return;
        }
    }
    tokio::spawn(async move {
        match fetch().await {
            Ok(bytes) => {
                let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
                let _ = hearth_core::store::write_atomic(&p, &bytes);
                crate::app::ui(move |app| {
                    register(bytes);
                    app.fonts_changed();
                });
            }
            Err(e) => log::warn!("emoji font: {e}"),
        }
    });
}

async fn fetch() -> anyhow::Result<Vec<u8>> {
    let r = reqwest::Client::new().get(URL).send().await?;
    if !r.status().is_success() {
        anyhow::bail!("answered {}", r.status().as_u16());
    }
    let b = r.bytes().await?.to_vec();
    if b.len() as u64 != SIZE {
        anyhow::bail!("unexpected size {}", b.len());
    }
    Ok(b)
}
