//! The drawer's three tabs: emoji, the account's stickers, GIF search through the server.
//!
//! One grid serves all three. It holds the whole list here, and the window only gets the cells in view (plus a little above and
//! below): a small pool of cells that move to their next place as the grid scrolls. Pictures are fetched when their cell comes near.
use crate::app::{friendly, ui, App};
use crate::convo::Conv;
use crate::pictures::Wanted;
use crate::*;
use hearth_core::stickers::{GifItem, GifPage, Sticker, StickerPack, StickerService};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Every emoji in its Unicode group with its name for search: Hearth Live Messenger for Android's list (res/raw/emoji_groups.txt),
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

const HEAD: f32 = 22.0;
/// Drawer tiles are at most 92 px; pictures are decoded for up to 1.5x screens.
const TILE_SIDE: u32 = 140;
/// The picture looked at before it is sent is about 210 px high.
const PREVIEW_SIDE: u32 = 420;
const GIF_PAGE_FOR: Duration = Duration::from_secs(600);

#[derive(Clone)]
enum Pick {
    Emoji(&'static str),
    Sticker(Box<Sticker>),
    Gif(Box<GifItem>),
    /// a GIF tile while the search runs
    Blank,
}

impl Pick {
    fn key(&self) -> String {
        match self {
            Pick::Emoji(e) => e.to_string(),
            Pick::Sticker(s) => s.id.clone().unwrap_or_default(),
            Pick::Gif(g) => g.id.clone().unwrap_or_default(),
            Pick::Blank => String::new(),
        }
    }

    /// The picture's address and its key in the picture cache.
    fn picture(&self) -> Option<(String, String)> {
        match self {
            Pick::Sticker(s) => sticker_url(s).map(|u| (format!("sticker:{u}"), u)),
            Pick::Gif(g) => gif_url(g).map(|u| (format!("gif:{u}"), u)),
            _ => None,
        }
    }

