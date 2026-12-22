//! Sticker packs and GIF search (port of Stickers.cs).
//!
//! Sticker packs live on the Hearth server (1.3.0+). Each account's installed packs, their order, favourites,
//! recently sent and own stickers are kept there and follow the person to every device; the server says
//! `stickers.changed` when they move. GIF and sticker search also goes through the server, which holds the only
//! key, so no app has one.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::broadcast;

use crate::api::{escape, ApiClient, UploadSource};
use crate::error::{Error, Result};
use crate::models::{null_default, Message};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sticker {
    pub id: Option<String>,
    pub pack_id: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub mine: bool,
    pub emoji: Option<String>,
    pub keywords: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub width: i32,
    #[serde(deserialize_with = "null_default")]
    pub height: i32,
    #[serde(deserialize_with = "null_default")]
    pub animated: bool,
    pub url: Option<String>,
    pub thumb: Option<String>,
}

impl Sticker {
    /// The attachment name a sent sticker gets, which every client shows as a sticker.
    pub fn file_name(&self) -> String {
        format!("sticker-{}.webp", self.id.as_deref().unwrap_or(""))
    }

    /// Whether the sticker fits a search: its emoji contains the query, or its keywords do (ignoring case).
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim();
        if q.is_empty() {
            return true;
        }
        if self.emoji.as_deref().map(|e| !e.is_empty() && e.contains(q)).unwrap_or(false) {
            return true;
        }
        self.keywords.as_deref().map(|k| k.to_lowercase().contains(&q.to_lowercase())).unwrap_or(false)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StickerPack {
    pub id: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub licence: Option<String>,
    pub source: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub is_default: bool,
    #[serde(deserialize_with = "null_default")]
    pub animated: bool,
    #[serde(deserialize_with = "null_default")]
    pub count: i32,
    pub cover: Option<Sticker>,
    #[serde(deserialize_with = "null_default")]
    pub installed: bool,
    pub stickers: Option<Vec<Sticker>>,
}

impl StickerPack {
    /// "Author · Licence", the licence cut before any long explanation.
    pub fn credit(&self) -> String {
        let mut licence = self.licence.clone().unwrap_or_default();
        if let Some(cut) = licence.find(" — ") {
            if cut > 0 {
                licence.truncate(cut);
            }
        }
        [self.author.clone().unwrap_or_default(), licence].into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

/// One account's stickers as the server keeps them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StickerState {
    #[serde(deserialize_with = "null_default")]
    pub rev: i64,
    #[serde(deserialize_with = "null_default")]
    pub packs: Vec<StickerPack>,
    #[serde(deserialize_with = "null_default")]
    pub favourites: Vec<Sticker>,
    #[serde(deserialize_with = "null_default")]
    pub recents: Vec<Sticker>,
    #[serde(deserialize_with = "null_default")]
    pub mine: Vec<Sticker>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RevEnvelope {
    #[serde(deserialize_with = "null_default")]
    pub rev: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GifMedia {
    pub url: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub width: i32,
    #[serde(deserialize_with = "null_default")]
    pub height: i32,
    pub mime: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GifItem {
    pub id: Option<String>,
    pub title: Option<String>,
    pub preview: Option<GifMedia>,
    pub full: Option<GifMedia>,
}

impl GifItem {
    /// A safe file name for sending it: the id's letters, digits, `_` and `-` (at most 40), and an extension
    /// from the full picture's type.
    pub fn file_name(&self) -> String {
        let ext = match self.full.as_ref().and_then(|f| f.mime.as_deref()) {
            Some("image/webp") => ".webp",
            Some("image/png") => ".png",
            _ => ".gif",
        };
        let safe: String = self.id.as_deref().unwrap_or("gif").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(40).collect();
        format!("{}{ext}", if safe.is_empty() { "gif" } else { &safe })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GifPage {
    #[serde(deserialize_with = "null_default")]
    pub items: Vec<GifItem>,
    #[serde(deserialize_with = "null_default")]
    pub page: i32,
    #[serde(deserialize_with = "null_default")]
    pub has_next: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GifStatus {
    #[serde(deserialize_with = "null_default")]
    pub enabled: bool,
    pub provider: Option<String>,
    pub placeholder: Option<String>,
}

impl GifStatus {
    /// KLIPY wants its own name on the search box; the web search is just GIFs.
    pub fn label(&self) -> &'static str {
        if self.provider.as_deref() == Some("klipy") {
            "KLIPY"
        } else {
            "GIFs"
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PacksEnvelope {
    packs: Option<Vec<StickerPack>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PackEnvelope {
    pack: Option<StickerPack>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MySticker {
    sticker: Option<Sticker>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MessageEnvelope {
    message: Option<Message>,
}

impl ApiClient {
    pub async fn my_stickers(&self) -> Result<StickerState> {
        self.get_json("api/stickers/me").await
    }

    pub async fn sticker_packs(&self) -> Result<Vec<StickerPack>> {
        let env: PacksEnvelope = self.get_json("api/stickers/packs").await?;
        Ok(env.packs.unwrap_or_default())
    }

    pub async fn sticker_pack(&self, pack_id: &str) -> Result<Option<StickerPack>> {
        let env: PackEnvelope = self.get_json(&format!("api/stickers/packs/{}", escape(pack_id))).await?;
        Ok(env.pack)
    }

    pub async fn set_sticker_pack_installed(&self, pack_id: &str, installed: bool) -> Result<RevEnvelope> {
        let path = format!("api/stickers/me/packs/{}", escape(pack_id));
        if installed {
            self.put_json(&path, &json!({})).await
        } else {
            self.delete_json(&path).await
        }
    }

    pub async fn order_sticker_packs(&self, pack_ids: &[String]) -> Result<RevEnvelope> {
        self.put_json("api/stickers/me/order", &json!({ "packs": pack_ids })).await
    }

    pub async fn set_sticker_favourite(&self, sticker_id: &str, favourite: bool) -> Result<RevEnvelope> {
        let path = format!("api/stickers/me/favourites/{}", escape(sticker_id));
        if favourite {
            self.put_json(&path, &json!({})).await
        } else {
            self.delete_json(&path).await
        }
    }

    pub async fn sticker_used(&self, sticker_id: &str) -> Result<RevEnvelope> {
        self.post_json(&format!("api/stickers/me/recents/{}", escape(sticker_id)), &json!({})).await
    }

    /// Posts the sticker as an ordinary picture message. Encrypted chats answer 409: send the picture sealed instead.
    pub async fn send_sticker(&self, room_id: &str, sticker_id: &str, reply_to: Option<&str>) -> Result<Option<Message>> {
        let mut payload = json!({ "stickerId": sticker_id });
        if let Some(r) = reply_to.filter(|r| !r.is_empty()) {
            payload["replyTo"] = json!(r);
        }
        let env: MessageEnvelope = self.post_json(&format!("api/rooms/{}/stickers", escape(room_id)), &payload).await?;
        Ok(env.message)
    }

    /// Keeps a picture (PNG, GIF, WebP, JPEG) as one of the person's own stickers; the server converts it.
    pub async fn add_my_sticker(&self, content: impl Into<UploadSource>, file_name: &str, mime: &str) -> Result<Option<Sticker>> {
        let env: MySticker = self.upload_json("api/stickers/me/mine", content.into(), file_name, mime).await?;
        Ok(env.sticker)
    }

    pub async fn delete_my_sticker(&self, sticker_id: &str) -> Result<RevEnvelope> {
        self.delete_json(&format!("api/stickers/me/mine/{}", escape(sticker_id))).await
    }

    pub async fn gif_status(&self) -> Result<GifStatus> {
        self.get_json("api/gifs/status").await
    }

    /// `kind` is "gif" or "sticker". An empty query asks for what is trending.
    pub async fn search_gifs(&self, kind: &str, query: &str, page: i32) -> Result<GifPage> {
        let path = if query.trim().is_empty() {
            format!("api/gifs/trending?kind={kind}&page={page}")
        } else {
            format!("api/gifs/search?kind={kind}&page={page}&q={}", escape(query.trim()))
        };
        self.get_json(&path).await
    }
}

const MAX_WEB_BYTES: usize = 12 * 1024 * 1024;
const CACHE_ENTRIES: usize = 400;
/// All kept pictures together: web GIFs can be megabytes each.
const CACHE_BYTES: usize = 48 * 1024 * 1024;

struct Cache {
    bytes: HashMap<String, Arc<Vec<u8>>>,
    order: VecDeque<String>,
    size: usize,
}

/// One account's stickers, kept current: call [`StickerService::refresh`] on start and whenever the server says
/// `stickers.changed` ([`StickerService::on_server_changed`]); subscribe to [`StickerService::subscribe_changed`].
/// `supported()` turns false on a server without sticker packs, so the app can hide them.
pub struct StickerService {
    api: ApiClient,
    state: Mutex<StickerState>,
    refreshing: AtomicBool,
    /// asked again while a refresh was on its way: one more follows it
    refresh_again: AtomicBool,
    /// changes shown here but not yet confirmed; until the last one is, the server's list does not replace ours
    unsaved: AtomicUsize,
    /// changes go to the server one at a time, in the order they were made
    saving: tokio::sync::Mutex<()>,
    supported: AtomicBool,
    loaded: AtomicBool,
    gifs: Mutex<Option<GifStatus>>,
    cache: Mutex<Cache>,
    changed: broadcast::Sender<()>,
}

fn web_client() -> &'static reqwest::Client {
    static WEB: OnceLock<reqwest::Client> = OnceLock::new();
    WEB.get_or_init(|| {
        crate::tls::http_builder()
            .timeout(Duration::from_secs(20))
            .user_agent(crate::api::default_user_agent())
            .build()
            .expect("a plain HTTP client always builds")
    })
}

impl StickerService {
    pub fn new(api: ApiClient) -> Arc<Self> {
        let (changed, _) = broadcast::channel(16);
        Arc::new(StickerService {
            api,
            state: Mutex::new(StickerState::default()),
            refreshing: AtomicBool::new(false),
            refresh_again: AtomicBool::new(false),
            unsaved: AtomicUsize::new(0),
            saving: tokio::sync::Mutex::new(()),
            supported: AtomicBool::new(true),
            loaded: AtomicBool::new(false),
            gifs: Mutex::new(None),
            cache: Mutex::new(Cache { bytes: HashMap::new(), order: VecDeque::new(), size: 0 }),
            changed,
        })
    }

    pub fn api(&self) -> &ApiClient {
        &self.api
    }

    /// Fires after every refresh and every local change.
    pub fn subscribe_changed(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn supported(&self) -> bool {
        self.supported.load(Ordering::SeqCst)
    }

    pub fn loaded(&self) -> bool {
        self.loaded.load(Ordering::SeqCst)
    }

    /// How the server searches GIFs (`None` until known, or on a server without GIF search).
    pub fn gifs(&self) -> Option<GifStatus> {
        self.gifs.lock().clone()
    }

    pub fn state(&self) -> StickerState {
        self.state.lock().clone()
    }

    pub fn is_favourite(&self, sticker_id: &str) -> bool {
        self.state.lock().favourites.iter().any(|s| s.id.as_deref() == Some(sticker_id))
    }

    /// The server sticker a received attachment name stands for (`sticker-<id>.webp`), or `None`.
    pub fn sticker_id_from_file_name(file_name: Option<&str>) -> Option<String> {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"^sticker-([A-Za-z0-9_-]{8,32})\.webp$").unwrap());
        re.captures(file_name?).map(|c| c[1].to_string())
    }

    /// A picture from another site: `https` only, without any cookie, refused past 12 MB. Not kept.
    pub async fn web_picture(url: &str) -> Result<Vec<u8>> {
        if !url.get(..8).is_some_and(|h| h.eq_ignore_ascii_case("https://")) {
            return Err(Error::InvalidOperation("Not a web picture.".into()));
        }
        let mut resp = web_client().get(url).send().await?.error_for_status()?;
        if resp.content_length().map(|l| l as usize > MAX_WEB_BYTES).unwrap_or(false) {
            return Err(Error::InvalidOperation("That picture is too big.".into()));
        }
        let mut data = Vec::new();
        while let Some(part) = resp.chunk().await? {
            if data.len() + part.len() > MAX_WEB_BYTES {
                return Err(Error::InvalidOperation("That picture is too big.".into()));
            }
            data.extend_from_slice(&part);
        }
        Ok(data)
    }

    /// A picture's bytes, kept for a while (400 pictures, 48 MB). Server paths (`/api/...`) go with the account's session;
    /// `https` addresses (GIF results on other sites) go without any cookie and are refused past 12 MB.
    pub async fn picture(&self, url: &str) -> Result<Option<Arc<Vec<u8>>>> {
        if url.is_empty() {
            return Ok(None);
        }
        if let Some(hit) = self.cache.lock().bytes.get(url) {
            return Ok(Some(hit.clone()));
        }
        let data = if url.starts_with('/') {
            self.api.get_bytes(url.trim_start_matches('/'), None).await?
        } else if url.get(..8).is_some_and(|h| h.eq_ignore_ascii_case("https://")) {
            Self::web_picture(url).await?
        } else {
            return Ok(None);
        };
        let data = Arc::new(data);
        let mut cache = self.cache.lock();
        if !cache.bytes.contains_key(url) {
            cache.bytes.insert(url.to_string(), data.clone());
            cache.order.push_back(url.to_string());
            cache.size += data.len();
            while cache.order.len() > CACHE_ENTRIES || (cache.size > CACHE_BYTES && cache.order.len() > 1) {
                let Some(old) = cache.order.pop_front() else { break };
                if let Some(b) = cache.bytes.remove(&old) {
                    cache.size -= b.len();
                }
            }
        }
        Ok(Some(data))
    }

    /// Fetch the account's stickers (and, the first time, how GIF search works). Offline keeps what we had; a
    /// 404 means this server has no sticker packs.
    pub async fn refresh(&self) {
        self.refresh_again.store(true, Ordering::SeqCst);
        if self.refreshing.swap(true, Ordering::SeqCst) {
            return;
        }
        while self.refresh_again.swap(false, Ordering::SeqCst) {
            match self.api.my_stickers().await {
                Ok(state) => {
                    if self.unsaved.load(Ordering::SeqCst) == 0 {
                        *self.state.lock() = state;
                    }
                    self.supported.store(true, Ordering::SeqCst);
                    self.loaded.store(true, Ordering::SeqCst);
                    if self.gifs.lock().is_none() {
                        if let Ok(g) = self.api.gif_status().await {
                            *self.gifs.lock() = Some(g);
                        }
                    }
                }
                Err(e) if e.api().map(|a| a.is_not_found()).unwrap_or(false) => self.supported.store(false, Ordering::SeqCst),
                Err(_) => {}
            }
        }
        self.refreshing.store(false, Ordering::SeqCst);
        let _ = self.changed.send(());
        if self.refresh_again.load(Ordering::SeqCst) {
            Box::pin(self.refresh()).await;
        }
    }

    /// Shows a change at once, sends it after the ones before it, then takes the server's word.
    async fn change(&self, show: impl FnOnce(&mut StickerState), save: impl std::future::Future<Output = Result<RevEnvelope>>) -> Result<()> {
        self.unsaved.fetch_add(1, Ordering::SeqCst);
        show(&mut self.state.lock());
        let _ = self.changed.send(());
        let done = {
            let _turn = self.saving.lock().await;
            save.await
        };
        self.unsaved.fetch_sub(1, Ordering::SeqCst);
        self.refresh().await;
        done.map(|_| ())
    }

    /// For a `stickers.changed` frame: refetch when the server's count is ahead of ours (`None` = always).
    pub async fn on_server_changed(&self, rev: Option<i64>) {
        if rev.unwrap_or(i64::MAX) > self.state.lock().rev {
            self.refresh().await;
        }
    }

    pub async fn toggle_favourite(&self, sticker: &Sticker) -> Result<()> {
        let id = sticker.id.clone().unwrap_or_default();
        let on = !self.is_favourite(&id);
        self.change(
            |st| {
                if on {
                    st.favourites.insert(0, sticker.clone());
                } else {
                    st.favourites.retain(|s| s.id.as_deref() != Some(id.as_str()));
                }
            },
            self.api.set_sticker_favourite(&id, on),
        )
        .await
    }

    /// Keeps a picture as one of the person's own stickers, among the favourites.
    pub async fn keep(&self, bytes: Vec<u8>, file_name: &str, mime: &str) -> Result<()> {
        self.api.add_my_sticker(bytes, file_name, mime).await?;
        self.refresh().await;
        Ok(())
    }

    /// The server sticker a received attachment name stands for: one we know, or one made from its id.
    pub fn sticker_for(&self, file_name: Option<&str>) -> Option<Sticker> {
        let id = Self::sticker_id_from_file_name(file_name)?;
        let st = self.state.lock();
        let known = st.favourites.iter().chain(&st.recents).chain(&st.mine).chain(st.packs.iter().flat_map(|p| p.stickers.iter().flatten()));
        let known = known.filter(|s| s.id.as_deref() == Some(id.as_str())).cloned().next();
        Some(known.unwrap_or_else(|| Sticker {
            url: Some(format!("/api/stickers/files/{id}")),
            thumb: Some(format!("/api/stickers/files/{id}?size=160")),
            id: Some(id),
            ..Default::default()
        }))
    }

    /// Adds a pack to mine (last), or takes it out.
    pub async fn set_installed(&self, pack: &StickerPack, installed: bool) -> Result<()> {
        let id = pack.id.clone().unwrap_or_default();
        self.change(
            |st| {
                st.packs.retain(|p| p.id != pack.id);
                if installed {
                    st.packs.push(StickerPack { installed: true, ..pack.clone() });
                }
            },
            self.api.set_sticker_pack_installed(&id, installed),
        )
        .await
    }

    /// Move a pack up (negative) or down (positive) in the picker.
    pub async fn move_pack(&self, pack_id: &str, delta: i32) -> Result<()> {
        let mut ids: Vec<String> = self.state.lock().packs.iter().map(|p| p.id.clone().unwrap_or_default()).collect();
        let Some(at) = ids.iter().position(|i| i == pack_id) else { return Ok(()) };
        let to = at as i64 + delta as i64;
        if to < 0 || to >= ids.len() as i64 {
            return Ok(());
        }
        let id = ids.remove(at);
        ids.insert(to as usize, id);
        self.change(
            |st| {
                if let Some(at) = st.packs.iter().position(|p| p.id.as_deref() == Some(pack_id)) {
                    let pack = st.packs.remove(at);
                    st.packs.insert((to as usize).min(st.packs.len()), pack);
                }
            },
            self.api.order_sticker_packs(&ids),
        )
        .await
    }

    /// Sends a sticker. `Ok(None)` when the server posted it; otherwise (an encrypted chat) the sticker's bytes,
    /// which the app sends sealed like any picture, after which it should call [`StickerService::used`].
    pub async fn send(&self, room_id: &str, sticker: &Sticker, reply_to: Option<&str>) -> Result<Option<Vec<u8>>> {
        let id = sticker.id.clone().unwrap_or_default();
        match self.api.send_sticker(room_id, &id, reply_to).await {
            Ok(_) => Ok(None),
            Err(e) if e.api().map(|a| a.is_conflict()).unwrap_or(false) => {
                let url = sticker.url.clone().unwrap_or_default();
                Ok(Some(self.api.get_bytes(url.trim_start_matches('/'), None).await?))
            }
            Err(e) => Err(e),
        }
    }

    pub async fn used(&self, sticker_id: &str) {
        let _ = self.api.sticker_used(sticker_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_server_sticker_by_its_attachment_name() {
        assert_eq!(StickerService::sticker_id_from_file_name(Some("sticker-HqU5BnlcvUMcIP.webp")).as_deref(), Some("HqU5BnlcvUMcIP"));
        assert!(StickerService::sticker_id_from_file_name(Some("sticker-short.webp")).is_none());
        assert!(StickerService::sticker_id_from_file_name(Some("photo.webp")).is_none());
        assert!(StickerService::sticker_id_from_file_name(Some("sticker-../../etc.webp")).is_none());
        assert!(StickerService::sticker_id_from_file_name(None).is_none());
    }

    #[test]
    fn reads_the_servers_sticker_state() {
        let state: StickerState = serde_json::from_str(
            "{\"rev\":7,\"packs\":[{\"id\":\"neofox\",\"title\":\"Neofox\",\"author\":\"Volpeon\",\"licence\":\"CC BY-NC-SA 4.0 — https://x\",\"stickers\":[{\"id\":\"abcdefgh1\",\"emoji\":\"🦊\",\"keywords\":\"fox happy\",\"thumb\":\"/api/stickers/files/abcdefgh1?size=160\"}]}],\"favourites\":[],\"recents\":[],\"mine\":[]}",
        )
        .unwrap();
        assert_eq!(state.rev, 7);
        assert_eq!(state.packs[0].credit(), "Volpeon · CC BY-NC-SA 4.0");
        let sticker = &state.packs[0].stickers.as_ref().unwrap()[0];
        assert_eq!(sticker.file_name(), "sticker-abcdefgh1.webp");
        assert!(sticker.matches("FOX"));
        assert!(sticker.matches("🦊"));
        assert!(!sticker.matches("cat"));
    }

    #[test]
    fn names_sent_gifs_safely() {
        let gif = GifItem { id: Some("../a b/c".into()), full: Some(GifMedia { mime: Some("image/webp".into()), ..Default::default() }), ..Default::default() };
        assert_eq!(gif.file_name(), "abc.webp");
        assert_eq!(GifItem { id: Some("///".into()), ..Default::default() }.file_name(), "gif.gif");
        assert_eq!(GifStatus { provider: Some("klipy".into()), ..Default::default() }.label(), "KLIPY");
        assert_eq!(GifStatus { provider: Some("web".into()), ..Default::default() }.label(), "GIFs");
    }
}
