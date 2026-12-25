//! Backups of what lives only on this computer (port of BackupService.cs): the settings ([`BackupSettings`]), the service that
//! seals and sends them ([`BackupService`]) and the readable copy of the chats ([`HistoryArchive`]). Same file names and formats as
//! the C# client and Hearth Live Messenger for Android, so either can restore what the other wrote.

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::backup::{aes_gcm_seal, b64, b64_decode, format, gzip, names, BackupError, BackupKey};
use crate::backup_targets::{Destination, RemoteEntry, Target};
use crate::error::{Error, Result};
use crate::models::{Message, Room};
use crate::session::Session;
use crate::store::Protector;

/// How often an automatic backup runs. Stored as its number (0..3), like the C# client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum BackupSchedule {
    #[default]
    Off = 0,
    Daily = 1,
    Weekly = 2,
    Monthly = 3,
}

impl BackupSchedule {
    pub fn from_number(n: i64) -> Self {
        match n {
            1 => BackupSchedule::Daily,
            2 => BackupSchedule::Weekly,
            3 => BackupSchedule::Monthly,
            _ => BackupSchedule::Off,
        }
    }
}

impl Serialize for BackupSchedule {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_i64(*self as i64)
    }
}

impl<'de> Deserialize<'de> for BackupSchedule {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(match &v {
            Value::Number(n) => BackupSchedule::from_number(n.as_i64().unwrap_or(0)),
            Value::String(s) => match s.to_ascii_lowercase().as_str() {
                "daily" => BackupSchedule::Daily,
                "weekly" => BackupSchedule::Weekly,
                "monthly" => BackupSchedule::Monthly,
                other => BackupSchedule::from_number(other.parse().unwrap_or(0)),
            },
            _ => BackupSchedule::Off,
        })
    }
}

/// What the last backup to one place did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupRun {
    /// Unix ms.
    pub at: i64,
    pub ok: bool,
    pub message: Option<String>,
    pub bytes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct State {
    schedule: BackupSchedule,
    #[serde(rename = "atMinute")]
    at_minute: i32,
    history: bool,
    media: bool,
    #[serde(rename = "fastOnly")]
    fast_only: bool,
    keep: i32,
    destinations: Vec<Destination>,
    runs: BTreeMap<String, BackupRun>,
    #[serde(rename = "keyOwner")]
    key_owner: Option<String>,
    #[serde(rename = "keyB64")]
    key_b64: Option<String>,
    #[serde(rename = "keyId")]
    key_id: Option<String>,
    #[serde(rename = "archiveStamp")]
    archive_stamp: Option<String>,
    #[serde(rename = "archiveAt")]
    archive_at: i64,
    #[serde(rename = "archiveBytes")]
    archive_bytes: i64,
}

impl Default for State {
    fn default() -> Self {
        State {
            schedule: BackupSchedule::Off,
            at_minute: 180,
            history: true,
            media: false,
            fast_only: true,
            keep: 3,
            destinations: Vec::new(),
            runs: BTreeMap::new(),
            key_owner: None,
            key_b64: None,
            key_id: None,
            archive_stamp: None,
            archive_at: 0,
            archive_bytes: 0,
        }
    }
}

/// How backups are set up on this computer: where they go, how often, what they hold, how many to keep, and what the last run did.
/// Passwords for the places and the cached backup key are sealed with the [`Protector`] when written, so no secret sits in the file
/// in the clear. Every setter saves at once and sends on [`BackupSettings::subscribe_changed`].
pub struct BackupSettings {
    path: PathBuf,
    protector: Option<Protector>,
    s: Mutex<State>,
    changed: broadcast::Sender<()>,
}

impl BackupSettings {
    /// Read the settings at `path` (missing or damaged means the defaults). With no protector, secrets are stored as they are
    /// (only for tests).
    pub fn new(path: impl Into<PathBuf>, protector: Option<Protector>) -> Self {
        let path = path.into();
        let mut s: State = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let unprotect = |v: &str| -> Option<String> {
            match &protector {
                Some(p) => p.unprotect(v).ok(),
                None => Some(v.to_string()),
            }
        };
        for d in s.destinations.iter_mut() {
            if let Some(p) = d.pass.as_deref().filter(|p| !p.is_empty()) {
                d.pass = unprotect(p);
            }
        }
        if let Some(k) = s.key_b64.as_deref().filter(|k| !k.is_empty()) {
            s.key_b64 = unprotect(k);
        }
        let (changed, _) = broadcast::channel(16);
        BackupSettings { path, protector, s: Mutex::new(s), changed }
    }

