//! Wire shapes of the Hearth API (docs/API.md, server/src/db.ts `publicUser` / `roomView` / `fullMessage`).
//!
//! Field names are the server's (camelCase, except `Reaction::user_id` which is `user_id` on the wire).
//! Every struct is `#[serde(default)]`, so a field the server leaves out reads as its default, and unknown
//! fields are ignored: the server may add fields at any time without an apiVersion bump. Timestamps are
//! Unix milliseconds (`i64`), never parsed as dates.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;

/// Presence values. Only the first four can be chosen by a client; `offline` is the server's word.
pub mod presence {
    pub const ONLINE: &str = "online";
    pub const AWAY: &str = "away";
    pub const BUSY: &str = "busy";
    pub const INVISIBLE: &str = "invisible";
    pub const OFFLINE: &str = "offline";

    /// True for the statuses a client may set with `presence.set` (offline is not one of them).
    pub fn is_settable(status: Option<&str>) -> bool {
        matches!(status, Some(ONLINE) | Some(AWAY) | Some(BUSY) | Some(INVISIBLE))
    }
}

/// Accepts a number, a boolean or null (null and missing read as 0). `attachment.encrypted` is 0/1 on the wire.
fn lenient_int<'de, D: Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Number(n) => n.as_i64().unwrap_or(0) as i32,
        serde_json::Value::Bool(b) => b as i32,
        serde_json::Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

/// A null for a non-optional field reads as the default instead of failing the whole document.
pub(crate) fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// A person as the server shows them (`publicUser`). Only `avatar` and `wallpaper` are normally null.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HearthUser {
    pub id: Option<String>,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub avatar_color: Option<String>,
    pub avatar: Option<String>,
    pub wallpaper: Option<String>,
    pub status: Option<String>,
    pub status_message: Option<String>,
    /// When this person switched voice notes off, 0 while they are on. None: the server is too old to know.
    #[serde(deserialize_with = "said")]
    pub voice_notes_off_since: Option<i64>,
}

/// A null the server sent, told apart from a field it does not know.
fn said<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Some(Option::<i64>::deserialize(d)?.unwrap_or(0)))
}

/// "Mira has voice notes turned off.", for the other people of a chat who do; None when nobody does.
pub fn voice_notes_off_line<'a>(others: impl Iterator<Item = &'a HearthUser>) -> Option<String> {
    let names: Vec<&str> = others.filter(|u| u.voice_notes_off()).map(|u| u.name()).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("{one} has voice notes turned off.")),
        [some @ .., last] => Some(format!("{} and {last} have voice notes turned off.", some.join(", "))),
    }
}

impl HearthUser {
    pub fn voice_notes_off(&self) -> bool {
        self.voice_notes_off_since.unwrap_or(0) > 0
    }
    /// Whether this is a voice note that came to me while I have them off. Older ones still play.
    pub fn refuses(&self, a: &Attachment, from: Option<&str>, at: i64) -> bool {
        self.voice_notes_off() && from != self.id.as_deref() && at >= self.voice_notes_off_since.unwrap_or(0) && a.is_voice()
    }
    /// Whether a message is nothing but voice notes I don't take.
    pub fn refuses_all_of(&self, m: &Message) -> bool {
        let files = m.attachments.as_deref().unwrap_or_default();
        m.body.as_deref().unwrap_or("").is_empty() && !files.is_empty() && files.iter().all(|a| self.refuses(a, m.user_id.as_deref(), m.created_at))
    }
    pub fn is_online(&self) -> bool {
        self.status.as_deref() == Some(presence::ONLINE)
    }
    pub fn can_receive_messages(&self) -> bool {
        self.status.as_deref() != Some(presence::OFFLINE)
    }
    /// Display name, or the username when the display name is empty.
    pub fn name(&self) -> &str {
        match self.display_name.as_deref() {
            Some(d) if !d.is_empty() => d,
            _ => self.username.as_deref().unwrap_or(""),
        }
    }
}

/// A member of a room has the same shape as a user.
pub type RoomMember = HearthUser;

/// Reduced user shape returned by lookup and blocks (server/src/social.ts).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UserCard {
    pub id: Option<String>,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub avatar_color: Option<String>,
    pub avatar: Option<String>,
}

