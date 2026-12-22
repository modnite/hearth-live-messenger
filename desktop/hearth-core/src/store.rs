//! What this computer keeps between runs (port of SavedSignIn.cs, SavedSignIn.Linux.cs and the Windows app's
//! DpapiKeyStore):
//!
//! * [`data_dir`]: the per-user folder (`directories`, app name "Hearth Live Messenger"; `HLM_DATA_DIR`
//!   overrides it).
//! * [`Protector`]: seals small secrets (the remember-device token, the encryption private key, backup
//!   passwords) with AES-256-GCM under a random 32-byte per-user key. The key lives in the OS keyring (Windows
//!   Credential Manager, the Secret Service on Linux, the Keychain on macOS) and, when no keyring is available,
//!   in a `device.key` file readable only by the user (0600). A sealed blob is base64 of
//!   `nonce(12) | tag(16) | ciphertext`, associated data `HearthLiveMessenger.SignIn` — the Linux client's format.
//! * [`SavedSignIn`] / [`SignInStore`]: what the sign-in panel remembers. The password itself is never stored:
//!   "remember my password" is a single-use remember-device token that rotates at every sign-in.
//! * [`FileKeyStore`]: this device's end-to-end encryption identity (device id + sealed private key), one per
//!   server, in `e2ee.json`.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::backup::{b64, b64_decode};
use crate::e2ee::E2eeKeyStore;
use crate::error::{Error, Result};

pub const APP_NAME: &str = "Hearth Live Messenger";
const KEYRING_SERVICE: &str = "Hearth Live Messenger";
const KEYRING_USER: &str = "sign-in key";
const ASSOCIATED: &[u8] = b"HearthLiveMessenger.SignIn";

/// The per-user data folder (created if missing). `HLM_DATA_DIR` overrides it.
pub fn data_dir() -> PathBuf {
    let dir = match std::env::var_os("HLM_DATA_DIR").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => directories::ProjectDirs::from("", "", APP_NAME)
            .map(|p| p.data_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("hearth-live-messenger")),
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// The person's Downloads folder, which has a name in their language on Linux.
pub fn downloads_dir() -> Option<PathBuf> {
    directories::UserDirs::new()?.download_dir().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// `signin.json` in the data folder.
pub fn sign_in_file() -> PathBuf {
    data_dir().join("signin.json")
}

/// Make a file readable and writable by its owner only (no-op where there are no Unix modes).
pub fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Write a file through a temporary file and a rename, so a crash never leaves half a file. Owner-only.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = std::fs::File::create(&tmp)?;
        restrict(&tmp);
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// What the keyring said when asked for the key.
#[derive(Clone, Copy, PartialEq)]
enum Ring {
    Key([u8; 32]),
    /// It works, and holds no key of ours.
    Empty,
    /// There is no keyring, or it does not work.
    Missing,
    /// It is locked: the person closed its password question, or did not answer it.
    Locked,
}

/// How long the person has to answer the keyring's own password question.
const KEYRING_WAIT: Duration = Duration::from_secs(120);
/// An answer without a key holds this long, so one sign-in does not ask for the keyring's password several times.
const RING_KEEPS: Duration = Duration::from_secs(20);

/// Run a keyring call on its own thread: some backends block on their own async runtime, which must not happen
/// on a tokio worker, and a question nobody answers must not hold up the caller for ever.
fn keyring_call<T: Send + 'static>(f: impl FnOnce() -> std::result::Result<T, keyring::Error> + Send + 'static) -> std::result::Result<T, Ring> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(f()));
    match rx.recv_timeout(KEYRING_WAIT) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(ring_error(&e)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(Ring::Locked),
        Err(_) => Err(Ring::Missing),
    }
}

fn ring_error(e: &keyring::Error) -> Ring {
    match e {
        keyring::Error::NoEntry => Ring::Empty,
        // also "no result" (a Secret Service that has no keyring yet), which no unlocking helps
        keyring::Error::NoStorageAccess(why) if !why.to_string().contains("no result") => {
            log::info!("the keyring is locked ({why})");
            Ring::Locked
        }
        e => {
            log::info!("no keyring ({e})");
            Ring::Missing
        }
    }
}

