//! Noto Color Emoji (11 MB) is not built into the app: it is downloaded once, on first start, into the data folder
//! and registered with Slint from there. It is the only emoji set in the app: the picker, the message box, chats and names all
//! draw with it, and the system's own set (Segoe UI Emoji and the like) is taken out of the font lookup.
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
    let ids: Vec<_> = c.register_fonts(fontique::Blob::new(std::sync::Arc::new(bytes)), None).iter().map(|f| f.0).collect();
    if ids.is_empty() {
        log::warn!("emoji font: not a font");
        return;
    }
    c.set_generic_families(fontique::GenericFamily::Emoji, ids.iter().copied());
    // Slint looks in the named font (Selawik), then the system's interface font, and only then asks for emoji. Interface fonts carry
    // some emoji of their own (black and white ones in DejaVu Sans, ☺ and ❤ in Segoe UI), so ours goes in front of them.
    for g in [fontique::GenericFamily::SystemUi, fontique::GenericFamily::SansSerif] {
        let rest: Vec<_> = c.generic_families(g).filter(|f| !ids.contains(f)).collect();
        c.set_generic_families(g, ids.iter().copied().chain(rest));
    }
}

/// The system's fixed-width font, for code in messages.
pub fn mono() -> slint::SharedString {
    let mut c = slint::fontique_012::shared_collection();
    let id = c.generic_families(fontique::GenericFamily::Monospace).next();
    id.and_then(|id| c.family_name(id).map(Into::into)).unwrap_or_default()
}

/// On the UI thread, once the backend is up: register the cached font, or fetch it in the background.
pub fn load() {
    // the system's set is never the app's emoji set, also not while ours is still on its way
    slint::fontique_012::shared_collection().set_generic_families(fontique::GenericFamily::Emoji, std::iter::empty());
    let p = path();
    if std::fs::metadata(&p).map(|m| m.len() == SIZE).unwrap_or(false) {
        if let Ok(b) = std::fs::read(&p) {
            register(b);
            return;
        }
    }
    tokio::spawn(async move {
        // offline at first start: keep trying, a little later each time
        let mut wait = 3;
        loop {
            match fetch().await {
                Ok(bytes) => {
                    let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
                    let _ = hearth_core::store::write_atomic(&p, &bytes);
                    crate::app::ui(move |app| {
                        register(bytes);
                        app.fonts_changed();
                    });
                    return;
                }
                Err(e) => log::warn!("emoji font: {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            wait = (wait * 2).min(300);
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