    /// The default place for the settings: `backup.json` in the app's data folder.
    pub fn default_path() -> PathBuf {
        crate::store::data_dir().join("backup.json")
    }

    pub fn subscribe_changed(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn schedule(&self) -> BackupSchedule {
        self.s.lock().schedule
    }
    pub fn set_schedule(&self, v: BackupSchedule) {
        self.edit(|s| s.schedule = v)
    }
    /// Minutes after midnight when an automatic backup is due (03:00 by default).
    pub fn at_minute(&self) -> i32 {
        self.s.lock().at_minute.clamp(0, 24 * 60 - 1)
    }
    pub fn set_at_minute(&self, v: i32) {
        self.edit(|s| s.at_minute = v)
    }
    pub fn include_history(&self) -> bool {
        self.s.lock().history
    }
    pub fn set_include_history(&self, v: bool) {
        self.edit(|s| s.history = v)
    }
    pub fn include_media(&self) -> bool {
        self.s.lock().media
    }
    pub fn set_include_media(&self, v: bool) {
        self.edit(|s| s.media = v)
    }
    pub fn fast_connection_only(&self) -> bool {
        self.s.lock().fast_only
    }
    pub fn set_fast_connection_only(&self, v: bool) {
        self.edit(|s| s.fast_only = v)
    }
    /// How many backups of each kind to keep in each place (1..30).
    pub fn keep(&self) -> usize {
        self.s.lock().keep.clamp(1, 30) as usize
    }
    pub fn set_keep(&self, v: i32) {
        self.edit(|s| s.keep = v)
    }
    pub fn destinations(&self) -> Vec<Destination> {
        self.s.lock().destinations.clone()
    }
    pub fn last_runs(&self) -> BTreeMap<String, BackupRun> {
        self.s.lock().runs.clone()
    }
    pub fn archive_stamp(&self) -> String {
        self.s.lock().archive_stamp.clone().unwrap_or_default()
    }
    pub fn set_archive_stamp(&self, v: &str) {
        self.edit(|s| s.archive_stamp = Some(v.to_string()))
    }
    pub fn archive_at(&self) -> i64 {
        self.s.lock().archive_at
    }
    pub fn set_archive_at(&self, v: i64) {
        self.edit(|s| s.archive_at = v)
    }
    pub fn archive_bytes(&self) -> i64 {
        self.s.lock().archive_bytes
    }
    pub fn set_archive_bytes(&self, v: i64) {
        self.edit(|s| s.archive_bytes = v)
    }

    /// Add a place; one without an id gets a fresh 12-hex-digit id. Returns the id.
    pub fn add_destination(&self, mut d: Destination) -> String {
        if d.id.as_deref().map(str::is_empty).unwrap_or(true) {
            d.id = Some(crate::backup::hex(&crate::e2ee::primitives::random_bytes(6)));
        }
        let id = d.id.clone().unwrap_or_default();
        self.edit(|s| s.destinations.push(d));
        id
    }

    pub fn remove_destination(&self, id: &str) {
        self.edit(|s| {
            s.destinations.retain(|d| d.id.as_deref() != Some(id));
            s.runs.remove(id);
        })
    }

    pub fn record(&self, destination_id: &str, run: BackupRun) {
        self.edit(|s| {
            s.runs.insert(destination_id.to_string(), run);
        })
    }

    /// The remembered backup key, if it belongs to `owner` ("serverUrl|userId").
    pub fn cached_key(&self, owner: &str) -> Option<BackupKey> {
        let s = self.s.lock();
        if s.key_owner.as_deref() != Some(owner) {
            return None;
        }
        let b = s.key_b64.as_deref().filter(|k| !k.is_empty())?;
        let id = s.key_id.as_deref().filter(|k| !k.is_empty())?;
        Some(BackupKey::new(b64_decode(b)?, id))
    }

    pub fn cache_key(&self, owner: &str, key: &BackupKey) {
        self.edit(|s| {
            s.key_owner = Some(owner.to_string());
            s.key_b64 = Some(b64(&key.bytes));
            s.key_id = Some(key.id.clone());
        })
    }

    fn edit(&self, f: impl FnOnce(&mut State)) {
        let copy = {
            let mut s = self.s.lock();
            f(&mut s);
            s.clone()
        };
        self.save(copy);
        let _ = self.changed.send(());
    }

    fn save(&self, mut copy: State) {
        let protect = |v: &str| -> Option<String> {
            match &self.protector {
                Some(p) => p.protect(v).ok(),
                None => Some(v.to_string()),
            }
        };
        for d in copy.destinations.iter_mut() {
            if let Some(p) = d.pass.as_deref().filter(|p| !p.is_empty()) {
                d.pass = protect(p);
            }
        }
        if let Some(k) = copy.key_b64.as_deref().filter(|k| !k.is_empty()) {
            copy.key_b64 = protect(k);
        }
        if let Ok(text) = serde_json::to_string_pretty(&copy) {
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if crate::store::write_atomic(&self.path, text.as_bytes()).is_ok() {
                crate::store::restrict(&self.path);
            }
        }
    }
}

/// What a backup or restore is doing right now, so a window can show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupActivity {
    pub restore: bool,
    /// A short sentence; `None` when the work is over.
    pub text: Option<String>,
}

