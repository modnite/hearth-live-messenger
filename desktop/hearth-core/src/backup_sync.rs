//! One backup per account, shared by every client. Signing in with a password puts it back without being asked: the keys that open the
//! encrypted chats, files and voice notes, and on a new install the look of the app. Messages and attachments themselves live on the
//! server, so with the keys in hand every client shows the same content.
//!
//! The file is Hearth Live Messenger for Android's version 3 backup, kept on the Hearth server. It is sealed under a random key that only the account password opens
//! (Argon2id), so the server cannot read it. Each client changes only its own part and passes the rest on untouched:
//!
//! | field | owner |
//! |---|---|
//! | `e2eeKeys` | everyone: group keys by id, added to and never removed |
//! | `e2eeSecret` | the device that wrote the file (older clients read it) |
//! | `settings`, `stickers`, `gifs` | Hearth Live Messenger for Android |
//! | `desktopSettings` | the Windows and Linux client |

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::backup::{b64, b64_decode, format, names, password_wrap, BackupError, BackupKey};
use crate::backup_service::{DumpSettings, RestoreSettings};
use crate::error::Result;
use crate::models::ServerBackupFile;
use crate::session::Session;
use crate::store::Protector;

/// Hearth Live Messenger for Android's Argon2id cost.
const MEMORY_KIB: u32 = 65_536;
const PASSES: u32 = 3;
const LANES: u32 = 1;
/// A synced backup never removes files a person's own schedule may still want (30 is the most it can keep).
const KEEP: usize = 30;

/// What signing in found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInRestore {
    /// The account's backup was put back.
    Restored,
    /// There was none yet; this device made the first one.
    Fresh,
    /// There is one, but this password does not open it. Nothing is written until [`BackupSync::restore_with`] or
    /// [`BackupSync::start_fresh`], so it is not buried under a newer one.
    NeedsEarlierPassword,
    /// Switched off, or the server keeps no backups.
    Off,
}

/// What a save did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Written,
    /// The server's copy already says the same.
    Current,
    /// The newest backup is one this device cannot open, so it was left alone.
    CannotOpen,
    /// No password has been typed on this device yet, so it holds no key.
    NoPassword,
    Off,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AccountState {
    /// The backup key, sealed by the [`Protector`].
    key: Option<String>,
    envelope: Option<Value>,
    /// The envelope was made here (a password typed or changed) and is not on the server yet.
    envelope_is_new: bool,
    /// This device's settings are the account's: put back from its backup, or already saved in it. Nothing replaces them after that.
    settings_restored: bool,
    /// Unix ms of the last time the server's copy was known to be up to date.
    at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct State {
    enabled: bool,
    accounts: BTreeMap<String, AccountState>,
}

impl Default for State {
    fn default() -> Self {
        State { enabled: true, accounts: BTreeMap::new() }
    }
}

struct Inner {
    session: Session,
    server_url: String,
    path: PathBuf,
    protector: Option<Protector>,
    dump: DumpSettings,
    restore: RestoreSettings,
    state: Mutex<State>,
    gate: tokio::sync::Mutex<()>,
    /// A backup was found and is being put back.
    restoring: tokio::sync::watch::Sender<bool>,
}

/// Keeps this account's backup on the server current, and puts it back at sign-in.
#[derive(Clone)]
pub struct BackupSync {
    inner: Arc<Inner>,
}

/// The newest backup on the server, opened.
struct Opened {
    content: Map<String, Value>,
    key: BackupKey,
    envelope: Option<Value>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

async fn slow<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|_| BackupError::new("The backup was interrupted.").into())
}

async fn wrap(key: &BackupKey, password: &str) -> Result<Value> {
    let (bytes, password) = (key.bytes.clone(), password.to_string());
    Ok(slow(move || password_wrap::wrap(&bytes, &password, MEMORY_KIB, PASSES, LANES)).await??)
}

async fn opens(envelope: &Value, password: &str) -> bool {
    let (Some(e), p) = (envelope.as_object().cloned(), password.to_string()) else { return false };
    slow(move || password_wrap::unwrap(&e, &p).is_ok()).await.unwrap_or(false)
}