    /// The same for the picture that is sent, shown large before it goes. Send then finds it already fetched.
    fn full(&self) -> Option<(String, String)> {
        match self {
            Pick::Sticker(s) => s.url.clone().or(s.thumb.clone()),
            Pick::Gif(g) => g.full.as_ref().and_then(|f| f.url.clone()),
            _ => None,
        }
        .filter(|u| !u.is_empty())
        .map(|u| (format!("full:{u}"), u))
    }
}

fn sticker_url(s: &Sticker) -> Option<String> {
    s.thumb.clone().or(s.url.clone()).filter(|u| !u.is_empty())
}

fn gif_url(g: &GifItem) -> Option<String> {
    g.preview.as_ref().and_then(|p| p.url.clone()).filter(|u| !u.is_empty())
}

#[derive(Clone, Copy, PartialEq)]
struct Slot {
    item: usize,
    pic: bool,
}

pub struct Grid {
    kind: i32,
    query: String,
    items: Vec<Pick>,
    /// name, strip icon and number of items of each group; one unnamed group for stickers and GIFs
    groups: Vec<(String, String, usize)>,
    at: Vec<(f32, f32)>,
    width: f32,
    top: f32,
    height: f32,
    pool: Rc<VecModel<PickItem>>,
    slots: Vec<Option<Slot>>,
    wanted: Wanted,
    /// wanted whatever is in view: pack covers, and what is loaded ahead
    also: HashSet<String>,
    /// looked at large before it is sent
    preview: Option<Pick>,
    /// counts searches, so a late answer to an older one is dropped
    search: Arc<AtomicU64>,
}

impl Default for Grid {
    fn default() -> Self {
        Grid {
            kind: 0,
            query: String::new(),
            items: vec![],
            groups: vec![],
            at: vec![],
            width: 0.0,
            top: 0.0,
            height: 0.0,
            pool: Rc::new(VecModel::default()),
            slots: vec![],
            wanted: Wanted::default(),
            also: HashSet::new(),
            preview: None,
            search: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl Grid {
    fn tile(&self) -> f32 {
        match self.kind {
            2 => 76.0,
            3 => 92.0,
            _ => 36.0,
        }
    }

    /// Another list: what the old one was still loading is let go.
    fn fill(&mut self, win: &ConversationWindow, items: Vec<Pick>, groups: Vec<(String, String, usize)>) {
        self.also.clear();
        self.wanted.set(HashSet::new());
        self.items = items;
        self.groups = groups;
        self.layout(win);
    }

    fn fill_flat(&mut self, win: &ConversationWindow, items: Vec<Pick>) {
        let n = items.len();
        self.fill(win, items, vec![(String::new(), String::new(), n)]);
    }

    fn layout(&mut self, win: &ConversationWindow) {
        let tile = self.tile();
        let cols = (((self.width - 4.0) / tile).floor() as usize).max(1);
        let mut y = 0.0;
        self.at.clear();
        let mut heads = vec![];
        for (name, icon, n) in &self.groups {
            if !name.is_empty() {
                heads.push(GridHead { name: name.into(), icon: icon.into(), y });
                y += HEAD;
            }
            self.at.extend((0..*n).map(|i| ((i % cols) as f32 * tile, y + (i / cols) as f32 * tile)));
            y += n.div_ceil(cols) as f32 * tile;
        }
        for (i, s) in self.slots.iter_mut().enumerate() {
            if s.take().is_some() {
                self.pool.set_row_data(i, PickItem::default());
            }
        }
        let st = win.global::<ConvState>();
        st.set_grid_heads(ModelRc::new(VecModel::from(heads)));
        st.set_grid_height(y);
        st.set_grid_tile(tile);
    }

    /// Puts the cells in view into the window's pool.
    fn show(&mut self, app: Option<&App>, win: &ConversationWindow) {
        if self.width <= 0.0 || self.height <= 0.0 {
            return;
        }
        loop {
            let tile = self.tile();
            let pad = if self.kind == 1 { tile } else { self.height * 0.5 };
            let lo = self.at.partition_point(|p| p.1 + tile <= self.top - pad);
            let hi = self.at.partition_point(|p| p.1 < self.top + self.height + pad).max(lo);
            if hi - lo > self.slots.len() {
                let more = hi - lo + (self.width / tile) as usize * 2 - self.slots.len();
                self.slots.iter_mut().for_each(|s| *s = None);
                self.slots.extend(std::iter::repeat_n(None, more));
                for i in 0..self.pool.row_count() {
                    self.pool.set_row_data(i, PickItem::default());
                }
                self.pool.extend(std::iter::repeat_n(PickItem::default(), more));
                win.global::<ConvState>().set_grid_cells(ModelRc::from(self.pool.clone()));
            }
            self.wanted.set(self.items[lo..hi].iter().filter_map(|i| i.picture()).map(|p| p.0).chain(self.also.iter().cloned()).chain(self.preview.as_ref().and_then(|p| p.full()).map(|p| p.0)).collect());
            let mut dead = vec![];
            for i in lo..hi {
                let slot = i % self.slots.len();
                let had = self.slots[slot];
                if had == Some(Slot { item: i, pic: true }) {
                    continue;
                }
                let it = &self.items[i];
                let mut cell = PickItem { key: it.key().into(), shown: true, x: self.at[i].0, y: self.at[i].1, ..Default::default() };
                match it {
                    Pick::Emoji(e) => cell.label = (*e).into(),
                    Pick::Sticker(s) => cell.label = s.emoji.clone().unwrap_or_default().into(),
                    _ => {}
                }
                let mut pic = self.kind == 1;
                if let (Some(app), Some((key, url))) = (app, it.picture()) {
                    if self.kind == 3 && app.pictures.failed(&key) {
                        dead.push(i);
                        continue;
                    }
                    if let Some(p) = picture(app, &key, &url, TILE_SIDE, &self.wanted) {
                        pic = true;
                        cell.has_picture = true;
                        cell.picture = p.0;
                        (cell.frames, cell.frame_ms) = app.pictures.frames(&key);
                    }
                }
                let now = Some(Slot { item: i, pic });
                if had != now {
                    self.slots[slot] = now;
                    self.pool.set_row_data(slot, cell);
                }
            }
            // cells that went out of view stop playing
            for (k, s) in self.slots.iter_mut().enumerate() {
                if s.is_some_and(|s| s.item < lo || s.item >= hi) {
                    *s = None;
                    self.pool.set_row_data(k, PickItem::default());
                }
            }
            if dead.is_empty() {
                return;
            }
            // a GIF whose host turned us away leaves the grid instead of sitting there as an empty tile
            for i in dead.into_iter().rev() {
                self.items.remove(i);
            }
            self.groups = vec![(String::new(), String::new(), self.items.len())];
            self.layout(win);
        }
    }
}

fn picture(app: &App, key: &str, url: &str, side: u32, wanted: &Wanted) -> Option<(slint::Image, f32)> {
    let svc = app.session()?.stickers().clone();
    let url = url.to_string();
    app.pictures.get_drawer(key, side, wanted, move || async move {
        // one more try after a moment: web GIF hosts often drop a request when many are asked for at once
        for again in [true, false] {
            match svc.picture(&url).await {
                Ok(b) => return b.map(|b| b.to_vec()),
                Err(_) if again => tokio::time::sleep(Duration::from_millis(1200)).await,
                Err(_) => {}
            }
        }
        None
    })
}

/// A sticker or GIF was clicked: it shows large, with Back and Send. An empty key goes back to the grid.
pub fn preview(app: &App, conv: &Conv, key: &str) {
    let mut g = conv.grid.borrow_mut();
    g.preview = g.items.iter().find(|i| !key.is_empty() && i.key() == key).cloned();
    if g.preview.is_none() {
        conv.win.global::<ConvState>().set_preview(PickItem::default());
        return;
    }
    // what the picture cache lets through is set here
    g.show(Some(app), &conv.win);
    show_preview(app, &conv.win, &g);
}

/// The tile's own picture until the full one is in.
fn show_preview(app: &App, win: &ConversationWindow, g: &Grid) {
    let Some(p) = &g.preview else { return };
    let mut cell = PickItem { key: p.key().into(), shown: true, ..Default::default() };
    for (at, side) in [(p.full(), PREVIEW_SIDE), (p.picture(), TILE_SIDE)] {
        let Some((key, url)) = at else { continue };
        if let Some(pic) = picture(app, &key, &url, side, &g.wanted) {
            cell.has_picture = true;
            cell.picture = pic.0;
            (cell.frames, cell.frame_ms) = app.pictures.frames(&key);
            break;
        }
    }
    win.global::<ConvState>().set_preview(cell);
}

fn emoji(win: &ConversationWindow, g: &mut Grid) {
    let q = g.query.trim().to_lowercase();
    if q.is_empty() {
        let items = groups().iter().flat_map(|(_, v)| v.iter().map(|(e, _)| Pick::Emoji(e))).collect();
        let heads = groups().iter().map(|(n, v)| (n.clone(), icon_of(n, v.first().map(|x| x.0.as_str()).unwrap_or("•")), v.len())).collect();
        g.fill(win, items, heads);
    } else {
        g.fill_flat(win, groups().iter().flat_map(|(_, v)| v.iter()).filter(|(_, n)| n.contains(&q)).map(|(e, _)| Pick::Emoji(e)).collect());
    }
}

fn note(win: &ConversationWindow, text: &str) {
    win.global::<ConvState>().set_grid_note(text.into());
}

/// The drawer opened on a tab (1 emoji, 2 stickers, 3 GIFs), or closed (0).
pub fn opened(app: &App, conv: &Rc<Conv>, kind: i32) {
    if !(1..=3).contains(&kind) {
        let mut g = conv.grid.borrow_mut();
        g.also.clear();
        g.wanted.set(HashSet::new());
        g.search.fetch_add(1, Relaxed);
        drop(g);
        // the list goes once the drawer has slid away
        let c = Rc::downgrade(conv);
        slint::Timer::single_shot(Duration::from_millis(400), move || {
            if let Some(c) = c.upgrade() {
                if !(1..=3).contains(&c.win.get_drawer()) {
                    let mut g = c.grid.borrow_mut();
                    g.kind = 0;
                    g.preview = None;
                    c.win.global::<ConvState>().set_preview(PickItem::default());
                    g.fill_flat(&c.win, vec![]);
                    drop(g);
                    ui(|app| {
                        if !app.convs.borrow().values().any(|c| (1..=3).contains(&c.win.get_drawer())) {
                            app.pictures.drawer_closed();
                        }
                    });
                }
            }
        });
        return;
    }
    {
        let mut g = conv.grid.borrow_mut();
        g.kind = kind;
        g.query.clear();
        g.preview = None;
        conv.win.global::<ConvState>().set_preview(PickItem::default());
        g.top = 0.0;
        g.search.fetch_add(1, Relaxed);
    }
    note(&conv.win, "");
    fill(app, conv);
    preload(app, conv);
}

pub fn searched(app: &App, conv: &Conv, query: &str) {
    {
        let mut g = conv.grid.borrow_mut();
        g.query = query.to_string();
        g.top = 0.0;
    }
    fill(app, conv);
}

fn fill(app: &App, conv: &Conv) {
    let kind = conv.grid.borrow().kind;
    match kind {
        1 => {
            let mut g = conv.grid.borrow_mut();
            emoji(&conv.win, &mut g);
            note(&conv.win, if g.items.is_empty() { "Nothing found" } else { "" });
            g.show(Some(app), &conv.win);
        }
        2 => stickers(app, conv),
        3 => gifs(app, conv),
        _ => {}
    }
}

/// For the demo window, which has no app behind it.
pub fn demo(win: &ConversationWindow, g: &mut Grid, width: f32, top: f32, height: f32) {
    if g.kind == 0 {
        g.kind = 1;
        emoji(win, g);
    }
    (g.top, g.height) = (top, height);
    if g.width != width {
        g.width = width;
        g.layout(win);
    }
    g.show(None, win);
}

/// The grid was scrolled or resized.
pub fn moved(app: &App, conv: &Conv, width: f32, top: f32, height: f32) {
    let mut g = conv.grid.borrow_mut();
    (g.top, g.height) = (top, height);
    if (g.width - width).abs() > 0.5 {
        g.width = width;
        g.layout(&conv.win);
    }
    g.show(Some(app), &conv.win);
}

/// Pictures came in: the grid and the pack covers show them.
pub fn pictures_arrived(app: &App, conv: &Conv) {
    let mut g = conv.grid.borrow_mut();
    g.show(Some(app), &conv.win);
    show_preview(app, &conv.win, &g);
    if g.kind == 3 && g.items.is_empty() {
        note(&conv.win, "Nothing found");
    }
    if g.kind == 2 {
        if let Some(s) = app.session() {
            let state = s.stickers().state();
            shelves(app, conv, &mut g, &state.packs.iter().filter(|p| p.installed).collect::<Vec<_>>());
        }
    }
}

/// Before anyone asks: the account's stickers, what is trending, and the first few of its pictures when they are small.
fn preload(app: &App, conv: &Rc<Conv>) {
    let Some(s) = app.session() else { return };
    let svc = s.stickers().clone();
    let known = GIF_PAGES.with(|p| p.borrow().get("").is_some_and(|(at, _)| at.elapsed() < GIF_PAGE_FOR));
    if known && svc.loaded() {
        return;
    }
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        if !svc.loaded() {
            svc.refresh().await;
        }
        if known || !svc.gifs().map(|g| g.enabled).unwrap_or(false) {
            return;
        }
        let Ok(page) = svc.api().search_gifs("gif", "", 1).await else { return };
        ui(move |app| {
            if let Some(c) = app.convs.borrow().get(&room) {
                let mut g = c.grid.borrow_mut();
                let small = |i: &&GifItem| gif_url(i) != i.full.as_ref().and_then(|f| f.url.clone());
                if g.kind != 0 {
                    let first: Vec<String> = page.items.iter().filter(small).take(12).filter_map(gif_url).collect();
                    g.also.extend(first.iter().map(|u| format!("gif:{u}")));
                    g.show(Some(app), &c.win);
                    for u in first {
                        picture(app, &format!("gif:{u}"), &u, TILE_SIDE, &g.wanted);
                    }
                }
            }
            keep_page("", page);
        });
    });
}

thread_local! {
    /// answered searches, so going back to one (or reopening the drawer) shows it at once
    static GIF_PAGES: RefCell<HashMap<String, (Instant, GifPage)>> = RefCell::new(HashMap::new());
}

fn keep_page(q: &str, page: GifPage) {
    GIF_PAGES.with(|p| {
        let mut p = p.borrow_mut();
        p.retain(|_, (at, _)| at.elapsed() < GIF_PAGE_FOR);
        if p.len() >= 40 {
            if let Some(old) = p.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
                p.remove(&old);
            }
        }
        p.insert(q.to_string(), (Instant::now(), page));
    });
}

fn shelves(app: &App, conv: &Conv, g: &mut Grid, installed: &[&StickerPack]) {
    // the shelf strip, as on Android: recent, favourites, then each installed pack by its cover
    let mut list = vec![
        PickItem { key: "recent".into(), label: "🕘".into(), ..Default::default() },
        PickItem { key: "fav".into(), label: "⭐".into(), ..Default::default() },
    ];
    let cover = |p: &StickerPack| p.cover.as_ref().or_else(|| p.stickers.as_ref().and_then(|l| l.first())).and_then(sticker_url);
    g.also.extend(installed.iter().filter_map(|p| cover(p)).map(|u| format!("sticker:{u}")));
    g.show(Some(app), &conv.win);
    for p in installed {
        let pic = cover(p).and_then(|u| picture(app, &format!("sticker:{u}"), &u, TILE_SIDE, &g.wanted));
        list.push(PickItem {
            key: format!("pack:{}", p.id.clone().unwrap_or_default()).into(),
            label: p.title.as_deref().and_then(|t| t.chars().next()).map(|c| c.to_string()).unwrap_or_default().into(),
            has_picture: pic.is_some(),
            picture: pic.map(|p| p.0).unwrap_or_default(),
            ..Default::default()
        });
    }
    // only what changed is drawn anew
    let st = conv.win.global::<ConvState>();
    let now = st.get_sticker_shelves();
    if now.row_count() == list.len() {
        for (i, x) in list.into_iter().enumerate() {
            if now.row_data(i).is_none_or(|o| o.key != x.key || o.has_picture != x.has_picture) {
                now.set_row_data(i, x);
            }
        }
    } else {
        st.set_sticker_shelves(ModelRc::new(VecModel::from(list)));
    }
}

/// Fills the grid with the picked shelf, or with what matches the search.
pub fn stickers(app: &App, conv: &Conv) {
    let Some(s) = app.session() else { return };
    let win = &conv.win;
    let svc: Arc<StickerService> = s.stickers().clone();
    let state = svc.state();
    let installed: Vec<&StickerPack> = state.packs.iter().filter(|p| p.installed).collect();
    if state.recents.is_empty() && state.favourites.is_empty() && installed.is_empty() && !svc.loaded() {
        let room = conv.room_id.clone();
        conv.grid.borrow_mut().fill_flat(win, vec![]);
        tokio::spawn(async move {
            svc.refresh().await;
            if !svc.loaded() {
                return;
            }
            ui(move |app| {
                if let Some(c) = app.convs.borrow().get(&room).cloned() {
                    if c.win.get_drawer() == 2 {
                        stickers(app, &c);
                    }
                }
            });
        });
        return;
    }
    let mut shelf = win.get_sticker_shelf().to_string();
    let packs = || installed.iter().map(|p| format!("pack:{}", p.id.clone().unwrap_or_default()));
    if shelf.is_empty() || !(shelf == "recent" || shelf == "fav" || packs().any(|k| k == shelf)) {
        shelf = if !state.recents.is_empty() { "recent".into() } else if !state.favourites.is_empty() { "fav".into() } else { packs().next().unwrap_or("fav".into()) };
        win.set_sticker_shelf(shelf.clone().into());
    }
    let mut g = conv.grid.borrow_mut();
    let q = g.query.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut fresh = |s: &&Sticker| s.id.as_ref().is_some_and(|i| seen.insert(i.clone()));
    let list: Vec<Sticker> = if !q.is_empty() {
        let hit = |s: &&Sticker| s.emoji.as_deref().is_some_and(|e| e.contains(&q)) || s.keywords.as_deref().is_some_and(|k| k.to_lowercase().contains(&q));
        let all = state.favourites.iter().chain(&state.mine).chain(installed.iter().flat_map(|p| p.stickers.iter().flatten()));
        all.filter(hit).filter(&mut fresh).cloned().collect()
    } else if shelf == "recent" {
        state.recents.iter().filter(&mut fresh).cloned().collect()
    } else if shelf == "fav" {
        state.favourites.iter().filter(&mut fresh).cloned().collect()
    } else {
        let id = shelf.trim_start_matches("pack:");
        installed.iter().filter(|p| p.id.as_deref() == Some(id)).flat_map(|p| p.stickers.iter().flatten()).filter(&mut fresh).cloned().collect()
    };
    note(win, match () {
        _ if !list.is_empty() => "",
        _ if !q.is_empty() => "Nothing found",
        _ if shelf == "recent" => "No recent stickers",
        _ if shelf == "fav" => "No favourites yet",
        _ => "",
    });
    g.fill_flat(win, list.into_iter().map(|s| Pick::Sticker(Box::new(s))).collect());
    g.show(Some(app), win);
    shelves(app, conv, &mut g, &installed);
}

fn show_page(app: &App, conv: &Conv, page: &GifPage) {
    let mut g = conv.grid.borrow_mut();
    g.fill_flat(&conv.win, page.items.iter().map(|i| Pick::Gif(Box::new(i.clone()))).collect());
    g.show(Some(app), &conv.win);
    note(&conv.win, if g.items.is_empty() { "Nothing found" } else { "" });
}

/// Trending GIFs, or a search: kept answers show at once, typing waits for a pause, and only the newest search is shown.
fn gifs(app: &App, conv: &Conv) {
    let Some(s) = app.session() else { return };
    let q = conv.grid.borrow().query.trim().to_lowercase();
    let (counter, mine) = {
        let c = conv.grid.borrow().search.clone();
        let n = c.fetch_add(1, Relaxed) + 1;
        (c, n)
    };
    let kept = GIF_PAGES.with(|p| p.borrow().get(&q).filter(|(at, _)| at.elapsed() < GIF_PAGE_FOR).map(|(_, page)| page.clone()));
    if let Some(page) = kept {
        show_page(app, conv, &page);
        return;
    }
    {
        // the last results stay up while the new ones are looked for; a first search shows plain tiles
        let mut g = conv.grid.borrow_mut();
        if !g.items.iter().any(|i| matches!(i, Pick::Gif(_))) {
            g.fill_flat(&conv.win, (0..15).map(|_| Pick::Blank).collect());
            g.show(Some(app), &conv.win);
            note(&conv.win, "");
        }
    }
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        if !q.is_empty() {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        if counter.load(Relaxed) != mine {
            return;
        }
        let page = s.stickers().api().search_gifs("gif", &q, 1).await;
        ui(move |app| {
            let page = match page {
                Ok(p) => {
                    for u in p.items.iter().filter_map(gif_url) {
                        app.pictures.retry_failed(&format!("gif:{u}"));
                    }
                    keep_page(&q, p.clone());
                    Some(p)
                }
                Err(e) => {
                    log::warn!("gif search failed: {e}");
                    None
                }
            };
            let Some(c) = app.convs.borrow().get(&room).cloned() else { return };
            if counter.load(Relaxed) != mine || c.win.get_drawer() != 3 {
                return;
            }
            match page {
                Some(p) => show_page(app, &c, &p),
                None => {
                    c.grid.borrow_mut().fill_flat(&c.win, vec![]);
                    note(&c.win, "The search did not answer");
                }
            }
        });
    });
}