/// Reads the app's settings to put in a backup.
pub type DumpSettings = Arc<dyn Fn() -> Option<Map<String, Value>> + Send + Sync>;
/// Puts restored settings back.
pub type RestoreSettings = Arc<dyn Fn(Map<String, Value>) + Send + Sync>;

/// Backing up what lives only on this computer: the encryption key that opens the encrypted chats (without it a lost computer means
/// those chats cannot be read again) and the settings, with a readable copy of the chats and their files if asked. Everything is sealed
/// with the account's key before it leaves, so none of the places can read it. The same file format and names as Hearth Live Messenger for Android.
#[derive(Clone)]
pub struct BackupService {
    inner: Arc<Inner>,
}

struct Inner {
    session: Session,
    settings: Arc<BackupSettings>,
    server_url: String,
    dump_settings: DumpSettings,
    restore_settings: RestoreSettings,
    gate: tokio::sync::Mutex<()>,
    running: Mutex<Option<CancellationToken>>,
    activity: broadcast::Sender<BackupActivity>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn scratch(prefix: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{prefix}{}", crate::backup::hex(&crate::e2ee::primitives::random_bytes(4))))
}

impl BackupService {
    pub fn new(
        session: Session,
        settings: Arc<BackupSettings>,
        server_url: impl Into<String>,
        dump_settings: DumpSettings,
        restore_settings: RestoreSettings,
    ) -> Self {
        let (activity, _) = broadcast::channel(64);
        BackupService {
            inner: Arc::new(Inner {
                session,
                settings,
                server_url: server_url.into(),
                dump_settings,
                restore_settings,
                gate: tokio::sync::Mutex::new(()),
                running: Mutex::new(None),
                activity,
            }),
        }
    }

    pub fn settings(&self) -> &Arc<BackupSettings> {
        &self.inner.settings
    }

    /// A short sentence while a backup or restore runs, and `text: None` when it is over.
    pub fn subscribe_activity(&self) -> broadcast::Receiver<BackupActivity> {
        self.inner.activity.subscribe()
    }

    fn say(&self, restore: bool, text: Option<&str>) {
        let _ = self.inner.activity.send(BackupActivity { restore, text: text.map(str::to_string) });
    }

    /// Stop the backup that is running, if any. [`BackupService::run_now`] then returns [`Error::Cancelled`].
    pub fn cancel(&self) {
        if let Some(c) = self.inner.running.lock().as_ref() {
            c.cancel();
        }
    }

    fn owner(&self) -> String {
        format!("{}|{}", self.inner.server_url, self.inner.session.me().and_then(|m| m.id).unwrap_or_default())
    }

    /// The key that seals this account's backups. The server gives it to the signed-in owner; it is remembered so a scheduled
    /// backup still runs when the server cannot be reached.
    pub async fn key(&self) -> Result<BackupKey> {
        let fetched = async {
            let dto = self.inner.session.api().backup_key().await.ok()?;
            let bytes = b64_decode(dto.key.as_deref()?)?;
            Some(BackupKey::new(bytes, dto.id.unwrap_or_default()))
        }
        .await;
        if let Some(key) = fetched {
            self.inner.settings.cache_key(&self.owner(), &key);
            return Ok(key);
        }
        self.inner.settings.cached_key(&self.owner()).ok_or_else(|| {
            BackupError::new("Could not get your backup key from the server. Check the connection and try again.").into()
        })
    }