impl BackupSync {
    pub fn new(session: Session, server_url: impl Into<String>, path: impl Into<PathBuf>, protector: Option<Protector>, dump: DumpSettings, restore: RestoreSettings) -> Self {
        let path = path.into();
        let state = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        BackupSync {
            inner: Arc::new(Inner { session, server_url: server_url.into(), path, protector, dump, restore, state: Mutex::new(state), gate: tokio::sync::Mutex::new(()), restoring: tokio::sync::watch::channel(false).0 }),
        }
    }

    pub fn default_path() -> PathBuf {
        crate::store::data_dir().join("backup-sync.json")
    }

    /// True from the moment a backup is found until it is back (or could not be put back).
    pub fn restoring(&self) -> tokio::sync::watch::Receiver<bool> {
        self.inner.restoring.subscribe()
    }

    pub fn enabled(&self) -> bool {
        self.inner.state.lock().enabled
    }

    pub fn set_enabled(&self, on: bool) {
        self.edit(|s| s.enabled = on);
    }

    /// Unix ms of the last time the backup was known to be up to date; 0 for never.
    pub fn last_at(&self) -> i64 {
        self.account().at
    }

    fn owner(&self) -> String {
        format!("{}|{}", self.inner.server_url, self.inner.session.me().and_then(|m| m.id).unwrap_or_default())
    }

    fn account(&self) -> AccountState {
        self.inner.state.lock().accounts.get(&self.owner()).cloned().unwrap_or_default()
    }

    fn edit(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.inner.state.lock();
        f(&mut s);
        if let Ok(text) = serde_json::to_string_pretty(&*s) {
            if let Some(dir) = self.inner.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if crate::store::write_atomic(&self.inner.path, text.as_bytes()).is_ok() {
                crate::store::restrict(&self.inner.path);
            }
        }
    }

    fn edit_account(&self, f: impl FnOnce(&mut AccountState)) {
        let owner = self.owner();
        self.edit(|s| f(s.accounts.entry(owner).or_default()));
    }

    fn local_key(&self) -> Option<BackupKey> {
        let stored = self.account().key?;
        let text = match &self.inner.protector {
            Some(p) => p.unprotect(&stored).ok()?,
            None => stored,
        };
        Some(BackupKey::of(&b64_decode(&text)?))
    }

    fn set_key(&self, key: &BackupKey, envelope: Value, is_new: bool) -> Result<()> {
        let text = b64(&key.bytes);
        let stored = match &self.inner.protector {
            Some(p) => p.protect(&text)?,
            None => text,
        };
        self.edit_account(|a| {
            a.key = Some(stored);
            a.envelope = Some(envelope);
            a.envelope_is_new = is_new;
        });
        Ok(())
    }

    /// The newest backup on the server and its bytes; `None` when there is none.
    async fn newest(&self) -> Result<Option<Vec<u8>>> {
        let files = self.inner.session.api().list_server_backups().await?.files;
        let Some(name) = newest_of(&files) else { return Ok(None) };
        let tmp = std::env::temp_dir().join(format!("hlm-sync-{}", crate::backup::hex(&crate::e2ee::primitives::random_bytes(6))));
        let got = self.inner.session.api().get_server_backup(&name, &tmp).await;
        let bytes = std::fs::read(&tmp);
        let _ = std::fs::remove_file(&tmp);
        got?;
        Ok(Some(bytes?))
    }