/// Seals small secrets under the per-user key (see the module notes).
#[derive(Clone)]
pub struct Protector {
    dir: PathBuf,
    use_keyring: bool,
    ring: Arc<Mutex<Option<(Instant, Ring)>>>,
}

impl std::fmt::Debug for Protector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Protector").field("dir", &self.dir).field("use_keyring", &self.use_keyring).finish()
    }
}

impl Protector {
    /// The keyring first, then a 0600 `device.key` in `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Protector { dir: dir.into(), use_keyring: true, ring: Arc::new(Mutex::new(None)) }
    }

    /// Only the `device.key` file (tests, portable installs).
    pub fn file_only(dir: impl Into<PathBuf>) -> Self {
        Protector { dir: dir.into(), use_keyring: false, ring: Arc::new(Mutex::new(None)) }
    }

    /// The protector for the default data folder (shared, so the key is looked up once).
    pub fn default_for_user() -> Protector {
        static DEFAULT: OnceLock<Protector> = OnceLock::new();
        DEFAULT.get_or_init(|| Protector::new(data_dir())).clone()
    }

    fn key_file(&self) -> PathBuf {
        self.dir.join("device.key")
    }

    fn file_key(&self) -> Option<[u8; 32]> {
        <[u8; 32]>::try_from(std::fs::read(self.key_file()).ok()?.as_slice()).ok()
    }

    /// Asks the keyring for the key (once: a key found is kept).
    fn ring(&self) -> Ring {
        if !self.use_keyring {
            return Ring::Missing;
        }
        let mut held = self.ring.lock();
        match *held {
            Some((_, k @ Ring::Key(_))) => return k,
            Some((at, r)) if at.elapsed() < RING_KEEPS => return r,
            _ => {}
        }
        let r = match keyring_call(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.get_password()) {
            Ok(text) => b64_decode(&text).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok()).map_or(Ring::Empty, Ring::Key),
            Err(r) => r,
        };
        *held = Some((Instant::now(), r));
        r
    }

    /// The key is probably in a keyring that cannot be reached right now, so nothing sealed under it is lost.
    pub fn waiting(&self) -> bool {
        match self.ring() {
            Ring::Locked => true,
            Ring::Missing => self.use_keyring && self.file_key().is_none(),
            _ => false,
        }
    }

    /// The key new secrets are sealed under; made the first time.
    fn key(&self) -> Result<[u8; 32]> {
        let ring = self.ring();
        if let Ring::Key(k) = ring {
            return Ok(k);
        }
        if let Some(k) = self.file_key() {
            return Ok(k);
        }
        let fresh: [u8; 32] = crate::e2ee::primitives::random_bytes(32).try_into().expect("32 bytes");
        if ring == Ring::Empty {
            let text = b64(&fresh);
            let stored = keyring_call(move || keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.set_password(&text));
            if stored.is_ok() {
                // Read it back: some backends accept a write they cannot keep.
                let back = keyring_call(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.get_password());
                if back.ok().and_then(|t| b64_decode(&t)).as_deref() == Some(&fresh[..]) {
                    *self.ring.lock() = Some((Instant::now(), Ring::Key(fresh)));
                    return Ok(fresh);
                }
            }
        }
        log::info!("keeping the sign-in key in a private file");
        std::fs::create_dir_all(&self.dir)?;
        write_atomic(&self.key_file(), &fresh)?;
        Ok(fresh)
    }

    /// Seal a secret (base64 of nonce | tag | ciphertext).
    pub fn protect(&self, secret: &str) -> Result<String> {
        if secret.is_empty() {
            return Err(Error::InvalidArgument("nothing to protect".into()));
        }
        let key = self.key()?;
        let nonce = crate::e2ee::primitives::random_bytes(12);
        let sealed = Aes256Gcm::new(&key.into())
            .encrypt(Nonce::from_slice(&nonce), Payload { msg: secret.as_bytes(), aad: ASSOCIATED })
            .map_err(|_| Error::Crypto("could not protect the secret".into()))?;
        // aes-gcm appends the tag; the stored layout puts it before the ciphertext.
        let (cipher, tag) = sealed.split_at(sealed.len() - 16);
        let mut blob = Vec::with_capacity(28 + cipher.len());
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(tag);
        blob.extend_from_slice(cipher);
        Ok(b64(&blob))
    }

    /// Open a sealed secret. Fails for a damaged blob or one sealed under another user's key.
    pub fn unprotect(&self, protected: &str) -> Result<String> {
        let damaged = || Error::Crypto("The saved sign-in is damaged or belongs to another account.".into());
        let blob = b64_decode(protected).ok_or_else(damaged)?;
        if blob.len() < 28 {
            return Err(damaged());
        }
        let mut joined = blob[28..].to_vec();
        joined.extend_from_slice(&blob[12..28]);
        let open = |key: [u8; 32]| Aes256Gcm::new(&key.into()).decrypt(Nonce::from_slice(&blob[..12]), Payload { msg: &joined, aad: ASSOCIATED }).ok();
        // Both places can hold a key: the file's was made at a time without a keyring.
        let ring = self.ring();
        let plain = match ring {
            Ring::Key(k) => open(k),
            _ => None,
        }
        .or_else(|| self.file_key().and_then(open));
        match plain {
            Some(p) => String::from_utf8(p).map_err(|_| damaged()),
            None if ring == Ring::Locked => Err(Error::Crypto("Your keyring is locked. Unlock it and sign in again, or type your password.".into())),
            None if self.waiting() => Err(Error::Crypto("Your keyring is not running. Start it and sign in again, or type your password.".into())),
            None => Err(damaged()),
        }
    }
}