    /// The JSON that goes in a backup: who made it, the settings and the encryption secret.
    pub fn content(&self) -> String {
        let mut doc = Map::new();
        doc.insert("createdWith".into(), json!("Hearth Live Messenger"));
        doc.insert("server".into(), json!(self.inner.server_url));
        doc.insert("userId".into(), json!(self.inner.session.me().and_then(|m| m.id)));
        doc.insert("settings".into(), (self.inner.dump_settings)().map(Value::Object).unwrap_or(Value::Null));
        if let Some(secret) = self.inner.session.e2ee().and_then(|e| e.export_secret()).filter(|s| !s.is_empty()) {
            doc.insert("e2eeSecret".into(), json!(secret));
        }
        Value::Object(doc).to_string()
    }

    /// A sealed backup file (v2, keyed) of [`BackupService::content`].
    pub fn make(&self, key: &BackupKey) -> Result<Vec<u8>> {
        Ok(format::seal_keyed(&self.content(), &key.bytes, &key.id)?)
    }

    pub fn target_for(&self, d: &Destination) -> Target {
        Target::for_destination(self.inner.session.api(), d)
    }

    /// Back up now to every place. One place failing does not stop the others; each gets its own result. With `force` false a chat
    /// archive is only made when a chat changed (or a week passed) since the last one.
    pub async fn run_now(&self, force: bool) -> Result<Vec<(Destination, BackupRun)>> {
        let _gate = self.inner.gate.lock().await;
        let token = CancellationToken::new();
        *self.inner.running.lock() = Some(token.clone());
        let work = scratch("hlm-backup-");
        let result = tokio::select! {
            r = self.run_inner(force, &work) => r,
            _ = token.cancelled() => Err(Error::Cancelled),
        };
        *self.inner.running.lock() = None;
        self.say(false, None);
        let _ = std::fs::remove_dir_all(&work);
        result
    }

    async fn run_inner(&self, force: bool, work: &Path) -> Result<Vec<(Destination, BackupRun)>> {
        let settings = &self.inner.settings;
        self.say(false, Some("Starting…"));
        let places = settings.destinations();
        if places.is_empty() {
            return Err(BackupError::new("Add a place to back up to first.").into());
        }
        let key = self.key().await?;
        let now = chrono::Local::now();
        std::fs::create_dir_all(work)?;
        self.say(false, Some("Preparing…"));
        let core_name = names::core(&now);
        let core_path = work.join(&core_name);
        std::fs::write(&core_path, self.make(&key)?)?;

        let stamp = self.archive_stamp();
        let unchanged = !force
            && settings.include_history()
            && !stamp.is_empty()
            && stamp == settings.archive_stamp()
            && settings.last_runs().values().all(|r| r.ok);
        let mut archive: Option<(String, PathBuf)> = None;
        if settings.include_history() && !unchanged {
            let name = names::archive(&now);
            let path = work.join(&name);
            let me = self.clone();
            HistoryArchive::new(self.inner.session.clone())
                .build(&path, &key, settings.include_media(), move |t| me.say(false, Some(t)))
                .await?;
            archive = Some((name, path));
        }

        let core_len = std::fs::metadata(&core_path).map(|m| m.len() as i64).unwrap_or(0);
        let archive_len = archive.as_ref().and_then(|(_, p)| std::fs::metadata(p).ok()).map(|m| m.len() as i64);
        let mut results = Vec::new();
        for d in places {
            let attempt = async {
                self.say(false, Some(&format!("Saving to {}…", d.label())));
                let target = self.target_for(&d);
                target.put(&core_name, &core_path).await?;
                if let Some((name, path)) = &archive {
                    target.put(name, path).await?;
                }
                self.prune(&target).await;
                Ok::<(), BackupError>(())
            }
            .await;
            let run = match attempt {
                Ok(()) => BackupRun {
                    at: now_ms(),
                    ok: true,
                    message: Some(
                        if !settings.include_history() {
                            "Backed up key and settings only. Chat history is switched off."
                        } else if unchanged {
                            "Backed up. No chat changed since the last archive, so that one was kept."
                        } else {
                            "Backed up"
                        }
                        .to_string(),
                    ),
                    bytes: core_len
                        + archive_len.unwrap_or(if settings.include_history() { settings.archive_bytes() } else { 0 }),
                },
                Err(e) => BackupRun { at: now_ms(), ok: false, message: Some(e.message), bytes: 0 },
            };
            settings.record(d.id.as_deref().unwrap_or_default(), run.clone());
            results.push((d, run));
        }
        if let Some(len) = archive_len {
            if results.iter().all(|(_, r)| r.ok) {
                settings.set_archive_stamp(&stamp);
                settings.set_archive_at(now_ms());
                settings.set_archive_bytes(len);
            }
        }
        Ok(results)
    }