const OPAQUE: &str = "application/octet-stream";

/// The type a file is treated as, small letters only. What the sender's system said is often missing or wrong, so the name helps, and
/// types that only sound like a picture, video or sound (a playlist, a drawing program's file, TypeScript) are plain files. The Android
/// (Models.kt) and web apps (format.ts) do the same; docs/attachments/cases.json is tested against all three, so change them together.
pub fn real_type(name: &str, mime: &str, size: i64) -> String {
    const VIDEO: [&str; 18] = ["mp4", "m4v", "mov", "webm", "mkv", "avi", "wmv", "asf", "flv", "mpg", "mpeg", "mts", "m2ts", "ogv", "3gp", "3g2", "vob", "dv"];
    const SOUND: [&str; 19] = ["mp3", "m4a", "m4b", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aif", "aiff", "aifc", "caf", "amr", "ape", "wv", "tta", "mka"];
    const PHOTO: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];
    const DRAWN: [&str; 13] = ["jpeg", "jpg", "pjpeg", "png", "x-png", "apng", "gif", "webp", "bmp", "x-ms-bmp", "heic", "heif", "avif"];
    const NOTES: [&str; 6] = ["mid", "midi", "kar", "m3u", "m3u8", "pls"];
    let m = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let ext = ext.as_str();
    if NOTES.contains(&ext) && !m.starts_with("text/") || ["audio/midi", "audio/mid", "audio/x-midi", "audio/mpegurl", "audio/x-mpegurl", "audio/x-scpls"].contains(&m.as_str()) {
        return OPAQUE.into();
    }
    // source code; a recording with this name is far larger
    if ext == "ts" && m.starts_with("video/") && size < 1 << 20 {
        return OPAQUE.into();
    }
    if m.strip_prefix("image/").is_some_and(|t| !DRAWN.contains(&t)) {
        return OPAQUE.into();
    }
    let unsaid = ["", OPAQUE, "application/x-matroska", "application/ogg"].contains(&m.as_str());
    if SOUND.contains(&ext) && (unsaid || m.starts_with("video/")) {
        return if ext == "mp3" { "audio/mpeg".into() } else { format!("audio/{ext}") };
    }
    if unsaid && VIDEO.contains(&ext) {
        return "video/mp4".into();
    }
    if unsaid && PHOTO.contains(&ext) {
        return format!("image/{}", if ext == "jpg" { "jpeg" } else { ext });
    }
    if m.is_empty() { OPAQUE.into() } else { m }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attachment {
    pub id: Option<String>,
    pub filename: Option<String>,
    pub mime: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub size: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// Numeric 0/1 here, unlike room-level `encrypted` which is a boolean.
    #[serde(deserialize_with = "lenient_int")]
    pub encrypted: i32,
    pub envelope: Option<String>,
}

impl Attachment {
    pub fn is_encrypted(&self) -> bool {
        self.encrypted == 1
    }
    /// What the file really is (see [real_type]): an encrypted file travels as opaque bytes, and its envelope says what it was.
    pub fn real_mime(&self) -> Option<String> {
        let sealed = self.envelope.as_deref().filter(|e| self.is_encrypted() && !e.is_empty()).and_then(crate::e2ee::mime_of);
        let said = sealed.or_else(|| self.mime.clone()).unwrap_or_default();
        Some(real_type(self.filename.as_deref().unwrap_or(""), &said, self.size))
    }
    /// Recorded in a Hearth app, as opposed to a sound file someone sent. Every version of every client has named its recordings
    /// voice-<time>.<type>, so the name tells them apart.
    pub fn is_voice(&self) -> bool {
        let name = self.filename.as_deref().unwrap_or("");
        let recorded = name.is_empty()
            || name.strip_prefix("voice-").and_then(|n| n.split_once('.')).is_some_and(|(n, e)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric()));
        recorded && self.is_sound()
    }
    pub fn is_sound(&self) -> bool {
        self.real_mime().is_some_and(|m| m.starts_with("audio/"))
    }
    pub fn is_image(&self) -> bool {
        self.real_mime().map(|m| m.to_ascii_lowercase().starts_with("image/")).unwrap_or(false)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reaction {
    /// snake_case on the wire (server/src/db.ts).
    pub user_id: Option<String>,
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplyRef {
    pub id: Option<String>,
    pub user_id: Option<String>,
    pub body: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub deleted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Message {
    pub id: Option<String>,
    pub room_id: Option<String>,
    pub user_id: Option<String>,
    pub body: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub created_at: i64,
    pub edited_at: Option<i64>,
    pub deleted_at: Option<i64>,
    pub reply_to: Option<ReplyRef>,
    #[serde(deserialize_with = "null_default")]
    pub forwarded: bool,
    pub attachments: Option<Vec<Attachment>>,
    pub reactions: Option<Vec<Reaction>>,
    pub user: Option<HearthUser>,
    /// Set on this device when the text is encrypted and no key here can open it yet. Never on the wire.
    #[serde(skip)]
    pub locked: bool,
}

impl Message {
    pub fn id_str(&self) -> &str {
        self.id.as_deref().unwrap_or("")
    }
    pub fn has_attachments(&self) -> bool {
        self.attachments.as_ref().map(|a| !a.is_empty()).unwrap_or(false)
    }
    pub fn is_edited(&self) -> bool {
        self.edited_at.is_some()
    }
    pub fn is_system_text(&self) -> bool {
        self.user_id.as_deref().map(str::is_empty).unwrap_or(true) || self.user.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReadState {
    pub user_id: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub last_read_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Room {
    pub id: Option<String>,
    /// "dm" | "group"
    pub kind: Option<String>,
    pub name: Option<String>,
    pub topic: Option<String>,
    pub avatar: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub encrypted: bool,
    #[serde(deserialize_with = "null_default")]
    pub created_at: i64,
    pub created_by: Option<String>,
    pub members: Option<Vec<RoomMember>>,
    pub last_message: Option<Box<Message>>,
    #[serde(deserialize_with = "null_default")]
    pub unread: i32,
    #[serde(deserialize_with = "null_default")]
    pub archived: bool,
    pub reads: Option<Vec<ReadState>>,
    pub pinned: Option<Vec<Message>>,
    /// Pins whose banner I closed (my pinned history, kept by the server so it stays closed on every device).
    pub pins_closed: Option<Vec<String>>,
    /// Milliseconds since 1970 until which this chat is muted for the signed-in person ([`MUTED_FOREVER`], or 0 from older
    /// computer clients, = for ever), or None.
    pub muted_until: Option<i64>,
    /// "all", "mentions" or "none".
    pub notify_level: Option<String>,
}

/// "Until I turn it off", as Android writes it.
pub const MUTED_FOREVER: i64 = -1;

impl Room {
    pub fn id_str(&self) -> &str {
        self.id.as_deref().unwrap_or("")
    }
    pub fn is_muted(&self, now_ms: i64) -> bool {
        matches!(self.muted_until, Some(v) if v == 0 || v == MUTED_FOREVER || v > now_ms)
    }
    pub fn effective_notify_level(&self) -> &str {
        match self.notify_level.as_deref() {
            Some(l) if !l.is_empty() => l,
            _ => "all",
        }
    }
    pub fn is_direct(&self) -> bool {
        self.kind.as_deref() == Some("dm")
    }
    /// DMs carry name "": the title comes from the other member.
    pub fn title(&self, self_user_id: &str) -> String {
        let name = self.name.clone().unwrap_or_default();
        if !self.is_direct() {
            return name;
        }
        match self.other_member(self_user_id) {
            Some(m) => match m.display_name.as_deref() {
                Some(d) if !d.is_empty() => d.to_string(),
                _ => m.username.clone().unwrap_or_default(),
            },
            None => name,
        }
    }
    pub fn other_member(&self, self_user_id: &str) -> Option<&RoomMember> {
        self.members.as_ref()?.iter().find(|m| m.id.as_deref() != Some(self_user_id))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CallDeviceState {
    #[serde(deserialize_with = "null_default")]
    pub mic: bool,
    #[serde(deserialize_with = "null_default")]
    pub cam: bool,
    #[serde(deserialize_with = "null_default")]
    pub screen: bool,
    pub report_at: Option<i64>,
}

/// A call in progress. `call.active` frames carry this flat (not under "call"); `ready` lists them in `calls`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CallState {
    pub room_id: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub ringing: bool,
    pub started_by: Option<String>,
    pub started_by_name: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub started_at: i64,
    pub participants: Option<Vec<String>>,
    /// Keyed by "userId:device".
    pub states: Option<HashMap<String, CallDeviceState>>,
}

/// LiveKit join credentials: connect a LiveKit client to `url` with `token`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CallToken {
    pub url: Option<String>,
    pub token: Option<String>,
    pub room: Option<String>,
    /// `None` from a server that doesn't know call keys.
    pub encryption: Option<crate::call_key::CallEncryption>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerInfo {
    pub software: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub api_version: i32,
    pub registration: Option<String>,
    pub features: Option<HashMap<String, bool>>,
    pub limits: Option<serde_json::Map<String, serde_json::Value>>,
}

impl ServerInfo {
    /// The live server reports a stale 0.1.0 and may omit features; gate on apiVersion only.
    pub fn supports_api_v1(&self) -> bool {
        self.api_version == 1
    }
    pub fn feature(&self, name: &str) -> bool {
        self.features.as_ref().and_then(|f| f.get(name)).copied().unwrap_or(false)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AuthConfig {
    pub registration: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub two_step: bool,
    pub name: Option<String>,
    pub motd: Option<String>,
}

/// The body of a failed request. Hearth errors carry a sentence in `error`; Fastify's own failures use
/// `{statusCode, error, message}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ErrorBody {
    pub error: Option<String>,
    pub needs2fa: Option<bool>,
    pub reused: Option<bool>,
    pub moving: Option<bool>,
    pub main: Option<String>,
    pub serving: Option<String>,
    #[serde(rename = "statusCode")]
    pub status_code: Option<i32>,
    pub message: Option<String>,
}

impl ErrorBody {
    /// Fastify puts the useful detail in `message` and a generic reason in `error`.
    pub fn best_message(&self) -> Option<&str> {
        match self.message.as_deref() {
            Some(m) if !m.trim().is_empty() => Some(m),
            _ => self.error.as_deref(),
        }
    }
}

/// A remember-device token: `id` is public, `token` is a single-use secret that rotates on each use.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RememberedDevice {
    pub id: Option<String>,
    pub token: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RememberLoginResult {
    pub user: Option<HearthUser>,
    pub token: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeEnvelope {
    pub user: Option<HearthUser>,
    #[serde(deserialize_with = "null_default")]
    pub admin: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RoomsEnvelope {
    pub rooms: Option<Vec<Room>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RoomEnvelope {
    pub room: Option<Room>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct MessagesEnvelope {
    pub messages: Option<Vec<Message>>,
    pub older: Option<bool>,
    pub newer: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct MessageEnvelope {
    pub message: Option<Message>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactList {
    /// User ids of accepted contacts.
    pub contacts: Option<Vec<String>>,
    pub incoming: Option<Vec<HearthUser>>,
    pub outgoing: Option<Vec<HearthUser>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct UsersEnvelope {
    pub users: Option<Vec<HearthUser>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookupResult {
    pub user: Option<UserCard>,
    /// self | none | contact | outgoing | incoming
    pub relation: Option<String>,
}

impl LookupResult {
    pub fn found(&self) -> bool {
        self.user.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendCode {
    pub code: Option<String>,
    pub display: Option<String>,
}

impl FriendCode {
    /// The code as people read it out ("CFV-WAN"), or the plain one when the server sends no such form.
    pub fn readable(&self) -> String {
        self.display.as_deref().filter(|d| !d.is_empty()).or(self.code.as_deref()).unwrap_or_default().to_string()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct BlocksEnvelope {
    pub blocked: Option<Vec<UserCard>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchRoom {
    pub id: Option<String>,
    pub kind: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchHit {
    pub message: Option<Message>,
    pub room: Option<SearchRoom>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct SearchEnvelope {
    pub results: Option<Vec<SearchHit>>,
}

/// A file from a room's media list: an attachment plus the message and author it belongs to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaItem {
    #[serde(flatten)]
    pub attachment: Attachment,
    #[serde(deserialize_with = "null_default")]
    pub created_at: i64,
    pub message_id: Option<String>,
    pub user_id: Option<String>,
}

impl MediaItem {
    pub fn is_encrypted(&self) -> bool {
        self.attachment.is_encrypted()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct MediaEnvelope {
    pub media: Option<Vec<MediaItem>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct PinsEnvelope {
    pub pinned: Option<Vec<Message>>,
}

/// One entry of my pinned history: a pin whose banner I closed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PinHistoryItem {
    pub message: Option<Message>,
    pub closed_at: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct PinHistoryEnvelope {
    pub items: Option<Vec<PinHistoryItem>>,
    pub closed: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkippedMember {
    pub id: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AddedMembers {
    pub room: Option<Room>,
    pub added: Option<Vec<String>>,
    pub skipped: Option<Vec<SkippedMember>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TwoStepStatus {
    #[serde(deserialize_with = "null_default")]
    pub enabled: bool,
    #[serde(deserialize_with = "null_default")]
    pub recovery_left: i32,
}

impl TwoStepStatus {
    pub fn summary(&self) -> String {
        match (self.enabled, self.recovery_left) {
            (false, _) => "Off".into(),
            (true, 1) => "On, 1 recovery code left".into(),
            (true, n) => format!("On, {n} recovery codes left"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoStepSetup {
    pub secret: Option<String>,
    /// otpauth:// URI for a QR code.
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TwoStepRecovery {
    pub recovery: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LinkPreview {
    pub url: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<String>,
    pub site_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct PreviewEnvelope {
    pub preview: Option<LinkPreview>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct InviteEnvelope {
    pub code: Option<String>,
}

/// The key that seals this account's backups; the server makes it the first time it is asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupKeyDto {
    /// Base64, possibly without padding.
    pub key: Option<String>,
    pub id: Option<String>,
}

/// A group key wrapped to one device's X25519 public key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WrapDto {
    pub sender_device: Option<String>,
    pub key_id: Option<String>,
    pub eph: Option<String>,
    pub n: Option<String>,
    pub ct: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceRegistration {
    pub wraps: Option<Vec<WrapDto>>,
    #[serde(deserialize_with = "null_default")]
    pub has_group_key: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct E2eeDevice {
    pub id: Option<String>,
    pub user_id: Option<String>,
    pub display_name: Option<String>,
    pub public_key: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub created_at: i64,
    pub key_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct E2eeDevicesEnvelope {
    pub devices: Option<Vec<E2eeDevice>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerBackupFile {
    pub name: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub size: i64,
    #[serde(deserialize_with = "null_default")]
    pub modified_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerBackupQuota {
    #[serde(deserialize_with = "null_default")]
    pub used: i64,
    #[serde(deserialize_with = "null_default")]
    pub limit: i64,
    #[serde(deserialize_with = "null_default")]
    pub max_file: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerBackupList {
    #[serde(deserialize_with = "null_default")]
    pub files: Vec<ServerBackupFile>,
    #[serde(deserialize_with = "null_default")]
    pub quota: ServerBackupQuota,
}

#[cfg(test)]
pub(crate) mod tests {
    /// The cases shared with the Android and web apps.
    #[test]
    fn kinds_of_files() {
        let all: Vec<serde_json::Value> = serde_json::from_str(include_str!("../../../docs/attachments/cases.json")).unwrap();
        for c in all {
            let (name, mime, want) = (c["name"].as_str().unwrap(), c["mime"].as_str().unwrap(), c["kind"].as_str().unwrap());
            let a = super::Attachment { filename: Some(name.into()), mime: Some(mime.into()), size: c["size"].as_i64().unwrap(), ..Default::default() };
            let real = a.real_mime().unwrap();
            let got = if a.is_voice() { "voice" } else { ["audio", "video", "image"].into_iter().find(|k| real.starts_with(&format!("{k}/"))).unwrap_or("file") };
            let want = match want { "photo" | "sticker" => "image", "pdf" | "text" => "file", k => k };
            assert_eq!(got, want, "{name} ({mime})");
        }
    }

    use super::*;

    #[test]
    fn a_mute_lasts_until_its_time_or_for_ever() {
        let muted = |until: Option<i64>| Room { muted_until: until, ..Default::default() }.is_muted(1_000);
        assert!(muted(Some(MUTED_FOREVER)) && muted(Some(0)) && muted(Some(1_001)));
        assert!(!muted(None) && !muted(Some(999)));
    }

    #[test]
    fn options_answers_read_as_plain_text() {
        let code: FriendCode = serde_json::from_str(r#"{"code":"ABCDEF","display":"ABC-DEF"}"#).unwrap();
        assert_eq!(code.readable(), "ABC-DEF");
        let plain: FriendCode = serde_json::from_str(r#"{"code":"ABCDEF"}"#).unwrap();
        assert_eq!(plain.readable(), "ABCDEF");
        let step = |enabled, recovery_left| TwoStepStatus { enabled, recovery_left }.summary();
        assert_eq!(step(false, 0), "Off");
        assert_eq!(step(true, 1), "On, 1 recovery code left");
        assert_eq!(step(true, 8), "On, 8 recovery codes left");
    }

    pub(crate) const USER_JSON: &str = r##"{
        "id": "8TavXOjQiUqk8mcZU8aAI",
        "username": "b",
        "displayName": "B",
        "avatarColor": "#ffa94d",
        "avatar": null,
        "wallpaper": null,
        "status": "online",
        "statusMessage": "building a messenger"
    }"##;

    pub(crate) fn message_json() -> String {
        format!(
            r#"{{
            "id": "msg_1", "roomId": "room_1", "userId": "8TavXOjQiUqk8mcZU8aAI", "body": "hello",
            "createdAt": 1730000000123, "editedAt": null, "deletedAt": null,
            "replyTo": {{ "id": "msg_0", "userId": "u2", "body": "earlier", "deleted": false }},
            "forwarded": false,
            "attachments": [ {{ "id": "att_1", "filename": "a.png", "mime": "image/png", "size": 1234,
                "width": 640, "height": 480, "encrypted": 0, "envelope": "" }} ],
            "reactions": [ {{ "user_id": "u2", "emoji": "👍" }} ],
            "user": {USER_JSON}
        }}"#
        )
    }

    pub(crate) fn room_json() -> String {
        format!(
            r#"{{
            "id": "room_1", "kind": "group", "name": "somewhere", "topic": "the topic", "avatar": null,
            "encrypted": false, "createdAt": 1729000000000, "createdBy": null,
            "members": [ {USER_JSON} ], "lastMessage": {}, "unread": 3, "archived": false,
            "reads": [ {{ "userId": "8TavXOjQiUqk8mcZU8aAI", "lastReadAt": 1730000000999 }} ],
            "pinned": []
        }}"#,
            message_json()
        )
    }

    #[test]
    fn voice_notes_switched_off() {
        let user = |s: &str| serde_json::from_str::<HearthUser>(s).unwrap();
        assert_eq!(user(r#"{"id":"me"}"#).voice_notes_off_since, None);
        assert_eq!(user(r#"{"id":"me","voiceNotesOffSince":null}"#).voice_notes_off_since, Some(0));
        let me = user(r#"{"id":"me","displayName":"Me","voiceNotesOffSince":100}"#);
        let msg = |from: &str, at: i64, name: &str, body: &str| Message {
            user_id: Some(from.into()),
            created_at: at,
            body: Some(body.into()),
            attachments: Some(vec![Attachment { filename: Some(name.into()), mime: Some("audio/aac".into()), ..Default::default() }]),
            ..Default::default()
        };
        assert!(me.refuses_all_of(&msg("sam", 200, "voice-1.aac", "")));
        assert!(!me.refuses_all_of(&msg("sam", 50, "voice-1.aac", "")));
        assert!(!me.refuses_all_of(&msg("sam", 200, "song.aac", "")));
        assert!(!me.refuses_all_of(&msg("sam", 200, "voice-1.aac", "listen")));
        assert!(!me.refuses_all_of(&msg("me", 200, "voice-1.aac", "")));

        let (sam, ann) = (user(r#"{"displayName":"Sam","voiceNotesOffSince":1}"#), user(r#"{"displayName":"Ann","voiceNotesOffSince":null}"#));
        assert_eq!(voice_notes_off_line([&ann].into_iter()), None);
        assert_eq!(voice_notes_off_line([&ann, &sam].into_iter()).unwrap(), "Sam has voice notes turned off.");
        assert_eq!(voice_notes_off_line([&me, &sam, &sam].into_iter()).unwrap(), "Me, Sam and Sam have voice notes turned off.");
    }

    #[test]
    fn public_user_deserializes_every_field() {
        let user: HearthUser = serde_json::from_str(USER_JSON).unwrap();
        assert_eq!(user.id.as_deref(), Some("8TavXOjQiUqk8mcZU8aAI"));
        assert_eq!(user.username.as_deref(), Some("b"));
        assert_eq!(user.display_name.as_deref(), Some("B"));
        assert_eq!(user.avatar_color.as_deref(), Some("#ffa94d"));
        assert!(user.avatar.is_none());
        assert!(user.wallpaper.is_none());
        assert_eq!(user.status.as_deref(), Some(presence::ONLINE));
        assert_eq!(user.status_message.as_deref(), Some("building a messenger"));
        assert!(user.is_online());
    }

    #[test]
    fn message_keeps_millisecond_timestamp_and_nested_shapes() {
        let m: Message = serde_json::from_str(&message_json()).unwrap();
        assert_eq!(m.created_at, 1730000000123);
        assert!(m.edited_at.is_none());
        assert!(!m.is_edited());
        assert!(!m.forwarded);
        let r = m.reply_to.as_ref().unwrap();
        assert_eq!(r.id.as_deref(), Some("msg_0"));
        assert_eq!(r.body.as_deref(), Some("earlier"));
        let atts = m.attachments.as_ref().unwrap();
        assert_eq!(atts.len(), 1);
        let a = &atts[0];
        assert_eq!(a.filename.as_deref(), Some("a.png"));
        assert_eq!(a.size, 1234);
        assert_eq!(a.width, Some(640));
        assert_eq!(a.encrypted, 0);
        assert!(!a.is_encrypted());
        assert!(a.is_image());
        let reactions = m.reactions.as_ref().unwrap();
        assert_eq!(reactions[0].user_id.as_deref(), Some("u2"));
        assert_eq!(reactions[0].emoji.as_deref(), Some("👍"));
        assert_eq!(m.user.as_ref().unwrap().display_name.as_deref(), Some("B"));
    }

    #[test]
    fn room_deserializes_members_reads_and_archived_flag() {
        let room: Room = serde_json::from_str(&room_json()).unwrap();
        assert_eq!(room.id.as_deref(), Some("room_1"));
        assert!(!room.is_direct());
        assert_eq!(room.name.as_deref(), Some("somewhere"));
        assert_eq!(room.topic.as_deref(), Some("the topic"));
        assert!(!room.encrypted);
        assert_eq!(room.members.as_ref().unwrap().len(), 1);
        assert_eq!(room.unread, 3);
        assert!(!room.archived);
        assert_eq!(room.reads.as_ref().unwrap()[0].last_read_at, 1730000000999);
        assert!(room.pinned.is_some());
        assert!(room.last_message.is_some());
    }

    #[test]
    fn direct_message_uses_the_other_member_as_title() {
        let mut room: Room = serde_json::from_str(&room_json()).unwrap();
        room.kind = Some("dm".into());
        room.name = Some(String::new());
        let members = room.members.as_mut().unwrap();
        members[0].id = Some("me".into());
        members[0].display_name = Some("Me".into());
        members.push(RoomMember { id: Some("them".into()), username: Some("ann".into()), display_name: Some("Ann".into()), ..Default::default() });
        assert!(room.is_direct());
        assert_eq!(room.title("me"), "Ann");
        assert_eq!(room.other_member("me").unwrap().id.as_deref(), Some("them"));
    }

    #[test]
    fn direct_message_falls_back_to_username_when_display_name_empty() {
        let room = Room {
            kind: Some("dm".into()),
            name: Some(String::new()),
            members: Some(vec![
                RoomMember { id: Some("me".into()), ..Default::default() },
                RoomMember { id: Some("them".into()), username: Some("ann".into()), display_name: Some(String::new()), ..Default::default() },
            ]),
            ..Default::default()
        };
        assert_eq!(room.title("me"), "ann");
    }

    #[test]
    fn login_envelope_unwraps_user() {
        let env: MeEnvelope = serde_json::from_str(&format!("{{ \"user\": {USER_JSON} }}")).unwrap();
        assert_eq!(env.user.unwrap().username.as_deref(), Some("b"));
    }

    #[test]
    fn contact_list_deserializes_ids_and_pending_sides() {
        let json = format!(r#"{{ "contacts": ["u1","u2"], "incoming": [ {USER_JSON} ], "outgoing": [] }}"#);
        let list: ContactList = serde_json::from_str(&json).unwrap();
        assert_eq!(list.contacts.unwrap().len(), 2);
        assert_eq!(list.incoming.unwrap().len(), 1);
        assert_eq!(list.outgoing.unwrap().len(), 0);
    }

    #[test]
    fn lookup_relation_optional_when_not_found() {
        let missing: LookupResult = serde_json::from_str("{ \"user\": null }").unwrap();
        assert!(!missing.found());
        assert!(missing.relation.is_none());
        let found: LookupResult = serde_json::from_str(
            r##"{ "user": { "id": "u1", "username": "ann", "displayName": "Ann", "avatarColor": "#7c6cff", "avatar": null }, "relation": "contact" }"##,
        )
        .unwrap();
        assert!(found.found());
        assert_eq!(found.relation.as_deref(), Some("contact"));
    }

    #[test]
    fn server_info_tolerates_missing_features_block() {
        let live: ServerInfo = serde_json::from_str(r#"{ "software": "hearth-server", "name": "Hearth", "version": "0.1.0", "apiVersion": 1 }"#).unwrap();
        assert_eq!(live.api_version, 1);
        assert!(live.supports_api_v1());
        assert!(live.features.is_none());
        assert!(!live.feature("calls"));
    }

    #[test]
    fn server_info_reads_feature_flags() {
        let info: ServerInfo = serde_json::from_str(r#"{ "apiVersion": 1, "features": { "twoStep": true, "calls": false } }"#).unwrap();
        assert!(info.feature("twoStep"));
        assert!(!info.feature("calls"));
        assert!(!info.feature("push"));
    }

    #[test]
    fn presence_status_rejects_offline_as_a_client_choice() {
        for s in ["online", "away", "busy", "invisible"] {
            assert!(presence::is_settable(Some(s)));
        }
        assert!(!presence::is_settable(Some("offline")));
        assert!(!presence::is_settable(None));
    }

    #[test]
    fn media_item_carries_message_and_author_unlike_nested_attachment() {
        let json = r#"{ "id": "att_9", "filename": "b.jpg", "mime": "image/jpeg", "size": 9,
            "width": null, "height": null, "encrypted": 1, "envelope": "env",
            "createdAt": 1730000000000, "messageId": "msg_9", "userId": "u1" }"#;
        let item: MediaItem = serde_json::from_str(json).unwrap();
        assert!(item.is_encrypted());
        assert_eq!(item.attachment.envelope.as_deref(), Some("env"));
        assert_eq!(item.created_at, 1730000000000);
        assert_eq!(item.message_id.as_deref(), Some("msg_9"));
        assert_eq!(item.user_id.as_deref(), Some("u1"));
    }

    #[test]
    fn added_members_reports_skipped_reasons() {
        let json = format!(r#"{{ "room": {}, "added": ["u1"], "skipped": [ {{ "id": "u2", "reason": "not one of your contacts" }} ] }}"#, room_json());
        let r: AddedMembers = serde_json::from_str(&json).unwrap();
        assert_eq!(r.added.unwrap().len(), 1);
        let skipped = r.skipped.unwrap();
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].reason.as_deref(), Some("not one of your contacts"));
    }

    #[test]
    fn attachment_encrypted_accepts_a_boolean_too() {
        let a: Attachment = serde_json::from_str(r#"{ "id": "x", "encrypted": true }"#).unwrap();
        assert!(a.is_encrypted());
    }
}
