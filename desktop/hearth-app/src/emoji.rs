//! The drawer's three tabs: emoji, the account's stickers, GIF search through the server.
use crate::app::{ui, App};
use crate::convo::Conv;
use crate::*;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;

/// Every emoji in its Unicode group with its name for search: Ember Android's list (res/raw/emoji_groups.txt),
/// kept to what Noto Color Emoji draws (emoji_font.rs).
const GROUPS: &str = include_str!("../res/emoji_groups.txt");

fn groups() -> &'static Vec<(String, Vec<(String, String)>)> {
    static G: std::sync::OnceLock<Vec<(String, Vec<(String, String)>)>> = std::sync::OnceLock::new();
    G.get_or_init(|| {
        let mut out: Vec<(String, Vec<(String, String)>)> = vec![];
        for line in GROUPS.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            if let Some(g) = line.strip_prefix('@') {
                out.push((g.to_string(), vec![]));
            } else if let Some(last) = out.last_mut() {
                let (e, name) = line.split_once('\t').unwrap_or((line, ""));
                last.1.push((e.to_string(), name.to_string()));
            }
        }
        out.retain(|g| !g.1.is_empty());
        out
    })
}

/// The strip button for a group, as on Android.
fn icon_of(group: &str, first: &str) -> String {
    match group {
        "Smileys & Emotion" => "😀",
        "People & Body" => "👋",
        "Animals & Nature" => "🐻",
        "Food & Drink" => "🍔",
        "Travel & Places" => "🚗",
        "Activities" => "⚽",
        "Objects" => "💡",
        "Symbols" => "🔣",
        "Flags" => "🏁",
        _ => first,
    }
    .to_string()
}

fn item(e: &str) -> PickItem {
    PickItem { key: e.into(), label: e.into(), ..Default::default() }
}

pub fn fill(win: &ConversationWindow) {
    search(win, "");
}

/// Fills the emoji drawer: every group, or the emoji whose names match the search.
pub fn search(win: &ConversationWindow, query: &str) {
    let q = query.trim().to_lowercase();
    let list: Vec<EmojiGroup> = if q.is_empty() {
        groups()
            .iter()
            .map(|(g, v)| EmojiGroup {
                name: g.as_str().into(),
                icon: icon_of(g, v.first().map(|x| x.0.as_str()).unwrap_or("•")).into(),
                items: ModelRc::new(VecModel::from(v.iter().map(|(e, _)| item(e)).collect::<Vec<_>>())),
            })
            .collect()
    } else {
        let hits: Vec<PickItem> = groups().iter().flat_map(|(_, v)| v.iter()).filter(|(_, n)| n.contains(&q)).map(|(e, _)| item(e)).collect();
        vec![EmojiGroup { name: "Results".into(), icon: "🔍".into(), items: ModelRc::new(VecModel::from(hits)) }]
    };
    win.global::<ConvState>().set_emoji_groups(ModelRc::new(VecModel::from(list)));
}

/// Where a group starts in the drawer, for the group strip (header 22 px, rows 36 px).
pub fn group_y(gi: usize, cols: usize) -> f32 {
    let cols = cols.max(1);
    groups().iter().take(gi).map(|(_, v)| 22.0 + (v.len().div_ceil(cols) as f32) * 36.0).sum()
}

