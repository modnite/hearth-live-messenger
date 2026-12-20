//! The drawer's three tabs: emoji, the account's stickers, GIF search through the server.
use crate::app::{ui, App};
use crate::convo::Conv;
use crate::*;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;

const EMOJI: &str = "😀 😃 😄 😁 😆 😅 😂 🤣 🙂 🙃 😉 😊 😇 🥰 😍 🤩 😘 😗 😚 😙 😋 😛 😜 🤪 😝 🤑 🤗 🤭 🤫 🤔 🤐 🤨 😐 😑 😶 😏 😒 🙄 😬 😌 😔 😪 🤤 😴 😷 🤒 🤕 🤢 🤮 🥵 🥶 🥴 😵 🤯 🤠 🥳 😎 🤓 🧐 😕 😟 🙁 😮 😯 😲 😳 🥺 😦 😧 😨 😰 😥 😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 💩 🤡 👻 👽 🤖 😺 😸 😹 😻 😼 😽 🙀 😿 😾 ❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 💕 💞 💓 💗 💖 💘 💝 👋 🤚 ✋ 🖖 👌 🤏 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ 👍 👎 ✊ 👊 🤛 🤜 👏 🙌 👐 🤲 🤝 🙏 💪 👀 🧠 🎉 🎊 🎈 🎁 🎂 🍰 ☕ 🍺 🍻 🥂 🍷 🍕 🍔 🍟 🌮 🍣 🍦 🍩 🍪 🍫 🍎 🍉 🍓 🔥 ✨ ⭐ 🌟 💫 ⚡ ☀️ 🌙 🌈 ☁️ ❄️ 🌧️ 🌸 🌹 🌻 🌲 🍀 🐶 🐱 🐭 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🐦 🦄 🐝 🦋 🐢 🐍 🐙 🐬 🐳 ⚽ 🏀 🏈 ⚾ 🎾 🎮 🎲 🎯 🎵 🎶 🎧 🎤 🎸 📷 📱 💻 ⌚ 💡 📌 📎 ✏️ 📝 📅 ✅ ❌ ❓ ❗ 💯 🆗 🚗 ✈️ 🚀 🏠 🌍 💰 🎓 💼 🛒 ⏰";

pub fn fill(win: &ConversationWindow) {
    let items: Vec<PickItem> = EMOJI.split(' ').map(|e| PickItem { key: e.into(), label: e.into(), ..Default::default() }).collect();
    win.global::<ConvState>().set_emoji(ModelRc::new(VecModel::from(items)));
}

thread_local! {
    // the sticker/GIF behind each drawer cell, per window
    static STICKERS: RefCell<HashMap<String, hearth_core::stickers::Sticker>> = RefCell::new(HashMap::new());
    static GIFS: RefCell<HashMap<String, hearth_core::stickers::GifItem>> = RefCell::new(HashMap::new());
}

fn picture_key(url: &str) -> String {
    format!("sticker:{url}")
}

pub fn stickers(app: &App, win: &ConversationWindow) {
    let Some(s) = app.session() else { return };
    let svc = s.stickers().clone();
    let state = svc.state();
    let mut list: Vec<hearth_core::stickers::Sticker> = vec![];
    list.extend(state.recents.iter().cloned());
    list.extend(state.favourites.iter().cloned());
    for p in state.packs.iter().filter(|p| p.installed) {
        list.extend(p.stickers.clone().unwrap_or_default());
    }
    list.extend(state.mine.iter().cloned());
    let mut seen = std::collections::HashSet::new();
    list.retain(|s| s.id.as_ref().map(|i| seen.insert(i.clone())).unwrap_or(false));
    if list.is_empty() && !svc.loaded() {
        let room = win.get_room_id().to_string();
        tokio::spawn(async move {
            svc.refresh().await;
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    stickers(app, &c.win);
                }
            });
        });
        return;
    }
    let items: Vec<PickItem> = list
        .iter()
        .map(|st| {
            let id = st.id.clone().unwrap_or_default();
            let url = st.thumb.clone().or(st.url.clone()).unwrap_or_default();
            STICKERS.with(|m| m.borrow_mut().insert(id.clone(), st.clone()));
            let svc = s.stickers().clone();
            let u = url.clone();
            let pic = app.pictures.get(&picture_key(&url), 160, move || async move { svc.picture(&u).await.ok().flatten().map(|b| b.to_vec()) });
            PickItem { key: id.into(), label: st.emoji.clone().unwrap_or_default().into(), has_picture: pic.is_some(), picture: pic.map(|p| p.0).unwrap_or_default() }
        })
        .collect();
    win.global::<ConvState>().set_stickers(ModelRc::new(VecModel::from(items)));
}

pub fn gif_search(app: &App, win: &ConversationWindow, query: &str) {
    let Some(s) = app.session() else { return };
    let room = win.get_room_id().to_string();
    let q = query.to_string();
    tokio::spawn(async move {
        let kind = if q.trim().is_empty() { "trending" } else { "search" };
        let Ok(page) = s.stickers().api().search_gifs(kind, &q, 1).await else { return };
        ui(move |app| {
            let Some(c) = app.convs.borrow().get(&room).cloned() else { return };
            let items: Vec<PickItem> = page
                .items
                .iter()
                .map(|g| {
                    let id = g.id.clone().unwrap_or_default();
                    GIFS.with(|m| m.borrow_mut().insert(id.clone(), g.clone()));
                    let url = g.preview.as_ref().and_then(|p| p.url.clone()).unwrap_or_default();
                    let pic = still(app, &url);
                    PickItem { key: id.into(), label: g.title.clone().unwrap_or_default().into(), has_picture: pic.is_some(), picture: pic.map(|p| p.0).unwrap_or_default() }
                })
                .collect();
            c.win.global::<ConvState>().set_gifs(ModelRc::new(VecModel::from(items)));
        });
    });
}

fn still(app: &App, url: &str) -> Option<(slint::Image, f32)> {
    if url.is_empty() {
        return None;
    }
    let u = url.to_string();
    let s = app.session()?;
    app.pictures.get(&format!("gif:{url}"), 200, move || async move {
        if u.starts_with("http") {
            reqwest_get(&u).await
        } else {
            s.api().get_bytes(&u, None).await.ok()
        }
    })
}

async fn reqwest_get(url: &str) -> Option<Vec<u8>> {
    let r = reqwest::get(url).await.ok()?;
    r.bytes().await.ok().map(|b| b.to_vec())
}

pub fn send_sticker(app: &App, conv: &Conv, key: &str) {
    let Some(st) = STICKERS.with(|m| m.borrow().get(key).cloned()) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        let _ = s.stickers().send(&room, &st, None).await;
    });
}

pub fn send_gif(app: &App, conv: &Conv, key: &str) {
    let Some(g) = GIFS.with(|m| m.borrow().get(key).cloned()) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        let url = g.full.as_ref().and_then(|f| f.url.clone()).unwrap_or_default();
        let mime = g.full.as_ref().and_then(|f| f.mime.clone()).unwrap_or_else(|| "image/gif".into());
        let bytes = if url.starts_with("http") { reqwest_get(&url).await } else { s.api().get_bytes(&url, None).await.ok() };
        if let Some(b) = bytes {
            let _ = s.send_file(&room, b, &g.file_name(), &mime, None).await;
        }
    });
}
