//! Options' "Sticker packs" page, and a sticker's favourite entry in the message menu (Android's StickerStore).
//!
//! The account's packs live in hearth-core's `StickerService`, which shows a change at once and saves it to the account;
//! `changed` then redraws the page and the open sticker drawers.
use crate::app::{friendly, ui, App};
use crate::*;
use hearth_core::models::{Attachment as CoreAttachment, Message};
use hearth_core::session::Session;
use hearth_core::stickers::{Sticker, StickerPack};
use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A cover is drawn at 40 px.
const COVER: f32 = 40.0;

#[derive(Default)]
struct Store {
    /// every pack the server offers, once it has answered
    offered: Option<Vec<StickerPack>>,
    query: String,
    /// covers by address; `None` while one is on its way or could not be had
    covers: HashMap<String, Option<Image>>,
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

fn session() -> Option<Session> {
    crate::app::current()?.session()
}

pub fn wire(win: &OptionsWindow) {
    let st = win.global::<PackState>();
    st.on_cover(|id| cover(&id));
    st.on_search(|t| {
        STORE.with(|s| s.borrow_mut().query = t.to_string());
        redraw();
    });
    st.on_move(|id, by| {
        let Some(s) = session() else { return };
        let id = id.to_string();
        tokio::spawn(async move { said(s.stickers().move_pack(&id, by).await) });
    });
    st.on_remove(|id| install(&id, false));
    st.on_add(|id| install(&id, true));
}

fn install(id: &str, on: bool) {
    let Some(s) = session() else { return };
    let known = |p: &&StickerPack| p.id.as_deref() == Some(id);
    let pack = STORE.with(|st| st.borrow().offered.iter().flatten().find(known).cloned());
    let Some(pack) = pack.or_else(|| s.stickers().state().packs.iter().find(known).cloned()) else { return };
    tokio::spawn(async move { said(s.stickers().set_installed(&pack, on).await) });
}

/// What went wrong with a change, under the card; nothing when it was saved.
fn said(r: hearth_core::error::Result<()>) {
    let text = r.err().map(|e| friendly(&e)).unwrap_or_default();
    ui(move |app| {
        if let Some(o) = page(app) {
            o.win.set_status(text.into());
        }
    });
}

/// The Options window, while it shows this page.
fn page(app: &App) -> Option<Rc<crate::options::Options>> {
    app.options.borrow().clone().filter(|o| o.win.get_packs_open())
}

/// The page was opened: what the account has now, and what the server offers.
pub fn show(app: &App) {
    STORE.with(|s| s.borrow_mut().query.clear());
    redraw_with(app);
    let Some(s) = app.session() else { return };
    tokio::spawn(async move {
        s.stickers().refresh().await;
        let offered = s.stickers().api().sticker_packs().await;
        let supported = s.stickers().supported();
        ui(move |app| {
            let Some(o) = page(app) else { return };
            match offered {
                Ok(l) => STORE.with(|s| s.borrow_mut().offered = Some(l)),
                Err(_) if !supported => {
                    STORE.with(|s| s.borrow_mut().offered = Some(vec![]));
                    o.win.set_status("This server doesn't keep sticker packs yet.".into());
                }
                Err(e) => {
                    STORE.with(|s| { s.borrow_mut().offered.get_or_insert_default(); });
                    o.win.set_status(friendly(&e).into());
                }
            }
            redraw_with(app);
        });
    });
}

/// The account's stickers changed, here or on another device.
pub fn changed(app: &Rc<App>) {
    redraw_with(app);
    for c in app.convs.borrow().values() {
        if c.win.get_drawer() == 2 {
            crate::emoji::stickers(app, c);
        }
        if c.win.get_menu_index() >= 0 {
            c.win.invoke_menu_opened(c.win.get_menu_index());
        }
    }
}

/// Keeps `changed` called while this session lasts.
pub fn follow(session: &Session) {
    let mut rx = session.stickers().subscribe_changed();
    STORE.with(|s| *s.borrow_mut() = Store::default());
    tokio::spawn(async move {
        while !matches!(rx.recv().await, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
            ui(changed);
        }
    });
}

fn redraw() {
    if let Some(app) = crate::app::current() {
        redraw_with(&app);
    }
}

fn redraw_with(app: &App) {
    let (Some(o), Some(s)) = (page(app), app.session()) else { return };
    let mine = s.stickers().state().packs;
    let st = o.win.global::<PackState>();
    STORE.with(|store| {
        let store = store.borrow();
        let row = |p: &StickerPack| {
            let picture = cover_url(p).and_then(|u| store.covers.get(&u).cloned().flatten());
            row_of(p, picture)
        };
        let q = store.query.trim().to_lowercase();
        let others = store.offered.iter().flatten().filter(|p| !mine.iter().any(|m| m.id == p.id));
        let others = others.filter(|p| p.title.as_deref().unwrap_or_default().to_lowercase().contains(&q));
        let (mine, more): (Vec<_>, Vec<_>) = (mine.iter().map(row).collect(), others.map(row).collect());
        set(st.get_mine(), mine, |m| st.set_mine(m));
        set(st.get_more(), more, |m| st.set_more(m));
        st.set_loading(store.offered.is_none());
    });
}

pub fn row_of(p: &StickerPack, picture: Option<Image>) -> PackRow {
    let detail: Vec<String> = [p.author.clone().unwrap_or_default(), p.count.to_string()].into_iter().filter(|s| !s.trim().is_empty()).collect();
    PackRow {
        id: p.id.clone().unwrap_or_default().into(),
        title: p.title.clone().unwrap_or_default().into(),
        detail: detail.join(" · ").into(),
        has_picture: picture.is_some(),
        picture: picture.unwrap_or_default(),
    }
}

/// Only the rows that differ are drawn anew.
fn set(now: ModelRc<PackRow>, rows: Vec<PackRow>, new: impl FnOnce(ModelRc<PackRow>)) {
    if now.row_count() != rows.len() || rows.is_empty() {
        new(ModelRc::new(VecModel::from(rows)));
        return;
    }
    for (i, r) in rows.into_iter().enumerate() {
        if now.row_data(i).as_ref() != Some(&r) {
            now.set_row_data(i, r);
        }
    }
}

fn cover_url(p: &StickerPack) -> Option<String> {
    let s = p.cover.as_ref().or_else(|| p.stickers.as_ref().and_then(|l| l.first()))?;
    s.thumb.clone().or(s.url.clone()).filter(|u| !u.is_empty())
}

/// A pack without its picture came into view.
fn cover(id: &str) {
    let Some(app) = crate::app::current() else { return };
    let (Some(o), Some(s)) = (page(&app), app.session()) else { return };
    let known = |p: &&StickerPack| p.id.as_deref() == Some(id);
    let url = STORE.with(|st| st.borrow().offered.iter().flatten().find(known).and_then(cover_url));
    let Some(url) = url.or_else(|| s.stickers().state().packs.iter().find(known).and_then(cover_url)) else { return };
    if STORE.with(|st| st.borrow().covers.contains_key(&url)) {
        return;
    }
    STORE.with(|st| st.borrow_mut().covers.insert(url.clone(), None));
    let side = (COVER * o.win.window().scale_factor()).ceil() as u32;
    tokio::spawn(async move {
        let bytes = s.stickers().picture(&url).await;
        let failed = bytes.is_err();
        let small = match bytes {
            Ok(Some(b)) => tokio::task::spawn_blocking(move || shrink(&b, side)).await.ok().flatten(),
            _ => None,
        };
        ui(move |app| {
            STORE.with(|st| {
                let mut st = st.borrow_mut();
                match small {
                    Some(p) => { st.covers.insert(url, Some(Image::from_rgba8(p))); }
                    // offline: asked again when the pack is next in view
                    None if failed => { st.covers.remove(&url); }
                    None => {}
                }
            });
            redraw_with(app);
        });
    });
}

/// The first frame only, at the size it is drawn: covers don't play.
pub fn shrink(bytes: &[u8], side: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > side { img.thumbnail(side, side) } else { img }.to_rgba8();
    Some(slint::SharedPixelBuffer::clone_from_slice(img.as_raw(), img.width(), img.height()))
}

// ---------------------------------------------------------------- a sticker's right-click menu

/// The message's sticker, by Android's rule for which pictures are stickers.
fn sticker_in(m: &Message) -> Option<CoreAttachment> {
    if m.deleted_at.is_some() {
        return None;
    }
    let is = |a: &&CoreAttachment| {
        let f = a.filename.as_deref().unwrap_or_default();
        f.starts_with("sticker-") && [".webp", ".png", ".gif"].iter().any(|e| f.ends_with(e))
    };
    m.attachments.iter().flatten().find(is).cloned()
}

/// The favourites entry for a message's menu; empty when it has no sticker.
pub fn menu_word(app: &App, m: Option<&Message>) -> &'static str {
    let (Some(a), Some(s)) = (m.and_then(sticker_in), app.session()) else { return "" };
    let svc = s.stickers().clone();
    if !svc.supported() {
        return "";
    }
    let on = svc.sticker_for(a.filename.as_deref()).and_then(|k| k.id).is_some_and(|id| svc.is_favourite(&id));
    if !svc.loaded() {
        // the menu is put right once the account's favourites are known
        tokio::spawn(async move { svc.refresh().await });
    }
    if on { "Remove from favourites" } else { "Add to favourites" }
}

/// A sticker from the server's packs is favourited by its id; any other becomes one of the account's own stickers.
pub fn favourite(app: &App, room: &str, m: &Message) {
    let (Some(a), Some(s)) = (sticker_in(m), app.session()) else { return };
    let known: Option<Sticker> = s.stickers().sticker_for(a.filename.as_deref());
    let room = room.to_string();
    tokio::spawn(async move {
        let done = match known {
            Some(k) => s.stickers().toggle_favourite(&k).await,
            None => match s.download_attachment(&room, &a).await {
                Ok(Some(b)) => {
                    let mime = a.real_mime().filter(|m| !m.is_empty()).unwrap_or_else(|| "image/webp".into());
                    s.stickers().keep(b, a.filename.as_deref().unwrap_or("sticker.webp"), &mime).await
                }
                Ok(None) => Ok(()),
                Err(e) => Err(e),
            },
        };
        if let Err(e) = done {
            let text = friendly(&e);
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room) {
                    c.win.set_notice(text.into());
                }
            });
        }
    });
}