    /// Open a backup with the password, with this device's own key, or (older ones) with the key the server keeps for the account.
    async fn open(&self, file: &[u8], password: Option<&str>) -> Result<Opened> {
        let envelope = format::envelope_of(file)?;
        let sealed_with = format::key_id_of(file)?;
        let mut key = self.local_key().filter(|k| sealed_with.as_deref() == Some(k.id.as_str()));
        if key.is_none() {
            key = match (envelope.as_ref().and_then(Value::as_object), password) {
                (Some(e), Some(p)) => {
                    let (e, p) = (e.clone(), p.to_string());
                    Some(BackupKey::of(&slow(move || password_wrap::unwrap(&e, &p)).await??))
                }
                (Some(_), None) => return Err(BackupError::needs_password("This backup is sealed under your account password.").into()),
                (None, _) if sealed_with.is_some() => {
                    let dto = self.inner.session.api().backup_key().await?;
                    dto.key.as_deref().and_then(b64_decode).map(|b| BackupKey::of(&b))
                }
                // The oldest kind, sealed with a passphrase; it may well be the password.
                (None, _) => None,
            };
        }
        let text = {
            let (file, key, password) = (file.to_vec(), key.clone(), password.map(str::to_string));
            slow(move || format::open(&file, password.as_deref(), key.as_ref().map(|k| k.bytes.as_slice()), key.as_ref().map(|k| k.id.as_str()), None)).await??
        };
        let mut content: Map<String, Value> = serde_json::from_str(&text)?;
        // The old Windows client kept its own settings under the name that is Hearth Live Messenger for Android's in a shared backup.
        if envelope.is_none() && content.get("createdWith").and_then(Value::as_str) == Some("Hearth Live Messenger") {
            content.remove("settings");
        }
        // The server's own key is never used for new backups: they are sealed so that the server cannot open them.
        let key = match (&envelope, key) {
            (Some(_), Some(k)) => k,
            _ => BackupKey::of(&crate::e2ee::primitives::random_bytes(32)),
        };
        Ok(Opened { content, key, envelope })
    }

    /// Call right after signing in with a password: puts the account's backup back, then makes sure the server has a current one.
    /// `new_install` says whether the look of the app may be replaced too.
    pub async fn signed_in(&self, password: &str, new_install: bool) -> Result<SignInRestore> {
        if !self.enabled() {
            return Ok(SignInRestore::Off);
        }
        self.restore_sealed_under(password, password, new_install).await
    }

    /// Put the backup back with the password the account had when it was made; from then on it is under `password`.
    pub async fn restore_with(&self, earlier: &str, password: &str, new_install: bool) -> Result<SignInRestore> {
        self.restore_sealed_under(earlier, password, new_install).await
    }

    async fn restore_sealed_under(&self, sealed: &str, password: &str, new_install: bool) -> Result<SignInRestore> {
        let r = self.put_back_newest(sealed, password, new_install).await;
        self.inner.restoring.send_replace(false);
        if matches!(r, Ok(SignInRestore::Restored | SignInRestore::Fresh)) {
            // What was there is back; a save that fails is tried again by whoever keeps the backup current.
            if let Err(e) = self.save().await {
                log::warn!("backup after signing in: {e}");
            }
        }
        r
    }

    async fn put_back_newest(&self, sealed: &str, password: &str, new_install: bool) -> Result<SignInRestore> {
        let found = {
            let _gate = self.inner.gate.lock().await;
            match self.newest().await {
                Ok(Some(file)) => {
                    self.inner.restoring.send_replace(true);
                    match self.open(&file, Some(sealed)).await {
                    Ok(o) => {
                        self.put_back(&o.content, new_install).await?;
                        // Already under this password: keep its envelope, so signing in does not write the same backup again.
                        match o.envelope {
                            Some(e) if opens(&e, password).await => self.set_key(&o.key, e, false)?,
                            _ => self.set_key(&o.key, wrap(&o.key, password).await?, true)?,
                        }
                        true
                    }
                    Err(crate::error::Error::Backup(e)) if e.needs_password || e.needs_passphrase => return Ok(SignInRestore::NeedsEarlierPassword),
                    Err(e) => return Err(e),
                }
                }
                Ok(None) => {
                    self.own_key(password).await?;
                    false
                }
                Err(e) if e.is_not_found() => return Ok(SignInRestore::Off),
                Err(e) => return Err(e),
            }
        };
        Ok(if found { SignInRestore::Restored } else { SignInRestore::Fresh })
    }

    /// Leave the backup that will not open and begin a new one. The old file stays on the server.
    pub async fn start_fresh(&self, password: &str) -> Result<()> {
        let _gate = self.inner.gate.lock().await;
        self.own_key(password).await?;
        self.write(Map::new()).await
    }