pub fn send_sticker(app: &App, conv: &Conv, key: &str) {
    let Some(st) = conv.grid.borrow().preview.iter().find_map(|i| match i { Pick::Sticker(s) if s.id.as_deref() == Some(key) => Some(s.clone()), _ => None }) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        let sent = match s.stickers().send(&room, &st, None).await {
            Ok(None) => Ok(()),
            // An encrypted chat: the server can't write into it, so this computer sends the picture sealed.
            Ok(Some(bytes)) => {
                let r = s.send_file(&room, bytes, &st.file_name(), "image/webp", None).await;
                if r.is_ok() {
                    s.stickers().used(st.id.as_deref().unwrap_or_default()).await;
                }
                r.map(|_| ())
            }
            Err(e) => Err(e),
        };
        match sent {
            Ok(()) => crate::sounds::play(crate::sounds::Kind::Out),
            Err(e) => {
                let msg = friendly(&e);
                ui(move |app| {
                    let conv = app.convs.borrow().get(&room).cloned();
                    if let Some(c) = conv {
                        c.win.set_notice(format!("Not sent: {msg}").into());
                    }
                });
            }
        }
    });
}

pub fn send_gif(app: &App, conv: &Conv, key: &str) {
    let Some(g) = conv.grid.borrow().preview.iter().find_map(|i| match i { Pick::Gif(g) if g.id.as_deref() == Some(key) => Some(g.clone()), _ => None }) else { return };
    let Some(s) = app.session() else { return };
    let room = conv.room_id.clone();
    tokio::spawn(async move {
        let _seen = s.sending(&room, "gif");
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