/// What the sign-in panel remembers between runs. Same shape and file format as the C# clients.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedSignIn {
    pub server_url: Option<String>,
    pub username: Option<String>,
    pub remember_username: bool,
    pub remember_password: bool,
    pub sign_in_automatically: bool,
    /// Public id of the remember-device token (not secret).
    pub device_id: Option<String>,
    /// The token sealed by a [`Protector`]. Never plain text.
    pub protected_token: Option<String>,
}

impl SavedSignIn {
    pub fn has_remembered_device(&self) -> bool {
        self.device_id.as_deref().map(|s| !s.is_empty()).unwrap_or(false) && self.protected_token.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
    }
}

/// Reads and writes [`SavedSignIn`].
pub struct SignInStore;

impl SignInStore {
    /// A missing, empty, corrupt or unreadable file just means "nothing remembered".
    pub fn load(path: &Path) -> SavedSignIn {
        match std::fs::read_to_string(path) {
            Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text).unwrap_or_default(),
            _ => SavedSignIn::default(),
        }
    }

    /// Indented JSON, written atomically, owner-only.
    pub fn save(path: &Path, state: &SavedSignIn) -> Result<()> {
        let text = serde_json::to_string_pretty(state)?;
        write_atomic(path, text.as_bytes())?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct KeyEntry {
    device_id: Option<String>,
    secret: Option<String>,
}

/// This device's end-to-end encryption identity for one server: a device id and the private key, sealed by a
/// [`Protector`], in `e2ee.json` (keyed by the lower-cased server address without a trailing slash).
pub struct FileKeyStore {
    path: PathBuf,
    key: String,
    protector: Protector,
    entry: Mutex<KeyEntry>,
}

static FILE_GATE: Mutex<()> = parking_lot::const_mutex(());

impl FileKeyStore {
    /// The store for `server_url` in `dir` (normally [`data_dir`]). Makes the device id the first time.
    pub fn open(dir: &Path, server_url: &str, protector: Protector) -> Result<FileKeyStore> {
        let path = dir.join("e2ee.json");
        let key = server_url.trim().trim_end_matches('/').to_lowercase();
        let _g = FILE_GATE.lock();
        let mut all = Self::read_all(&path);
        let entry = match all.get(&key) {
            Some(e) if e.device_id.as_deref().map(|d| !d.is_empty()).unwrap_or(false) => e.clone(),
            _ => {
                let e = KeyEntry { device_id: Some(format!("pc-{}", crate::backup::hex(&crate::e2ee::primitives::random_bytes(8)))), secret: None };
                all.insert(key.clone(), e.clone());
                Self::write_all(&path, &all)?;
                e
            }
        };
        Ok(FileKeyStore { path, key, protector, entry: Mutex::new(entry) })
    }

    fn read_all(path: &Path) -> HashMap<String, KeyEntry> {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn write_all(path: &Path, all: &HashMap<String, KeyEntry>) -> Result<()> {
        write_atomic(path, serde_json::to_string_pretty(all)?.as_bytes())?;
        Ok(())
    }
}

impl E2eeKeyStore for FileKeyStore {
    fn device_id(&self) -> String {
        self.entry.lock().device_id.clone().unwrap_or_default()
    }

    fn secret(&self) -> Option<String> {
        let sealed = self.entry.lock().secret.clone()?;
        self.protector.unprotect(&sealed).ok()
    }

    fn locked(&self) -> bool {
        let sealed = self.entry.lock().secret.clone();
        sealed.is_some_and(|s| self.protector.unprotect(&s).is_err()) && self.protector.waiting()
    }

    fn set_secret(&self, secret: Option<&str>) {
        let sealed = match secret.filter(|s| !s.is_empty()) {
            Some(s) => match self.protector.protect(s) {
                Ok(p) => Some(p),
                Err(e) => {
                    log::error!("could not protect the encryption key: {e}");
                    return;
                }
            },
            None => None,
        };
        let entry = {
            let mut e = self.entry.lock();
            e.secret = sealed;
            e.clone()
        };
        let _g = FILE_GATE.lock();
        let mut all = Self::read_all(&self.path);
        all.insert(self.key.clone(), entry);
        if let Err(e) = Self::write_all(&self.path, &all) {
            log::error!("could not save the encryption key: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn load_missing_file_returns_empty_state() {
        let d = dir();
        let state = SignInStore::load(&d.path().join("signin.json"));
        assert!(state.username.is_none());
        assert!(!state.has_remembered_device());
        assert!(!state.sign_in_automatically);
    }

    fn with_ring(d: &Path, r: Ring) -> Protector {
        // an answer from the future is never asked again
        Protector { dir: d.into(), use_keyring: true, ring: Arc::new(Mutex::new(Some((Instant::now() + Duration::from_secs(3600), r)))) }
    }

    #[test]
    fn a_locked_keyring_loses_nothing() {
        let d = dir();
        let k = [7u8; 32];
        let open = with_ring(d.path(), Ring::Key(k));
        let token = open.protect("token").unwrap();
        let store = FileKeyStore::open(d.path(), "https://a", open.clone()).unwrap();
        store.set_secret(Some("c2VjcmV0"));
        for r in [Ring::Locked, Ring::Missing] {
            let shut = with_ring(d.path(), r);
            assert!(shut.unprotect(&token).is_err());
            assert!(shut.waiting());
            assert!(!d.path().join("device.key").exists(), "reading never makes a new key");
            let store = FileKeyStore::open(d.path(), "https://a", shut).unwrap();
            assert!(store.secret().is_none() && store.locked());
        }
        // Signing in with the password while it is locked uses a key file; later both keys work.
        let second = with_ring(d.path(), Ring::Locked).protect("second").unwrap();
        assert_eq!(open.unprotect(&second).unwrap(), "second");
        assert_eq!(open.unprotect(&token).unwrap(), "token");
        assert_eq!(with_ring(d.path(), Ring::Locked).unprotect(&second).unwrap(), "second");
        assert!(!with_ring(d.path(), Ring::Empty).waiting());
    }

    #[test]
    fn save_then_load_round_trips_every_field() {
        let d = dir();
        let p = Protector::file_only(d.path());
        let path = d.path().join("signin.json");
        let original = SavedSignIn {
            server_url: Some("https://hearth.example".into()),
            username: Some("alice".into()),
            remember_username: true,
            remember_password: true,
            sign_in_automatically: true,
            device_id: Some("dev_1".into()),
            protected_token: Some(p.protect("secret-token").unwrap()),
        };
        SignInStore::save(&path, &original).unwrap();
        let loaded = SignInStore::load(&path);
        assert_eq!(loaded, original);
        assert!(loaded.has_remembered_device());
        assert_eq!(p.unprotect(loaded.protected_token.as_deref().unwrap()).unwrap(), "secret-token");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"signInAutomatically\": true"), "{text}");
    }

    #[test]
    fn save_leaves_no_temporary_file() {
        let d = dir();
        let path = d.path().join("signin.json");
        SignInStore::save(&path, &SavedSignIn { username: Some("alice".into()), ..Default::default() }).unwrap();
        SignInStore::save(&path, &SavedSignIn { username: Some("bob".into()), ..Default::default() }).unwrap();
        assert!(!d.path().join("signin.json.tmp").exists());
        assert_eq!(SignInStore::load(&path).username.as_deref(), Some("bob"));
    }

    #[test]
    fn corrupt_file_loads_as_empty_state() {
        let d = dir();
        let path = d.path().join("signin.json");
        std::fs::write(&path, "{ this is not json").unwrap();
        let state = SignInStore::load(&path);
        assert!(state.username.is_none());
        assert!(!state.has_remembered_device());
    }

    #[test]
    fn protected_secret_is_not_plaintext_on_disk() {
        let d = dir();
        let p = Protector::file_only(d.path());
        let path = d.path().join("signin.json");
        let state = SavedSignIn {
            username: Some("alice".into()),
            device_id: Some("dev_1".into()),
            protected_token: Some(p.protect("super-secret-token").unwrap()),
            ..Default::default()
        };
        SignInStore::save(&path, &state).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("super-secret-token"), "the token must never be stored in the clear");
        assert!(text.contains("alice"));
    }

    #[test]
    fn unprotect_rejects_a_tampered_blob_and_another_users_key() {
        let d = dir();
        let p = Protector::file_only(d.path());
        let blob = p.protect("super-secret-token").unwrap();
        let mut bytes = b64_decode(&blob).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x5A;
        assert!(p.unprotect(&b64(&bytes)).is_err());
        let other = dir();
        assert!(Protector::file_only(other.path()).unprotect(&blob).is_err());
        assert!(p.unprotect("short").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_key_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        let p = Protector::file_only(d.path());
        p.protect("x").unwrap();
        let mode = std::fs::metadata(d.path().join("device.key")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(std::fs::read(d.path().join("device.key")).unwrap().len(), 32);
        // A second protector over the same folder reads the same key.
        let again = Protector::file_only(d.path());
        assert_eq!(again.unprotect(&p.protect("y").unwrap()).unwrap(), "y");
    }

    #[test]
    fn the_encryption_identity_is_kept_per_server() {
        let d = dir();
        let p = Protector::file_only(d.path());
        let a = FileKeyStore::open(d.path(), "https://Hearth.example/", p.clone()).unwrap();
        assert!(a.device_id().starts_with("pc-"));
        assert_eq!(a.device_id().len(), 19);
        assert!(a.secret().is_none());
        a.set_secret(Some("c2VjcmV0"));
        let again = FileKeyStore::open(d.path(), "https://hearth.example", p.clone()).unwrap();
        assert_eq!(again.device_id(), a.device_id());
        assert_eq!(again.secret().as_deref(), Some("c2VjcmV0"));
        assert!(!std::fs::read_to_string(d.path().join("e2ee.json")).unwrap().contains("c2VjcmV0"));
        let other = FileKeyStore::open(d.path(), "https://other.example", p).unwrap();
        assert_ne!(other.device_id(), a.device_id());
    }
}
