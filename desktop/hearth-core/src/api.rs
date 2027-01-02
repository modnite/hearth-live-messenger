//! The HTTP side of the Hearth contract (docs/API.md, server/src/routes.ts). Port of HearthApiClient.cs.
//!
//! [`ApiClient`] owns the `hearth_session` cookie, so the same value also supplies the credential for the
//! `/ws` upgrade ([`ApiClient::session_cookie_value`]). It is cheap to clone: clones share the connection pool,
//! the cookie and the signed-in user.
//!
//! JSON requests time out after 100 s; uploads after 30 minutes. Every non-success answer becomes
//! [`Error::Api`] with the server's sentence, its error body and any `Retry-After`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use parking_lot::RwLock;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, COOKIE, RANGE, RETRY_AFTER, SET_COOKIE};
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::error::{ApiError, Error, Result};
use crate::reading::{MessagePage, PageAt};
use crate::models::*;

pub const JSON_TIMEOUT: Duration = Duration::from_secs(100);
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const COOKIE_NAME: &str = "hearth_session";

/// What an upload sends: bytes in memory, or a file streamed from disk.
#[derive(Debug, Clone)]
pub enum UploadSource {
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl From<Vec<u8>> for UploadSource {
    fn from(v: Vec<u8>) -> Self {
        UploadSource::Bytes(v)
    }
}

impl From<&[u8]> for UploadSource {
    fn from(v: &[u8]) -> Self {
        UploadSource::Bytes(v.to_vec())
    }
}

impl From<PathBuf> for UploadSource {
    fn from(p: PathBuf) -> Self {
        UploadSource::File(p)
    }
}

impl From<&Path> for UploadSource {
    fn from(p: &Path) -> Self {
        UploadSource::File(p.to_path_buf())
    }
}

impl UploadSource {
    pub(crate) async fn into_body(self) -> Result<(reqwest::Body, Option<u64>)> {
        match self {
            UploadSource::Bytes(b) => {
                let len = b.len() as u64;
                Ok((reqwest::Body::from(b), Some(len)))
            }
            UploadSource::File(p) => {
                let file = tokio::fs::File::open(&p).await?;
                let len = file.metadata().await?.len();
                let stream = tokio_util::io::ReaderStream::with_capacity(file, 81920);
                Ok((reqwest::Body::wrap_stream(stream), Some(len)))
            }
        }
    }

    /// The whole content in memory (needed to seal a file before it leaves).
    pub async fn read_all(self) -> Result<Vec<u8>> {
        match self {
            UploadSource::Bytes(b) => Ok(b),
            UploadSource::File(p) => Ok(tokio::fs::read(p).await?),
        }
    }
}

/// Fields of `PATCH /api/auth/me`; `None` fields are left as they are.
#[derive(Debug, Clone, Default)]
pub struct ProfileUpdate {
    pub display_name: Option<String>,
    pub status_message: Option<String>,
    pub avatar_color: Option<String>,
    pub wallpaper: Option<String>,
    pub voice_notes: Option<bool>,
}

struct Inner {
    http: reqwest::Client,
    base: Url,
    cookie: RwLock<Option<String>>,
    me: RwLock<Option<HearthUser>>,
}

/// The REST client. See the module notes.
#[derive(Clone)]
pub struct ApiClient {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient").field("base", &self.inner.base.as_str()).field("signed_in", &self.is_authenticated()).finish()
    }
}

/// `Uri.EscapeDataString`: everything but the RFC 3986 unreserved characters is percent-encoded.
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub(crate) fn default_user_agent() -> String {
    format!("HearthLiveMessenger/{} ({}; rust)", env!("CARGO_PKG_VERSION"), std::env::consts::OS)
}

fn parse_retry_after(headers: &HeaderMap) -> Option<i64> {
    let v = headers.get(RETRY_AFTER)?.to_str().ok()?.trim().to_string();
    if let Ok(secs) = v.parse::<i64>() {
        return Some(secs);
    }
    let when = chrono::DateTime::parse_from_rfc2822(&v).ok()?;
    let secs = (when.timestamp_millis() - chrono::Utc::now().timestamp_millis()) / 1000;
    Some(secs.max(0))
}

impl ApiClient {
    /// A client for the server at `base_url` (for example `https://chat.example.org`).
    pub fn new(base_url: &str) -> Result<Self> {
        Self::with_user_agent(base_url, &default_user_agent())
    }