    /// A fingerprint of the chats: each one's newest message, the week, and whether files are included. A change of any of them
    /// means a new archive. Same text and hash as the C# client.
    pub fn archive_stamp(&self) -> String {
        let mut rooms = self.inner.session.rooms();
        rooms.sort_by(|a, b| a.id_str().cmp(b.id_str()));
        stamp_of(&rooms, self.inner.settings.include_media(), chrono::Utc::now().timestamp())
    }

    async fn prune(&self, target: &Target) {
        let Ok(list) = target.list().await else { return };
        let all: Vec<String> = list.into_iter().map(|e| e.name).collect();
        let cores: Vec<&String> = all.iter().filter(|n| names::is_core(n)).collect();
        let archives: Vec<&String> = all.iter().filter(|n| names::is_archive(n)).collect();
        let keep = self.inner.settings.keep();
        for kind in [cores, archives] {
            for old in names::stale(&kind, keep) {
                let _ = target.delete(&old).await;
            }
        }
    }

    /// The backups found in a place, newest first. Hearth Live Messenger for Android's own backups in a shared folder are listed too.
    pub async fn backups_in(&self, d: &Destination) -> Result<Vec<RemoteEntry>> {
        let mut all: Vec<RemoteEntry> = self
            .target_for(d)
            .list()
            .await?
            .into_iter()
            .filter(|e| names::is_core(&e.name) || names::is_synced(&e.name))
            .collect();
        all.sort_by(|a, b| b.modified.cmp(&a.modified));
        Ok(all)
    }

    /// Fetch a backup from a place and put it back on this computer (see [`BackupService::apply`]).
    pub async fn restore_from(
        &self,
        d: &Destination,
        name: &str,
        passphrase: Option<&str>,
        password: Option<&str>,
    ) -> Result<String> {
        self.say(true, Some(&format!("Reading the backup from {}…", d.label())));
        let tmp = scratch("hlm-restore-");
        let result = async {
            self.target_for(d).get(name, &tmp).await?;
            let bytes = std::fs::read(&tmp)?;
            self.apply(&bytes, passphrase, password).await
        }
        .await;
        let _ = std::fs::remove_file(&tmp);
        self.say(true, None);
        result
    }

    /// Put a backup back on this computer: the encryption key first, then the settings. Returns a short description of what came
    /// back. A file that needs a passphrase or password fails with a [`BackupError`] saying so.
    pub async fn apply(&self, file: &[u8], passphrase: Option<&str>, password: Option<&str>) -> Result<String> {
        let key = self.key().await.ok();
        let text = format::open(
            file,
            passphrase,
            key.as_ref().map(|k| k.bytes.as_slice()),
            key.as_ref().map(|k| k.id.as_str()),
            password,
        )?;
        let data: Value = serde_json::from_str(&text)?;
        let secret = data.get("e2eeSecret").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        if let (Some(secret), Some(e2ee)) = (&secret, self.inner.session.e2ee()) {
            e2ee.import_secret(secret)?;
            let _ = e2ee.init(false).await;
        }
        if let Some(Value::Object(settings)) = data.get("settings") {
            (self.inner.restore_settings)(settings.clone());
        }
        Ok(if secret.is_some() { "Restored your encryption key and settings." } else { "Restored your settings." }.to_string())
    }
}

/// The archive fingerprint (see [`BackupService::archive_stamp`]); `rooms` sorted by id. `now_s` is Unix seconds.
pub fn stamp_of(rooms: &[Room], include_media: bool, now_s: i64) -> String {
    let opt = |v: Option<i64>| v.map(|x| x.to_string()).unwrap_or_default();
    let text = rooms
        .iter()
        .map(|r| {
            let last = match &r.last_message {
                None => String::new(),
                Some(m) => format!("{}:{}:{}", m.id_str(), opt(m.edited_at), opt(m.deleted_at)),
            };
            format!("{}:{}:{}", r.id_str(), last, r.members.as_ref().map(Vec::len).unwrap_or(0))
        })
        .collect::<Vec<_>>()
        .join("|");
    // .NET prints booleans as "True"/"False".
    let text = format!("{text}#{}#{}", if include_media { "True" } else { "False" }, now_s / (7 * 24 * 3600));
    crate::backup::hex(&Sha256::digest(text.as_bytes()))[..24].to_string()
}

/// A copy of your conversations to keep: every chat's messages as readable text and, if asked, the pictures and files in them, in one
/// zip. Each file inside is sealed with the account's key (AES-256-GCM, a fresh nonce each, nonce first), so an archive of encrypted
/// chats is never readable without it. The layout is Hearth Live Messenger for Android's: archive.json, README.txt, chats.json and media/.
pub struct HistoryArchive {
    session: Session,
}

pub const ARCHIVE_README: &str = "A Hearth Live Messenger copy of your conversations.\n\nchats.json   every chat with its messages, as text (compressed with gzip, then sealed)\nmedia/       the pictures and files in the chats, named by their id (names and types are in chats.json); a .gz name means compressed\narchive.json says how the files are sealed\n\nEach file is sealed with your account's backup key: AES-256-GCM, the 12 byte nonce first, then the sealed data.\n";

impl HistoryArchive {
    pub const MEDIA_LIMIT: usize = 64 * 1024 * 1024;