    /// The account password was changed on this device.
    pub async fn password_changed(&self, password: &str) -> Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        {
            let _gate = self.inner.gate.lock().await;
            self.own_key(password).await?;
        }
        self.save().await?;
        Ok(())
    }

    /// This device's key (made if it has none) put under `password`.
    async fn own_key(&self, password: &str) -> Result<()> {
        let key = self.local_key().unwrap_or_else(|| BackupKey::of(&crate::e2ee::primitives::random_bytes(32)));
        let envelope = wrap(&key, password).await?;
        self.set_key(&key, envelope, true)
    }

    async fn put_back(&self, content: &Map<String, Value>, new_install: bool) -> Result<()> {
        if let Some(e2ee) = self.inner.session.e2ee() {
            let keys: BTreeMap<String, String> = content.get("e2eeKeys").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
            e2ee.restore(content.get("e2eeSecret").and_then(Value::as_str), &keys).await?;
        }
        if new_install && !self.account().settings_restored {
            if let Some(Value::Object(s)) = content.get("desktopSettings") {
                (self.inner.restore)(s.clone());
            }
        }
        self.edit_account(|a| a.settings_restored = true);
        Ok(())
    }

    /// Bring the server's copy up to date, if syncing is on.
    pub async fn save(&self) -> Result<Saved> {
        if !self.enabled() {
            return Ok(Saved::Off);
        }
        self.save_now().await
    }

    /// [`BackupSync::save`] whether or not syncing is on ("Back up now").
    pub async fn save_now(&self) -> Result<Saved> {
        let _gate = self.inner.gate.lock().await;
        let account = self.account();
        if self.local_key().is_none() || account.envelope.is_none() {
            return Ok(Saved::NoPassword);
        }
        let base = match self.newest().await? {
            None => Map::new(),
            Some(file) => {
                let o = match self.open(&file, None).await {
                    Ok(o) => o,
                    Err(crate::error::Error::Backup(_)) => return Ok(Saved::CannotOpen),
                    Err(e) => return Err(e),
                };
                // The password was changed on another device: its envelope is the one that opens now.
                if !account.envelope_is_new && o.envelope.is_some() && o.envelope != account.envelope {
                    self.set_key(&o.key, o.envelope.clone().unwrap_or_default(), false)?;
                }
                if !account.envelope_is_new && o.envelope.is_some() && self.merged(&o.content) == o.content {
                    self.edit_account(|a| {
                        a.at = now_ms();
                        a.settings_restored = true;
                    });
                    return Ok(Saved::Current);
                }
                o.content
            }
        };
        self.write(base).await?;
        Ok(Saved::Written)
    }

    /// `base` with this device's part put in.
    fn merged(&self, base: &Map<String, Value>) -> Map<String, Value> {
        let mut doc = base.clone();
        doc.insert("server".into(), json!(self.inner.server_url));
        doc.insert("userId".into(), json!(self.inner.session.me().and_then(|m| m.id)));
        doc.entry("createdWith").or_insert_with(|| json!("Hearth Live Messenger"));
        if let Some(e) = self.inner.session.e2ee() {
            // Kept from the device that wrote it first: any one device's opens the chats, and swapping it every time would make each
            // device's backup look changed to the next.
            if !doc.get("e2eeSecret").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false) {
                if let Some(s) = e.export_secret() {
                    doc.insert("e2eeSecret".into(), json!(s));
                }
            }
            let mut keys = doc.get("e2eeKeys").and_then(Value::as_object).cloned().unwrap_or_default();
            for (k, v) in e.export_keys() {
                keys.insert(k, json!(v));
            }
            doc.insert("e2eeKeys".into(), Value::Object(keys));
        }
        if let Some(s) = (self.inner.dump)() {
            doc.insert("desktopSettings".into(), Value::Object(s));
        }
        doc
    }

    async fn write(&self, base: Map<String, Value>) -> Result<()> {
        let (Some(key), Some(envelope)) = (self.local_key(), self.account().envelope) else {
            return Err(BackupError::needs_password("Sign in with your password first.").into());
        };
        let file = format::seal_keyed_with_envelope(&Value::Object(self.merged(&base)).to_string(), &key.bytes, &key.id, &envelope)?;
        let api = self.inner.session.api();
        api.put_server_backup(&names::shared_core(&chrono::Local::now()), file).await?;
        self.edit_account(|a| {
            a.envelope_is_new = false;
            a.at = now_ms();
            a.settings_restored = true;
        });
        if let Ok(list) = api.list_server_backups().await {
            for old in stale(list.files) {
                let _ = api.delete_server_backup(&old).await;
            }
        }
        Ok(())
    }
}