    pub fn with_user_agent(base_url: &str, user_agent: &str) -> Result<Self> {
        let schemed = crate::account::with_scheme(base_url);
        let trimmed = schemed.as_str();
        if trimmed.is_empty() {
            return Err(Error::InvalidArgument("the server address is required".into()));
        }
        let with_slash = if trimmed.ends_with('/') { trimmed.to_string() } else { format!("{trimmed}/") };
        let base = Url::parse(&with_slash).map_err(|e| Error::InvalidArgument(format!("not a server address: {e}")))?;
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::ACCEPT, HeaderValue::from_static("application/json"));
        let http = crate::tls::http_builder()
            .user_agent(user_agent)
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .build()?;
        Ok(ApiClient { inner: Arc::new(Inner { http, base, cookie: RwLock::new(None), me: RwLock::new(None) }) })
    }

    /// The server address, always ending in `/`.
    pub fn base_url(&self) -> &Url {
        &self.inner.base
    }

    /// The signed-in person as the last answer that carried them said.
    pub fn me(&self) -> Option<HearthUser> {
        self.inner.me.read().clone()
    }

    fn set_me(&self, user: Option<HearthUser>) -> Option<HearthUser> {
        *self.inner.me.write() = user.clone();
        user
    }

    pub fn is_authenticated(&self) -> bool {
        self.session_cookie_value().is_some()
    }

    /// The `hearth_session` cookie, for the WebSocket upgrade.
    pub fn session_cookie_value(&self) -> Option<String> {
        self.inner.cookie.read().clone()
    }

    /// Restore a session carried over from a previous run.
    pub fn set_session_cookie(&self, value: &str) -> Result<()> {
        if value.is_empty() {
            return Err(Error::InvalidArgument("the session cookie is empty".into()));
        }
        *self.inner.cookie.write() = Some(value.to_string());
        Ok(())
    }

    pub fn clear_session(&self) {
        *self.inner.cookie.write() = None;
        *self.inner.me.write() = None;
    }

    fn url(&self, path: &str) -> Result<Url> {
        if path.is_empty() {
            return Ok(self.inner.base.clone());
        }
        self.inner.base.join(path).map_err(|e| Error::InvalidArgument(format!("bad path {path}: {e}")))
    }

    pub(crate) fn request(&self, method: Method, path: &str) -> Result<RequestBuilder> {
        let mut rb = self.inner.http.request(method, self.url(path)?);
        if let Some(c) = self.session_cookie_value() {
            rb = rb.header(COOKIE, format!("{COOKIE_NAME}={c}"));
        }
        Ok(rb)
    }

    /// Keep the session cookie the server sets (or clears).
    fn absorb_cookies(&self, headers: &HeaderMap) {
        for v in headers.get_all(SET_COOKIE) {
            let Ok(text) = v.to_str() else { continue };
            let mut parts = text.split(';');
            let Some(pair) = parts.next() else { continue };
            let Some((name, value)) = pair.split_once('=') else { continue };
            if name.trim() != COOKIE_NAME {
                continue;
            }
            let value = value.trim().trim_matches('"').to_string();
            let expired = parts.any(|a| {
                let a = a.trim().to_ascii_lowercase();
                a == "max-age=0" || a.starts_with("max-age=-")
            });
            *self.inner.cookie.write() = if value.is_empty() || expired { None } else { Some(value) };
        }
    }

    async fn execute(&self, rb: RequestBuilder, timeout: Duration) -> Result<Response> {
        let resp = rb.timeout(timeout).send().await?;
        self.absorb_cookies(resp.headers());
        if resp.status().is_success() {
            return Ok(resp);
        }
        Err(Self::error_from(resp).await)
    }

    async fn error_from(resp: Response) -> Error {
        let status = resp.status();
        let retry = parse_retry_after(resp.headers());
        let text = resp.text().await.unwrap_or_default();
        Error::Api(ApiError::from_response(status.as_u16(), &text, status.canonical_reason(), retry))
    }

    pub(crate) async fn send<T: DeserializeOwned + Default>(&self, rb: RequestBuilder, timeout: Duration) -> Result<T> {
        let resp = self.execute(rb, timeout).await?;
        let text = resp.text().await?;
        if text.trim().is_empty() {
            return Ok(T::default());
        }
        Ok(serde_json::from_str(&text)?)
    }

    async fn send_unit(&self, rb: RequestBuilder) -> Result<()> {
        let resp = self.execute(rb, JSON_TIMEOUT).await?;
        let _ = resp.bytes().await;
        Ok(())
    }

    async fn get<T: DeserializeOwned + Default>(&self, path: &str) -> Result<T> {
        self.send(self.request(Method::GET, path)?, JSON_TIMEOUT).await
    }

    pub(crate) async fn post<T: DeserializeOwned + Default>(&self, path: &str, payload: &Value) -> Result<T> {
        self.send(self.request(Method::POST, path)?.json(payload), JSON_TIMEOUT).await
    }

    async fn post_unit(&self, path: &str, payload: &Value) -> Result<()> {
        self.send_unit(self.request(Method::POST, path)?.json(payload)).await
    }

    async fn put<T: DeserializeOwned + Default>(&self, path: &str, payload: &Value) -> Result<T> {
        self.send(self.request(Method::PUT, path)?.json(payload), JSON_TIMEOUT).await
    }

    async fn patch<T: DeserializeOwned + Default>(&self, path: &str, payload: &Value) -> Result<T> {
        self.send(self.request(Method::PATCH, path)?.json(payload), JSON_TIMEOUT).await
    }

    async fn delete<T: DeserializeOwned + Default>(&self, path: &str) -> Result<T> {
        self.send(self.request(Method::DELETE, path)?, JSON_TIMEOUT).await
    }

    pub(crate) async fn delete_unit(&self, path: &str) -> Result<()> {
        self.send_unit(self.request(Method::DELETE, path)?).await
    }

    /// Multipart upload: the file under `file`, plus text fields (a `None` value is left out).
    async fn upload<T: DeserializeOwned + Default>(
        &self,
        path: &str,
        content: UploadSource,
        file_name: &str,
        mime: &str,
        fields: &[(&str, Option<String>)],
    ) -> Result<T> {
        let (body, len) = content.into_body().await?;
        let mut part = match len {
            Some(n) => reqwest::multipart::Part::stream_with_length(body, n),
            None => reqwest::multipart::Part::stream(body),
        };
        part = part
            .file_name(if file_name.is_empty() { "upload.bin".to_string() } else { file_name.to_string() })
            .mime_str(if mime.is_empty() { "application/octet-stream" } else { mime })?;
        let mut form = reqwest::multipart::Form::new().part("file", part);
        for (k, v) in fields {
            if let Some(v) = v {
                form = form.text(k.to_string(), v.clone());
            }
        }
        self.send(self.request(Method::POST, path)?.multipart(form), UPLOAD_TIMEOUT).await
    }

    fn room(env: RoomEnvelope) -> Result<Room> {
        env.room.ok_or_else(|| Error::InvalidOperation("the server answered without the chat".into()))
    }

    pub(crate) fn message(env: MessageEnvelope) -> Result<Message> {
        env.message.ok_or_else(|| Error::InvalidOperation("the server answered without the message".into()))
    }

    fn user(&self, env: MeEnvelope) -> Result<HearthUser> {
        self.set_me(env.user).ok_or_else(|| Error::InvalidOperation("the server answered without the account".into()))
    }

    // ---------------------------------------------------------------- server / auth

    pub async fn server_info(&self) -> Result<ServerInfo> {
        self.get("api/server/info").await
    }

    pub async fn auth_config(&self) -> Result<AuthConfig> {
        self.get("api/auth/config").await
    }

    /// Password sign-in. A 401 with `needs2fa` ([`Error::needs_two_factor`]) means: ask for the code and call again with it.
    pub async fn login(&self, username: &str, password: &str, code: Option<&str>) -> Result<HearthUser> {
        let mut payload = json!({ "username": username, "password": password });
        if let Some(c) = code.filter(|c| !c.is_empty()) {
            payload["code"] = json!(c);
        }
        let env: MeEnvelope = self.post("api/auth/login", &payload).await?;
        self.user(env)
    }

    pub async fn get_me(&self) -> Result<HearthUser> {
        let env: MeEnvelope = self.get("api/auth/me").await?;
        self.user(env)
    }

    /// Ends the session on the server; the local session is cleared whatever the answer.
    pub async fn logout(&self) -> Result<()> {
        let r = self.post_unit("api/auth/logout", &json!({})).await;
        self.clear_session();
        r
    }

    /// Mint a remember-device token for this device (after a password sign-in).
    pub async fn remember_device(&self, label: Option<&str>) -> Result<RememberedDevice> {
        let payload = match label.filter(|l| !l.is_empty()) {
            Some(l) => json!({ "label": l }),
            None => json!({}),
        };
        self.post("api/auth/remember", &payload).await
    }

    /// Sign in with a remember-device token. Single use: the returned token replaces the one supplied.
    pub async fn remember_login(&self, id: &str, token: &str) -> Result<RememberLoginResult> {
        let result: RememberLoginResult = self.post("api/auth/remember-login", &json!({ "id": id, "token": token })).await?;
        self.set_me(result.user.clone());
        Ok(result)
    }

    pub async fn forget_device(&self, id: &str, token: Option<&str>) -> Result<()> {
        let mut payload = json!({ "id": id });
        if let Some(t) = token.filter(|t| !t.is_empty()) {
            payload["token"] = json!(t);
        }
        self.post_unit("api/auth/forget", &payload).await
    }

    /// Change only the supplied profile fields.
    pub async fn update_profile(&self, update: &ProfileUpdate) -> Result<HearthUser> {
        let mut payload = Map::new();
        if let Some(v) = &update.display_name {
            payload.insert("displayName".into(), json!(v));
        }
        if let Some(v) = &update.status_message {
            payload.insert("statusMessage".into(), json!(v));
        }
        if let Some(v) = &update.avatar_color {
            payload.insert("avatarColor".into(), json!(v));
        }
        if let Some(v) = &update.wallpaper {
            payload.insert("wallpaper".into(), json!(v));
        }
        if let Some(v) = update.voice_notes {
            payload.insert("voiceNotes".into(), json!(v));
        }
        let env: MeEnvelope = self.patch("api/auth/me", &Value::Object(payload)).await?;
        self.user(env)
    }

    pub async fn change_password(&self, current: &str, next: &str) -> Result<()> {
        self.post_unit("api/auth/change-password", &json!({ "current": current, "next": next })).await
    }

    pub async fn change_username(&self, password: &str, username: &str) -> Result<HearthUser> {
        let env: MeEnvelope = self.post("api/auth/username", &json!({ "password": password, "username": username })).await?;
        self.user(env)
    }

    /// Create an account. The invite is only needed when the server's registration is by invitation.
    pub async fn register(&self, invite: Option<&str>, username: &str, display_name: &str, password: &str) -> Result<HearthUser> {
        let mut payload = json!({ "username": username, "displayName": display_name, "password": password });
        if let Some(i) = invite.filter(|i| !i.is_empty()) {
            payload["invite"] = json!(i);
        }
        let env: MeEnvelope = self.post("api/auth/register", &payload).await?;
        self.user(env)
    }

    pub async fn two_step(&self) -> Result<TwoStepStatus> {
        self.get("api/auth/2fa").await
    }

    pub async fn two_step_setup(&self) -> Result<TwoStepSetup> {
        self.post("api/auth/2fa/setup", &json!({})).await
    }

    pub async fn two_step_enable(&self, code: &str) -> Result<TwoStepRecovery> {
        self.post("api/auth/2fa/enable", &json!({ "code": code })).await
    }

    pub async fn two_step_disable(&self, password: &str, code: &str) -> Result<()> {
        self.post_unit("api/auth/2fa/disable", &json!({ "password": password, "code": code })).await
    }

    // ---------------------------------------------------------------- profile pictures

    pub async fn upload_avatar(&self, content: impl Into<UploadSource>, file_name: &str, mime: &str) -> Result<HearthUser> {
        let env: MeEnvelope = self.upload("api/auth/avatar", content.into(), file_name, mime, &[]).await?;
        self.user(env)
    }

    pub async fn delete_avatar(&self) -> Result<HearthUser> {
        let env: MeEnvelope = self.delete("api/auth/avatar").await?;
        self.user(env)
    }

    pub async fn upload_wallpaper(&self, content: impl Into<UploadSource>, file_name: &str, mime: &str) -> Result<HearthUser> {
        let env: MeEnvelope = self.upload("api/auth/wallpaper", content.into(), file_name, mime, &[]).await?;
        self.user(env)
    }

    // ---------------------------------------------------------------- contacts, friend codes, blocks

    pub async fn contacts(&self) -> Result<ContactList> {
        self.get("api/contacts").await
    }

    /// Send a contact request by username or friend code (the code wins when both are given). Always succeeds
    /// server-side, even for unknown people.
    pub async fn add_contact(&self, username: Option<&str>, code: Option<&str>) -> Result<()> {
        let payload = match (username.filter(|u| !u.is_empty()), code.filter(|c| !c.is_empty())) {
            (_, Some(c)) => json!({ "code": c }),
            (Some(u), None) => json!({ "username": u }),
            (None, None) => return Err(Error::InvalidArgument("username or code is required".into())),
        };
        self.post_unit("api/contacts", &payload).await
    }

    pub async fn accept_contact(&self, user_id: &str) -> Result<()> {
        self.post_unit(&format!("api/contacts/{}/accept", escape(user_id)), &json!({})).await
    }

    /// Declines an incoming request, cancels an outgoing one, or unfriends.
    pub async fn remove_contact(&self, user_id: &str) -> Result<()> {
        self.delete_unit(&format!("api/contacts/{}", escape(user_id))).await
    }

    pub async fn users(&self) -> Result<Vec<HearthUser>> {
        let env: UsersEnvelope = self.get("api/users").await?;
        Ok(env.users.unwrap_or_default())
    }

    /// Exact username or friend code. Rate limited to 40/min per account.
    pub async fn lookup(&self, query: &str) -> Result<LookupResult> {
        self.get(&format!("api/users/lookup?q={}", escape(query))).await
    }

    pub async fn friend_code(&self) -> Result<FriendCode> {
        self.get("api/friend-code").await
    }

    pub async fn regenerate_friend_code(&self) -> Result<FriendCode> {
        self.post("api/friend-code", &json!({})).await
    }

    pub async fn create_invite(&self) -> Result<String> {
        let env: InviteEnvelope = self.post("api/invites", &json!({})).await?;
        Ok(env.code.unwrap_or_default())
    }

    pub async fn blocks(&self) -> Result<Vec<UserCard>> {
        let env: BlocksEnvelope = self.get("api/blocks").await?;
        Ok(env.blocked.unwrap_or_default())
    }

    pub async fn block(&self, user_id: &str) -> Result<()> {
        self.post_unit("api/blocks", &json!({ "userId": user_id })).await
    }

    pub async fn unblock(&self, user_id: &str) -> Result<()> {
        self.delete_unit(&format!("api/blocks/{}", escape(user_id))).await
    }

    // ---------------------------------------------------------------- rooms

    pub async fn rooms(&self) -> Result<Vec<Room>> {
        let env: RoomsEnvelope = self.get("api/rooms").await?;
        Ok(env.rooms.unwrap_or_default())
    }

    /// Opens (or returns) the direct chat with someone.
    pub async fn open_direct_message(&self, user_id: &str) -> Result<Room> {
        Self::room(self.post(&format!("api/users/{}/dm", escape(user_id)), &json!({})).await?)
    }

    /// Make a group.
    pub async fn create_room(&self, name: &str, topic: Option<&str>, member_ids: Option<&[String]>, encrypted: Option<bool>) -> Result<Room> {
        let mut payload = json!({ "name": name });
        if let Some(t) = topic {
            payload["topic"] = json!(t);
        }
        if let Some(m) = member_ids {
            payload["memberIds"] = json!(m);
        }
        if let Some(e) = encrypted {
            payload["encrypted"] = json!(e);
        }
        Self::room(self.post("api/rooms", &payload).await?)
    }

    /// Rename a group, change its topic or its encryption. `None` fields stay as they are.
    pub async fn update_room(&self, room_id: &str, name: Option<&str>, topic: Option<&str>, encrypted: Option<bool>) -> Result<Room> {
        let mut payload = Map::new();
        if let Some(n) = name {
            payload.insert("name".into(), json!(n));
        }
        if let Some(t) = topic {
            payload.insert("topic".into(), json!(t));
        }
        if let Some(e) = encrypted {
            payload.insert("encrypted".into(), json!(e));
        }
        Self::room(self.patch(&format!("api/rooms/{}", escape(room_id)), &Value::Object(payload)).await?)
    }

    /// Rename a group (shorthand for [`ApiClient::update_room`]).
    pub async fn rename_room(&self, room_id: &str, name: &str) -> Result<Room> {
        self.update_room(room_id, Some(name), None, None).await
    }

    /// Mute a chat until a time (ms since 1970, or `MUTED_FOREVER`), or pass `None` to unmute. Kept on the server.
    pub async fn set_room_muted(&self, room_id: &str, until_ms: Option<i64>) -> Result<Room> {
        Self::room(self.post(&format!("api/rooms/{}/mute", escape(room_id)), &json!({ "until": until_ms })).await?)
    }

    /// How much of a chat reaches me: "all", "mentions" or "none".
    pub async fn set_room_notify_level(&self, room_id: &str, level: &str) -> Result<Room> {
        Self::room(self.post(&format!("api/rooms/{}/notify", escape(room_id)), &json!({ "level": level })).await?)
    }

    /// Hand a group to another member. Only its maker may.
    pub async fn set_room_owner(&self, room_id: &str, user_id: &str) -> Result<Room> {
        Self::room(self.post(&format!("api/rooms/{}/owner", escape(room_id)), &json!({ "userId": user_id })).await?)
    }

    /// Delete a one-to-one chat for me only: it leaves my list and its history so far is hidden for me (server 1.3.3+).
    pub async fn delete_room_for_me(&self, room_id: &str) -> Result<()> {
        self.post_unit(&format!("api/rooms/{}/delete", escape(room_id)), &json!({})).await
    }

    pub async fn leave_room(&self, room_id: &str) -> Result<()> {
        self.post_unit(&format!("api/rooms/{}/leave", escape(room_id)), &json!({})).await
    }

    pub async fn add_members(&self, room_id: &str, user_ids: &[String]) -> Result<AddedMembers> {
        self.post(&format!("api/rooms/{}/members", escape(room_id)), &json!({ "userIds": user_ids })).await
    }

    pub async fn remove_member(&self, room_id: &str, user_id: &str) -> Result<Room> {
        Self::room(self.delete(&format!("api/rooms/{}/members/{}", escape(room_id), escape(user_id))).await?)
    }

    pub async fn upload_room_avatar(&self, room_id: &str, content: impl Into<UploadSource>, file_name: &str, mime: &str) -> Result<Room> {
        Self::room(self.upload(&format!("api/rooms/{}/avatar", escape(room_id)), content.into(), file_name, mime, &[]).await?)
    }

    pub async fn delete_room_avatar(&self, room_id: &str) -> Result<Room> {
        Self::room(self.delete(&format!("api/rooms/{}/avatar", escape(room_id))).await?)
    }

    /// Archive (or un-archive) a chat for me only.
    pub async fn archive_room(&self, room_id: &str, archived: bool) -> Result<Room> {
        Self::room(self.post(&format!("api/rooms/{}/archive", escape(room_id)), &json!({ "archived": archived })).await?)
    }

    // ---------------------------------------------------------------- messages

    /// One page of a chat, oldest first: the newest `limit` (≤ 200) strictly before `before`.
    pub async fn messages(&self, room_id: &str, before: Option<i64>, limit: usize) -> Result<Vec<Message>> {
        let mut path = format!("api/rooms/{}/messages?limit={limit}", escape(room_id));
        if let Some(b) = before {
            path.push_str(&format!("&before={b}"));
        }
        let env: MessagesEnvelope = self.get(&path).await?;
        Ok(env.messages.unwrap_or_default())
    }

    /// A page before, after or around a point in the chat, and whether there is more on either side.
    pub async fn message_page(&self, room_id: &str, at: PageAt<'_>, limit: usize) -> Result<MessagePage> {
        let at = match at {
            PageAt::Before(t) => format!("before={t}"),
            PageAt::After(t) => format!("after={t}"),
            PageAt::Around(id) => format!("around={}", escape(id)),
        };
        let env: MessagesEnvelope = self.get(&format!("api/rooms/{}/messages?limit={limit}&{at}", escape(room_id))).await?;
        Ok(MessagePage { messages: env.messages.unwrap_or_default(), older: env.older, newer: env.newer })
    }

    /// Post a message body as it goes on the wire (see [`crate::session::Session::send_message`] for encryption).
    pub async fn send_message(&self, room_id: &str, body: &str, reply_to: Option<&str>) -> Result<Message> {
        let mut payload = json!({ "body": body });
        if let Some(r) = reply_to.filter(|r| !r.is_empty()) {
            payload["replyTo"] = json!(r);
        }
        Self::message(self.post(&format!("api/rooms/{}/messages", escape(room_id)), &payload).await?)
    }

    pub async fn edit_message(&self, message_id: &str, body: &str) -> Result<Message> {
        Self::message(self.patch(&format!("api/messages/{}", escape(message_id)), &json!({ "body": body })).await?)
    }

    pub async fn delete_message(&self, message_id: &str) -> Result<()> {
        self.delete_unit(&format!("api/messages/{}", escape(message_id))).await
    }

    /// Toggles: posting the same emoji again removes it.
    pub async fn toggle_reaction(&self, message_id: &str, emoji: &str) -> Result<Message> {
        Self::message(self.post(&format!("api/messages/{}/reactions", escape(message_id)), &json!({ "emoji": emoji })).await?)
    }

    /// Pins or unpins; returns the chat's pinned messages.
    pub async fn toggle_pin(&self, message_id: &str) -> Result<Vec<Message>> {
        let env: PinsEnvelope = self.post(&format!("api/messages/{}/pin", escape(message_id)), &json!({})).await?;
        Ok(env.pinned.unwrap_or_default())
    }

    /// My pinned history for a chat, most recently closed first, and the ids whose banner stays closed.
    pub async fn pin_history(&self, room_id: &str) -> Result<(Vec<PinHistoryItem>, Vec<String>)> {
        let env: PinHistoryEnvelope = self.get(&format!("api/rooms/{}/pin-history", escape(room_id))).await?;
        Ok((env.items.unwrap_or_default(), env.closed.unwrap_or_default()))
    }

    /// Close a chat's pinned banner for me (it goes into my pinned history).
    pub async fn close_pin(&self, room_id: &str, message_id: &str) -> Result<()> {
        let _: Value = self.post(&format!("api/rooms/{}/pin-history", escape(room_id)), &json!({ "messageId": message_id })).await?;
        Ok(())
    }

    /// Empty one entry of a chat's pinned history, or the whole chat's (`message_id` None).
    pub async fn purge_pins(&self, room_id: &str, message_id: Option<&str>) -> Result<()> {
        match message_id {
            Some(m) => self.delete_unit(&format!("api/rooms/{}/pin-history/{}", escape(room_id), escape(m))).await,
            None => self.delete_unit(&format!("api/rooms/{}/pin-history", escape(room_id))).await,
        }
    }

    /// Empty the pinned history of every chat.
    pub async fn purge_all_pins(&self) -> Result<()> {
        self.delete_unit("api/pin-history").await
    }

    pub async fn forward_message(&self, message_id: &str, room_id: &str) -> Result<Message> {
        Self::message(self.post(&format!("api/messages/{}/forward", escape(message_id)), &json!({ "roomId": room_id })).await?)
    }

    pub async fn mark_read(&self, room_id: &str) -> Result<()> {
        self.post_unit(&format!("api/rooms/{}/read", escape(room_id)), &json!({})).await
    }

    pub async fn nudge(&self, room_id: &str) -> Result<()> {
        self.post_unit(&format!("api/rooms/{}/nudge", escape(room_id)), &json!({})).await
    }

    /// Upload a file as a new message. For an encrypted chat pass the sealed bytes, `encrypted = true` and the
    /// envelope ([`crate::session::Session::send_file`] does this for you).
    #[allow(clippy::too_many_arguments)]
    pub async fn upload_attachment(
        &self,
        room_id: &str,
        content: impl Into<UploadSource>,
        file_name: &str,
        mime: &str,
        caption: Option<&str>,
        encrypted: bool,
        envelope: Option<&str>,
        progress: crate::uploads::Progress<'_>,
    ) -> Result<Message> {
        let content = content.into();
        let size = content.size().await?;
        if size > crate::uploads::PIECES_FROM {
            let envelope = envelope.filter(|_| encrypted);
            let parcel = crate::uploads::Parcel { room_id, content: &content, file_name, mime, caption, envelope };
            if let Some(m) = self.upload_in_pieces(parcel, size, progress).await? {
                return Ok(m);
            }
        }
        let mut fields: Vec<(&str, Option<String>)> = vec![("body", caption.map(str::to_string))];
        if encrypted {
            fields.push(("encrypted", Some("1".into())));
            fields.push(("envelope", envelope.map(str::to_string)));
        }
        Self::message(self.upload(&format!("api/rooms/{}/attachments", escape(room_id)), content, file_name, mime, &fields).await?)
    }

    /// A chat's pictures and files, newest first, with the message and author of each.
    pub async fn media(&self, room_id: &str, before: Option<i64>, limit: usize) -> Result<Vec<MediaItem>> {
        let mut path = format!("api/rooms/{}/media?limit={limit}", escape(room_id));
        if let Some(b) = before {
            path.push_str(&format!("&before={b}"));
        }
        let env: MediaEnvelope = self.get(&path).await?;
        Ok(env.media.unwrap_or_default())
    }

    /// Search every chat you belong to; the server caps at 60 hits.
    pub async fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let env: SearchEnvelope = self.get(&format!("api/search?q={}", escape(query))).await?;
        Ok(env.results.unwrap_or_default())
    }

    /// The stored bytes of an attachment (still sealed if it is encrypted).
    pub async fn download_attachment(&self, attachment_id: &str, as_download: bool) -> Result<Vec<u8>> {
        let mut path = format!("api/attachments/{}", escape(attachment_id));
        if as_download {
            path.push_str("?download=1");
        }
        self.get_bytes(&path, None).await
    }

    /// The same, telling `progress` after each piece how many bytes are here and how many there will be (when known).
    pub async fn download_attachment_with(&self, attachment_id: &str, mut progress: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>> {
        let rb = self.request(Method::GET, &format!("api/attachments/{}", escape(attachment_id)))?;
        let resp = self.execute(rb, UPLOAD_TIMEOUT).await?;
        let total = resp.content_length();
        let mut bytes = vec![];
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            bytes.extend_from_slice(&chunk?);
            progress(bytes.len() as u64, total);
        }
        Ok(bytes)
    }

    /// Any server path's bytes, with the session. `range` is a single byte range such as `bytes=0-1023`.
    pub async fn get_bytes(&self, relative_path: &str, range: Option<&str>) -> Result<Vec<u8>> {
        let mut rb = self.request(Method::GET, relative_path.trim_start_matches('/'))?;
        if let Some(r) = range.filter(|r| !r.is_empty()) {
            rb = rb.header(RANGE, r);
        }
        let resp = self.execute(rb, JSON_TIMEOUT).await?;
        Ok(resp.bytes().await?.to_vec())
    }

    /// Stream a server path into a file (for big downloads). Returns the bytes written.
    pub async fn download_to_file(&self, relative_path: &str, to: &Path) -> Result<u64> {
        let rb = self.request(Method::GET, relative_path.trim_start_matches('/'))?;
        let resp = self.execute(rb, UPLOAD_TIMEOUT).await?;
        stream_to_file(resp, to, |_| {}).await
    }

    /// An attachment straight into a file, for the ones too big to hold in memory. `progress` as in [`Self::download_attachment_with`].
    pub async fn attachment_to_file(&self, attachment_id: &str, to: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<u64> {
        let rb = self.request(Method::GET, &format!("api/attachments/{}", escape(attachment_id)))?;
        // As long as it keeps coming: a big file on a slow line takes hours.
        let resp = self.execute(rb, Duration::from_secs(12 * 3600)).await?;
        let total = resp.content_length();
        let got = stream_to_file(resp, to, |n| progress(n, total)).await?;
        if total.is_some_and(|t| t != got) {
            return Err(Error::Io(std::io::ErrorKind::UnexpectedEof.into()));
        }
        Ok(got)
    }

    // ---------------------------------------------------------------- calls

    /// LiveKit join credentials. `device` must be the same id the realtime socket was opened with
    /// (`/ws?device=`), so the server can match the LiveKit identity `userId:device` to the socket.
    pub async fn call_token(&self, room_id: &str, device: &str, key: Option<(&str, &str)>) -> Result<CallToken> {
        let device = if device.is_empty() { "wlm" } else { device };
        let device: String = device.chars().take(64).collect();
        let mut body = json!({ "device": device });
        if let Some((key_device, public_key)) = key {
            body["callKeys"] = json!(1);
            body["keyDevice"] = json!(key_device);
            body["publicKey"] = json!(public_key);
        }
        self.post(&format!("api/rooms/{}/call/token", escape(room_id)), &body).await
    }

    // ---------------------------------------------------------------- link previews, crash reports

    /// The page card for a link, or `None` when the server found nothing to show.
    pub async fn link_preview(&self, url: &str) -> Result<Option<LinkPreview>> {
        let env: PreviewEnvelope = self.post("api/preview", &json!({ "url": url })).await?;
        Ok(env.preview)
    }

    /// One crash report for the server's Crashes page. Send only when the person has switched crash reports on.
    pub async fn send_crash_report(&self, report: &Value) -> Result<()> {
        self.post_unit("api/crash-reports", report).await
    }

    // ---------------------------------------------------------------- end-to-end encryption

    pub async fn e2ee_register_device(&self, device_id: &str, public_key: &str) -> Result<DeviceRegistration> {
        self.post("api/e2ee/device", &json!({ "deviceId": device_id, "publicKey": public_key })).await
    }

    pub async fn e2ee_devices(&self) -> Result<Vec<E2eeDevice>> {
        let env: E2eeDevicesEnvelope = self.get("api/e2ee/devices").await?;
        Ok(env.devices.unwrap_or_default())
    }

    pub async fn e2ee_wrap(&self, sender_device: &str, recipient_device: &str, key_id: &str, wrapped: &WrapDto) -> Result<()> {
        let payload = json!({
            "senderDevice": sender_device, "recipientDevice": recipient_device, "keyId": key_id,
            "wrapped": { "eph": wrapped.eph, "n": wrapped.n, "ct": wrapped.ct },
        });
        self.post_unit("api/e2ee/wrap", &payload).await
    }

    // ---------------------------------------------------------------- backups kept on the server

    pub async fn backup_key(&self) -> Result<BackupKeyDto> {
        self.get("api/backup/key").await
    }

    /// The files in this person's backup folder on the server, and how much room is left.
    pub async fn list_server_backups(&self) -> Result<ServerBackupList> {
        self.get("api/backup/files").await
    }

    pub async fn put_server_backup(&self, name: &str, content: impl Into<UploadSource>) -> Result<()> {
        let (body, _) = content.into().into_body().await?;
        let rb = self.request(Method::PUT, &format!("api/backup/files/{}", escape(name)))?.header(CONTENT_TYPE, "application/octet-stream").body(body);
        let resp = self.execute(rb, UPLOAD_TIMEOUT).await?;
        let _ = resp.bytes().await;
        Ok(())
    }

    pub async fn get_server_backup(&self, name: &str, to: &Path) -> Result<u64> {
        let rb = self.request(Method::GET, &format!("api/backup/files/{}", escape(name)))?;
        let resp = self.execute(rb, UPLOAD_TIMEOUT).await?;
        stream_to_file(resp, to, |_| {}).await
    }

    pub async fn delete_server_backup(&self, name: &str) -> Result<()> {
        self.delete_unit(&format!("api/backup/files/{}", escape(name))).await
    }

    // ---------------------------------------------------------------- crate-internal helpers for sibling modules

    pub(crate) async fn get_json<T: DeserializeOwned + Default>(&self, path: &str) -> Result<T> {
        self.get(path).await
    }
    pub(crate) async fn post_json<T: DeserializeOwned + Default>(&self, path: &str, payload: &Value) -> Result<T> {
        self.post(path, payload).await
    }
    pub(crate) async fn put_json<T: DeserializeOwned + Default>(&self, path: &str, payload: &Value) -> Result<T> {
        self.put(path, payload).await
    }
    pub(crate) async fn delete_json<T: DeserializeOwned + Default>(&self, path: &str) -> Result<T> {
        self.delete(path).await
    }
    pub(crate) async fn upload_json<T: DeserializeOwned + Default>(&self, path: &str, content: UploadSource, file_name: &str, mime: &str) -> Result<T> {
        self.upload(path, content, file_name, mime, &[]).await
    }
}