    pub fn new(session: Session) -> Self {
        HistoryArchive { session }
    }

    /// nonce(12) | AES-256-GCM(data) with the tag at the end.
    pub fn seal(key: &[u8], data: &[u8]) -> Result<Vec<u8>> {
        let nonce = crate::e2ee::primitives::random_bytes(12);
        let ct = aes_gcm_seal(key, &nonce, data)?;
        let mut all = nonce;
        all.extend_from_slice(&ct);
        Ok(all)
    }

    pub fn compressible(mime: Option<&str>) -> bool {
        let m = mime.unwrap_or("");
        m.starts_with("text/")
            || m.ends_with("json")
            || m.ends_with("xml")
            || m.ends_with("javascript")
            || matches!(m, "image/svg+xml" | "image/bmp" | "audio/wav" | "audio/x-wav" | "application/octet-stream")
    }

    /// Write the archive to `path`. `progress` gets a short sentence as it goes.
    pub async fn build(&self, path: &Path, key: &BackupKey, with_media: bool, progress: impl Fn(&str)) -> Result<()> {
        let rooms = self.session.rooms();
        let mut chats = Vec::new();
        let mut media = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        for (i, room) in rooms.iter().enumerate() {
            let title = self.room_title(room);
            progress(&format!("Reading {title} ({} of {})…", i + 1, rooms.len()));
            let messages = self.all(room.id_str()).await;
            let mut list = Vec::new();
            for m in messages {
                let mut atts = Vec::new();
                for a in m.attachments.iter().flatten() {
                    atts.push(json!({ "id": a.id, "filename": a.filename, "mime": a.real_mime(), "size": a.size }));
                    if with_media && m.deleted_at.is_none() {
                        media.push((a.clone(), room.id_str().to_string()));
                    }
                }
                let mut item = Map::new();
                item.insert("id".into(), json!(m.id));
                let from = m.user.as_ref().map(|u| u.display_name.clone().or_else(|| u.username.clone())).unwrap_or(Some(String::new()));
                item.insert("from".into(), json!(from));
                item.insert("at".into(), json!(m.created_at));
                item.insert("text".into(), json!(if m.deleted_at.is_some() { String::new() } else { m.body.clone().unwrap_or_default() }));
                if let Some(e) = m.edited_at {
                    item.insert("editedAt".into(), json!(e));
                }
                if m.deleted_at.is_some() {
                    item.insert("deleted".into(), json!(true));
                }
                item.insert("attachments".into(), Value::Array(atts));
                list.push(Value::Object(item));
            }
            let members: Vec<Value> = room
                .members
                .iter()
                .flatten()
                .map(|mm| json!(mm.display_name.clone().or_else(|| mm.username.clone())))
                .collect();
            let mut chat = Map::new();
            chat.insert("id".into(), json!(room.id));
            chat.insert("name".into(), json!(title));
            chat.insert("kind".into(), json!(room.kind));
            chat.insert("encrypted".into(), json!(room.encrypted));
            chat.insert("members".into(), Value::Array(members));
            chat.insert("messages".into(), Value::Array(list));
            chats.push(Value::Object(chat));
        }

        let file = std::fs::File::create(path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1));
        let put = |zip: &mut zip::ZipWriter<std::fs::File>, name: &str, bytes: &[u8]| -> Result<()> {
            zip.start_file(name, options).map_err(|e| Error::Io(std::io::Error::other(e)))?;
            zip.write_all(bytes)?;
            Ok(())
        };
        let header = json!({ "ember_archive": 1, "encrypted": true, "keyed": true, "keyId": key.id, "compressed": true });
        put(&mut zip, "archive.json", header.to_string().as_bytes())?;
        put(&mut zip, "README.txt", ARCHIVE_README.as_bytes())?;
        let total = media.len();
        for (done, (a, room_id)) in media.iter().enumerate() {
            progress(&format!("Saving pictures and files ({} of {total})…", done + 1));
            let id = a.id.clone().unwrap_or_default();
            if a.size > Self::MEDIA_LIMIT as i64 {
                skipped.push(format!("{id}: larger than {} MB", Self::MEDIA_LIMIT / 1024 / 1024));
                continue;
            }
            let bytes = self.session.download_attachment(room_id, a).await.ok().flatten();
            let Some(bytes) = bytes else {
                skipped.push(format!("{id}: could not be downloaded"));
                continue;
            };
            if bytes.len() > Self::MEDIA_LIMIT {
                skipped.push(format!("{id}: larger than {} MB", Self::MEDIA_LIMIT / 1024 / 1024));
                continue;
            }
            if Self::compressible(a.real_mime().as_deref()) {
                put(&mut zip, &format!("media/{id}.gz"), &Self::seal(&key.bytes, &gzip(&bytes))?)?;
            } else {
                put(&mut zip, &format!("media/{id}"), &Self::seal(&key.bytes, &bytes)?)?;
            }
        }
        let index = json!({ "chats": chats, "skipped": skipped, "madeAt": now_ms() });
        put(&mut zip, "chats.json", &Self::seal(&key.bytes, &gzip(index.to_string().as_bytes()))?)?;
        zip.finish().map_err(|e| Error::Io(std::io::Error::other(e)))?;
        Ok(())
    }