thread_local! {
    static GIF_PAGE: RefCell<Vec<hearth_core::stickers::GifItem>> = RefCell::new(Vec::new());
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
    let installed: Vec<&hearth_core::stickers::StickerPack> = state.packs.iter().filter(|p| p.installed).collect();
    if state.recents.is_empty() && state.favourites.is_empty() && installed.is_empty() && !svc.loaded() {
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
    let picture = |st: &hearth_core::stickers::Sticker| {
        let url = st.thumb.clone().or(st.url.clone()).unwrap_or_default();
        let svc = s.stickers().clone();
        let u = url.clone();
        app.pictures.get(&picture_key(&url), 160, move || async move { svc.picture(&u).await.ok().flatten().map(|b| b.to_vec()) })
    };
    // the shelf strip, as on Android: recent, favourites, then each installed pack by its cover
    let mut shelves = vec![
        PickItem { key: "recent".into(), label: "🕘".into(), ..Default::default() },
        PickItem { key: "fav".into(), label: "⭐".into(), ..Default::default() },
    ];
    for p in &installed {
        let cover = p.cover.clone().or_else(|| p.stickers.as_ref().and_then(|l| l.first().cloned()));
        let pic = cover.as_ref().and_then(|c| picture(c));
        let title = p.title.clone().unwrap_or_default();
        shelves.push(PickItem {
            key: format!("pack:{}", p.id.clone().unwrap_or_default()).into(),
            label: title.chars().next().map(|c| c.to_string()).unwrap_or_default().into(),
            has_picture: pic.is_some(),
            picture: pic.map(|p| p.0).unwrap_or_default(),
            ..Default::default()
        });
    }
    let mut shelf = win.get_sticker_shelf().to_string();
    if shelf.is_empty() || !shelves.iter().any(|s| s.key == shelf.as_str()) {
        shelf = if !state.recents.is_empty() { "recent".into() } else if !state.favourites.is_empty() || installed.is_empty() { "fav".into() } else { shelves[2].key.to_string() };
        win.set_sticker_shelf(shelf.clone().into());
    }
    let q = win.get_sticker_query().trim().to_lowercase();
    let mut list: Vec<hearth_core::stickers::Sticker> = if !q.is_empty() {
        let mut all: Vec<_> = state.favourites.iter().chain(state.mine.iter()).cloned().collect();
        for p in &installed {
            all.extend(p.stickers.clone().unwrap_or_default());
        }
        all.retain(|s| {
            s.emoji.as_deref().map(|e| e.contains(q.as_str())).unwrap_or(false)
                || s.keywords.as_deref().map(|k| k.to_lowercase().contains(q.as_str())).unwrap_or(false)
        });
        all.truncate(60);
        all
    } else if shelf == "recent" {
        state.recents.clone()
    } else if shelf == "fav" {
        state.favourites.clone()
    } else {
        let id = shelf.trim_start_matches("pack:");
        installed.iter().find(|p| p.id.as_deref() == Some(id)).and_then(|p| p.stickers.clone()).unwrap_or_default()
    };
    let mut seen = std::collections::HashSet::new();
    list.retain(|s| s.id.as_ref().map(|i| seen.insert(i.clone())).unwrap_or(false));
    let items: Vec<PickItem> = list
        .iter()
        .map(|st| {
            let id = st.id.clone().unwrap_or_default();
            STICKERS.with(|m| m.borrow_mut().insert(id.clone(), st.clone()));
            let pic = picture(st);
            let (frames, frame_ms) = app.pictures.frames(&picture_key(&st.thumb.clone().or(st.url.clone()).unwrap_or_default()));
            PickItem { key: id.into(), label: st.emoji.clone().unwrap_or_default().into(), has_picture: pic.is_some(), picture: pic.map(|p| p.0).unwrap_or_default(), frames, frame_ms }
        })
        .collect();
    win.global::<ConvState>().set_sticker_shelves(ModelRc::new(VecModel::from(shelves)));
    win.global::<ConvState>().set_stickers(ModelRc::new(VecModel::from(items)));
}

pub fn gif_search(app: &App, win: &ConversationWindow, query: &str) {
    let Some(s) = app.session() else { return };
    let room = win.get_room_id().to_string();
    let q = query.to_string();
    tokio::spawn(async move {
        let page = match s.stickers().api().search_gifs("gif", &q, 1).await {
            Ok(p) => p,
            Err(e) => {
                log::warn!("gif search failed: {e}");
                return;
            }
        };
        ui(move |app| {
            GIF_PAGE.with(|g| *g.borrow_mut() = page.items.clone());
            if let Some(c) = app.convs.borrow().get(&room).cloned() {
                show_gifs(app, &c.win);
            }
        });
    });
}

/// The last GIF page in the drawer; shown again as its pictures arrive.
pub fn show_gifs(app: &App, win: &ConversationWindow) {
    let page = GIF_PAGE.with(|g| g.borrow().clone());
    // a result whose picture could not be had leaves the grid instead of sitting there as a blank or a page title
    let items: Vec<PickItem> = page
        .iter()
        .filter(|g| !app.pictures.failed(&format!("gif:{}", g.preview.as_ref().and_then(|p| p.url.clone()).unwrap_or_default())))
        .map(|g| {
            let id = g.id.clone().unwrap_or_default();
            GIFS.with(|m| m.borrow_mut().insert(id.clone(), g.clone()));
            let url = g.preview.as_ref().and_then(|p| p.url.clone()).unwrap_or_default();
            let pic = still(app, &url);
            let (frames, frame_ms) = app.pictures.frames(&format!("gif:{url}"));
            // no label: a GIF still loading shows a plain tile (Android's), not its page title
            PickItem { key: id.into(), label: slint::SharedString::new(), has_picture: pic.is_some(), picture: pic.map(|p| p.0).unwrap_or_default(), frames, frame_ms }
        })
        .collect();
    win.global::<ConvState>().set_gifs(ModelRc::new(VecModel::from(items)));
}

fn still(app: &App, url: &str) -> Option<(slint::Image, f32)> {
    if url.is_empty() {
        return None;
    }
    let u = url.to_string();
    let svc = app.session()?.stickers().clone();
    // the sticker service fetch has a user agent, a timeout and a size cap; bare third-party fetches often came back blank
    // one more try after a moment: web GIF hosts often drop a request when a whole page of them is asked for at once
    app.pictures.get(&format!("gif:{url}"), 200, move || async move {
        match svc.picture(&u).await {
            Ok(b) => b.map(|b| b.to_vec()),
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                svc.picture(&u).await.ok().flatten().map(|b| b.to_vec())
            }
        }
    })
}

pub fn send_sticker(app: &App, conv: &Conv, key: &str) {
    let Some(st) = STICKERS.with(|m| m.borrow().get(key).cloned()) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        if s.stickers().send(&room, &st, None).await.is_ok() {
            crate::sounds::play(crate::sounds::Kind::Out);
        }
    });
}

pub fn send_gif(app: &App, conv: &Conv, key: &str) {
    let Some(g) = GIFS.with(|m| m.borrow().get(key).cloned()) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        let url = g.full.as_ref().and_then(|f| f.url.clone()).unwrap_or_default();
        let mime = g.full.as_ref().and_then(|f| f.mime.clone()).unwrap_or_else(|| "image/gif".into());
        let bytes = s.stickers().picture(&url).await.ok().flatten().map(|b| b.to_vec());
        if let Some(b) = bytes {
            if s.send_file(&room, b, &g.file_name(), &mime, None).await.is_ok() {
                crate::sounds::play(crate::sounds::Kind::Out);
            }
        }
    });
}