pub(crate) async fn stream_to_file(resp: Response, to: &Path, mut progress: impl FnMut(u64)) -> Result<u64> {
    let mut file = tokio::fs::File::create(to).await?;
    let mut stream = resp.bytes_stream();
    let mut total = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        total += chunk.len() as u64;
        file.write_all(&chunk).await?;
        progress(total);
    }
    file.flush().await?;
    Ok(total)
}

impl crate::e2ee::E2eeApi for ApiClient {
    async fn e2ee_register_device(&self, device_id: &str, public_key: &str) -> Result<DeviceRegistration> {
        ApiClient::e2ee_register_device(self, device_id, public_key).await
    }
    async fn get_e2ee_devices(&self) -> Result<Vec<E2eeDevice>> {
        self.e2ee_devices().await
    }
    async fn e2ee_wrap(&self, sender_device: &str, recipient_device: &str, key_id: &str, wrapped: &WrapDto) -> Result<()> {
        ApiClient::e2ee_wrap(self, sender_device, recipient_device, key_id, wrapped).await
    }
    async fn e2ee_wraps_of(&self, device_id: &str) -> Result<Vec<WrapDto>> {
        #[derive(Default, serde::Deserialize)]
        #[serde(default)]
        struct Wraps {
            wraps: Vec<WrapDto>,
        }
        Ok(self.get::<Wraps>(&format!("api/e2ee/wraps?deviceId={}", escape(device_id))).await?.wraps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_matches_uri_escape_data_string() {
        assert_eq!(escape("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
        assert_eq!(escape("Az09-._~"), "Az09-._~");
        assert_eq!(escape("é"), "%C3%A9");
    }

    #[test]
    fn paths_join_under_the_base_even_with_a_sub_path() {
        let api = ApiClient::new("https://example.org/hearth").unwrap();
        assert_eq!(api.base_url().as_str(), "https://example.org/hearth/");
        assert_eq!(api.url("api/rooms").unwrap().as_str(), "https://example.org/hearth/api/rooms");
        assert!(ApiClient::new("  ").is_err());
    }

    #[test]
    fn the_session_cookie_is_kept_and_cleared() {
        let api = ApiClient::new("https://example.org").unwrap();
        let mut h = HeaderMap::new();
        h.append(SET_COOKIE, HeaderValue::from_static("other=1; Path=/"));
        h.append(SET_COOKIE, HeaderValue::from_static("hearth_session=abc123; Path=/; HttpOnly; Secure"));
        api.absorb_cookies(&h);
        assert_eq!(api.session_cookie_value().as_deref(), Some("abc123"));
        assert!(api.is_authenticated());
        let mut h = HeaderMap::new();
        h.append(SET_COOKIE, HeaderValue::from_static("hearth_session=; Path=/; Max-Age=0"));
        api.absorb_cookies(&h);
        assert!(!api.is_authenticated());
    }

    #[test]
    fn retry_after_reads_seconds_and_dates() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("42"));
        assert_eq!(parse_retry_after(&h), Some(42));
        h.insert(RETRY_AFTER, HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"));
        assert_eq!(parse_retry_after(&h), Some(0));
    }
}