    fn room_title(&self, room: &Room) -> String {
        if let Some(n) = room.name.as_deref().filter(|n| !n.is_empty()) {
            return n.to_string();
        }
        let me = self.session.me().and_then(|m| m.id);
        room.members
            .iter()
            .flatten()
            .find(|m| m.id != me)
            .map(|o| o.display_name.clone().or_else(|| o.username.clone()).unwrap_or_default())
            .unwrap_or_else(|| "Chat".to_string())
    }

    /// Every message of a chat, oldest first, a page at a time, readable (encrypted ones opened).
    async fn all(&self, room_id: &str) -> Vec<Message> {
        let mut seen: HashMap<String, Message> = HashMap::new();
        let mut before: Option<i64> = None;
        loop {
            let page = match self.session.api().messages(room_id, before, 50).await {
                Ok(p) => p,
                Err(_) => break,
            };
            if page.is_empty() {
                break;
            }
            let oldest = page.iter().map(|m| m.created_at).min().unwrap_or(0);
            let count = page.len();
            for mut m in page {
                let id = m.id_str().to_string();
                if seen.contains_key(&id) {
                    continue;
                }
                m.body = self.session.readable(room_id, m.body.as_deref());
                seen.insert(id, m);
            }
            if before.map(|b| oldest >= b).unwrap_or(false) {
                break;
            }
            before = Some(oldest);
            if count < 50 {
                break;
            }
        }
        let mut out: Vec<Message> = seen.into_values().collect();
        out.sort_by_key(|m| m.created_at);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn settings_defaults_and_clamps() {
        let dir = tmp();
        let s = BackupSettings::new(dir.path().join("backup.json"), None);
        assert_eq!(s.schedule(), BackupSchedule::Off);
        assert_eq!(s.at_minute(), 180);
        assert!(s.include_history());
        assert!(!s.include_media());
        assert!(s.fast_connection_only());
        assert_eq!(s.keep(), 3);
        s.set_keep(99);
        assert_eq!(s.keep(), 30);
        s.set_keep(0);
        assert_eq!(s.keep(), 1);
        s.set_at_minute(5000);
        assert_eq!(s.at_minute(), 24 * 60 - 1);
    }

    #[test]
    fn settings_round_trip_with_protected_secrets() {
        let dir = tmp();
        let path = dir.path().join("backup.json");
        let protector = Protector::file_only(dir.path().to_path_buf());
        let s = BackupSettings::new(&path, Some(protector.clone()));
        let mut changed = s.subscribe_changed();
        s.set_schedule(BackupSchedule::Weekly);
        assert!(changed.try_recv().is_ok());
        let id = s.add_destination(Destination {
            kind: Some("dav".into()),
            label: Some("NAS".into()),
            uri: Some("https://nas/dav".into()),
            user: Some("u".into()),
            pass: Some("hunter2".into()),
            ..Default::default()
        });
        assert_eq!(id.len(), 12);
        s.cache_key("https://h|u1", &BackupKey::of(&[7u8; 32]));
        s.record(&id, BackupRun { at: 5, ok: true, message: Some("Backed up".into()), bytes: 10 });

        let raw: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["schedule"], json!(2));
        let stored_pass = raw["destinations"][0]["pass"].as_str().unwrap();
        assert_ne!(stored_pass, "hunter2");
        assert_ne!(raw["keyB64"].as_str().unwrap(), b64(&[7u8; 32]));

        let again = BackupSettings::new(&path, Some(protector));
        assert_eq!(again.schedule(), BackupSchedule::Weekly);
        assert_eq!(again.destinations()[0].pass.as_deref(), Some("hunter2"));
        assert_eq!(again.cached_key("https://h|u1").unwrap().bytes, vec![7u8; 32]);
        assert!(again.cached_key("https://h|other").is_none());
        assert!(again.last_runs()[&id].ok);
        again.remove_destination(&id);
        assert!(again.destinations().is_empty());
        assert!(again.last_runs().is_empty());
    }