fn cores(files: &[ServerBackupFile]) -> Vec<(i64, String)> {
    let mut all: Vec<(i64, String)> = files
        .iter()
        .filter_map(|f| Some((f.modified_at, f.name.clone()?)))
        .filter(|(_, n)| names::is_core(n) || names::is_synced(n))
        .collect();
    // By the server's clock: the names carry each device's own local time.
    all.sort_by(|a, b| b.cmp(a));
    all
}

fn newest_of(files: &[ServerBackupFile]) -> Option<String> {
    cores(files).into_iter().next().map(|(_, n)| n)
}

fn stale(files: Vec<ServerBackupFile>) -> Vec<String> {
    cores(&files).into_iter().skip(KEEP).map(|(_, n)| n).collect()
}

/// Against a real Hearth server: `HEARTH_TEST_SERVER=http://127.0.0.1:8080 HEARTH_TEST_USER=.. HEARTH_TEST_PASSWORD=..`, an account with no
/// backups whose password the test may change. Skipped without them.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::e2ee::MemoryKeyStore;

    struct Device {
        sync: BackupSync,
        looks: Arc<Mutex<Map<String, Value>>>,
        _dir: tempfile::TempDir,
    }

    async fn device(server: &str, user: &str, password: &str, id: &str, theme: i64) -> Device {
        let session = Session::new(crate::api::ApiClient::new(server).unwrap(), id);
        session.sign_in(user, password, None).await.unwrap();
        session.enable_e2ee(Arc::new(MemoryKeyStore::new(id)));
        let looks = Arc::new(Mutex::new(json!({ "theme": theme }).as_object().unwrap().clone()));
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (looks.clone(), looks.clone());
        let sync = BackupSync::new(session, server, dir.path().join("s.json"), None, Arc::new(move || Some(a.lock().clone())), Arc::new(move |s| *b.lock() = s));
        Device { sync, looks, _dir: dir }
    }

    #[test]
    fn the_newest_is_by_the_servers_clock_and_only_backups_count() {
        let f = |n: &str, at: i64| ServerBackupFile { name: Some(n.into()), size: 1, modified_at: at };
        let files = [f("ember-backup-20261221-230000.embkup", 5), f("hearth-backup-20261221-100000.hbkup", 9), f("ember-archive-20261221-110000.zip", 20), f("ember-media-abc", 30)];
        assert_eq!(newest_of(&files).as_deref(), Some("hearth-backup-20261221-100000.hbkup"));
        assert!(stale(files.to_vec()).is_empty());
    }

    #[tokio::test]
    async fn devices_restore_each_other_through_a_real_server() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(server), Some(user), Some(first)) = (var("HEARTH_TEST_SERVER"), var("HEARTH_TEST_USER"), var("HEARTH_TEST_PASSWORD")) else { return };
        let second = format!("{first}-new");

        let a = device(&server, &user, &first, "pc-a", 2).await;
        a.sync.inner.session.e2ee().unwrap().init(true).await.unwrap();
        let sealed = a.sync.inner.session.e2ee().unwrap().encrypt_text("r", "hello").unwrap();
        assert_eq!(a.sync.signed_in(&first, true).await.unwrap(), SignInRestore::Fresh);
        assert_eq!(a.sync.save().await.unwrap(), Saved::Current);
        a.looks.lock().insert("theme".into(), json!(1));
        a.sync.put_back_newest(&first, &first, true).await.unwrap();
        assert_eq!(a.looks.lock()["theme"], 1, "what was changed since the backup stays, even at a sign-in that looks like the first");
        a.looks.lock().insert("theme".into(), json!(2));

        let b = device(&server, &user, &first, "pc-b", 0).await;
        assert_eq!(b.sync.signed_in(&first, true).await.unwrap(), SignInRestore::Restored);
        assert_eq!(b.looks.lock()["theme"], 2);
        let files = b.sync.inner.session.api().list_server_backups().await.unwrap().files;
        assert_eq!(files.len(), 1, "signing in elsewhere does not write the same backup again");
        assert_eq!(b.sync.inner.session.e2ee().unwrap().decrypt_text("r", &sealed).as_deref(), Some("hello"));

        // The password changes on b; a still saves, and a new device opens the result with the new password.
        b.sync.inner.session.api().change_password(&first, &second).await.unwrap();
        b.sync.password_changed(&second).await.unwrap();
        let a2 = Device { sync: a.sync.clone(), looks: a.looks.clone(), _dir: tempfile::tempdir().unwrap() };
        a2.sync.inner.session.sign_in(&user, &second, None).await.unwrap();
        a.looks.lock().insert("theme".into(), json!(1));
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        assert_eq!(a.sync.save().await.unwrap(), Saved::Written);
        let c = device(&server, &user, &second, "pc-c", 0).await;
        assert_eq!(c.sync.signed_in(&second, false).await.unwrap(), SignInRestore::Restored);
        assert_eq!(c.looks.lock()["theme"], 0, "an install already in use keeps its look");

        // A password the backup was never put under: ask, write nothing, then open it with the earlier one.
        let d = device(&server, &user, &second, "pc-d", 0).await;
        assert_eq!(d.sync.signed_in("something else", true).await.unwrap(), SignInRestore::NeedsEarlierPassword);
        assert_eq!(d.sync.save().await.unwrap(), Saved::NoPassword);
        assert_eq!(d.sync.restore_with(&second, "something else", true).await.unwrap(), SignInRestore::Restored);
    }

    /// One half of a check across clients; Hearth Live Messenger for Android's BackupSyncServerTest is the other. `HEARTH_TEST_STEP=leave` signs in as the first
    /// device and writes a message only it can read to `HEARTH_TEST_FILE`; `=check` signs in as a new one after Hearth Live Messenger for Android saved.
    #[tokio::test]
    async fn the_phone_and_the_desktop_share_one_backup() {
        let var = |k: &str| std::env::var(k).ok();
        let (Some(step), Some(file), Some(server), Some(user), Some(password)) =
            (var("HEARTH_TEST_STEP"), var("HEARTH_TEST_FILE"), var("HEARTH_TEST_SERVER"), var("HEARTH_TEST_USER"), var("HEARTH_TEST_PASSWORD"))
        else {
            return;
        };
        if step == "leave" {
            let a = device(&server, &user, &password, "pc-a", 2).await;
            let e = a.sync.inner.session.e2ee().unwrap();
            e.init(true).await.unwrap();
            std::fs::write(file, e.encrypt_text("r", "hello from the desktop").unwrap()).unwrap();
            assert_eq!(a.sync.signed_in(&password, true).await.unwrap(), SignInRestore::Fresh);
        } else {
            let b = device(&server, &user, &password, "pc-b", 0).await;
            assert_eq!(b.sync.signed_in(&password, true).await.unwrap(), SignInRestore::Restored);
            assert_eq!(b.looks.lock()["theme"], 2, "Hearth Live Messenger for Android passed the desktop's part on");
            let e = b.sync.inner.session.e2ee().unwrap();
            assert_eq!(e.decrypt_text("r", &std::fs::read_to_string(file).unwrap()).as_deref(), Some("hello from the desktop"));
            let newest = b.sync.newest().await.unwrap().unwrap();
            assert!(b.sync.open(&newest, None).await.unwrap().content.contains_key("settings"), "and its own is there");
        }
    }
}