    #[test]
    fn reads_csharp_settings_file() {
        let dir = tmp();
        let path = dir.path().join("backup.json");
        std::fs::write(
            &path,
            r#"{"schedule":1,"atMinute":120,"history":false,"media":true,"fastOnly":false,"keep":5,
               "destinations":[{"id":"abc","kind":"folder","label":"USB","uri":"/mnt/usb","user":null,"pass":null,"extra":null}],
               "runs":{"abc":{"at":1,"ok":false,"message":"nope","bytes":0}},"keyOwner":null,"keyB64":null,"keyId":null,
               "archiveStamp":null,"archiveAt":0,"archiveBytes":0}"#,
        )
        .unwrap();
        let s = BackupSettings::new(&path, None);
        assert_eq!(s.schedule(), BackupSchedule::Daily);
        assert_eq!(s.at_minute(), 120);
        assert!(!s.include_history());
        assert!(s.include_media());
        assert_eq!(s.keep(), 5);
        assert_eq!(s.destinations()[0].uri.as_deref(), Some("/mnt/usb"));
        assert_eq!(s.last_runs()["abc"].message.as_deref(), Some("nope"));
    }

    #[test]
    fn stamp_matches_dotnet_text() {
        let rooms: Vec<Room> = serde_json::from_value(json!([
            { "id": "a", "members": [{"id":"u1"},{"id":"u2"}], "lastMessage": { "id": "m1", "createdAt": 1, "editedAt": 5 } },
            { "id": "b" }
        ]))
        .unwrap();
        let text = "a:m1:5::2|b::0#False#2";
        let want = crate::backup::hex(&Sha256::digest(text.as_bytes()))[..24].to_string();
        assert_eq!(stamp_of(&rooms, false, 2 * 7 * 24 * 3600 + 10), want);
        assert_ne!(stamp_of(&rooms, true, 2 * 7 * 24 * 3600 + 10), want);
    }

    #[test]
    fn archive_seal_opens_with_the_key() {
        let key = BackupKey::of(&[3u8; 32]);
        let sealed = HistoryArchive::seal(&key.bytes, b"hello").unwrap();
        assert_eq!(sealed.len(), 12 + 5 + 16);
        let open = crate::backup::aes_gcm_open(&key.bytes, &sealed[..12], &sealed[12..]).unwrap();
        assert_eq!(open, b"hello");
        assert!(HistoryArchive::compressible(Some("text/plain")));
        assert!(HistoryArchive::compressible(Some("application/json")));
        assert!(!HistoryArchive::compressible(Some("image/png")));
        assert!(!HistoryArchive::compressible(None));
    }

    #[allow(dead_code)]
    fn futures_are_send(s: BackupService, d: Destination) {
        fn send<T: Send>(_: T) {}
        send(s.run_now(false));
        send(s.restore_from(&d, "x", None, None));
        send(s.apply(&[], None, None));
    }

    #[test]
    fn schedule_reads_numbers_and_names() {
        let v: BackupSchedule = serde_json::from_str("3").unwrap();
        assert_eq!(v, BackupSchedule::Monthly);
        let v: BackupSchedule = serde_json::from_str("\"Weekly\"").unwrap();
        assert_eq!(v, BackupSchedule::Weekly);
        assert_eq!(serde_json::to_string(&BackupSchedule::Daily).unwrap(), "1");
    }
}
