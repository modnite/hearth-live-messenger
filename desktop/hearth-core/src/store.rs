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

/// Run a keyring call on its own thread: some backends block on their own async runtime, which must not happen
/// on a tokio worker.
fn keyring_call<T: Send + 'static>(f: impl FnOnce() -> std::result::Result<T, keyring::Error> + Send + 'static) -> std::result::Result<T, KeyringError> {
    match std::thread::spawn(f).join() {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(keyring::Error::NoEntry)) => Err(KeyringError::NoEntry),
        Ok(Err(e)) => Err(KeyringError::Unavailable(e.to_string())),
        Err(_) => Err(KeyringError::Unavailable("the keyring crashed".into())),
    }
}

#[derive(Debug)]
enum KeyringError {
    /// The keyring answered: it holds no key.
    NoEntry,
    Unavailable(String),
}

/// Seals small secrets under the per-user key (see the module notes).
#[derive(Clone)]
pub struct Protector {
    dir: PathBuf,
    use_keyring: bool,
    key: Arc<OnceLock<[u8; 32]>>,
}

impl std::fmt::Debug for Protector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Protector").field("dir", &self.dir).field("use_keyring", &self.use_keyring).finish()
    }
}

impl Protector {
    /// The keyring first, then a 0600 `device.key` in `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Protector { dir: dir.into(), use_keyring: true, key: Arc::new(OnceLock::new()) }
    }

    /// Only the `device.key` file (tests, portable installs).
    pub fn file_only(dir: impl Into<PathBuf>) -> Self {
        Protector { dir: dir.into(), use_keyring: false, key: Arc::new(OnceLock::new()) }
    }

    /// The protector for the default data folder (shared, so the key is looked up once).
    pub fn default_for_user() -> Protector {
        static DEFAULT: OnceLock<Protector> = OnceLock::new();
        DEFAULT.get_or_init(|| Protector::new(data_dir())).clone()
    }

    fn key_file(&self) -> PathBuf {
        self.dir.join("device.key")
    }

    fn key(&self) -> Result<[u8; 32]> {
        if let Some(k) = self.key.get() {
            return Ok(*k);
        }
        let k = self.load_or_create_key()?;
        Ok(*self.key.get_or_init(|| k))
    }

    /// Whether the saved sign-in or an encryption key in this folder was sealed before.
    fn holds_sealed_secrets(&self) -> bool {
        SignInStore::load(&self.dir.join("signin.json")).protected_token.is_some_and(|t| !t.is_empty())
            || FileKeyStore::read_all(&self.dir.join("e2ee.json")).values().any(|e| e.secret.as_deref().is_some_and(|s| !s.is_empty()))
    }

    fn load_or_create_key(&self) -> Result<[u8; 32]> {
        if self.use_keyring {
            let got = keyring_call(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.get_password());
            if let Ok(text) = &got {
                if let Some(k) = b64_decode(text).and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok()) {
                    return Ok(k);
                }
            }
            // A keyring that is locked or not running yet also fails to answer. When something here is sealed and no
            // key file exists, the key is in that keyring; a new one would throw away the sign-in and the private key.
            if let Err(KeyringError::Unavailable(e)) = got {
                if !self.key_file().exists() && self.holds_sealed_secrets() {
                    return Err(Error::KeyStore(e));
                }
            }
        }
        if let Ok(existing) = std::fs::read(self.key_file()) {
            if let Ok(k) = <[u8; 32]>::try_from(existing.as_slice()) {
                return Ok(k);
            }
        }
        let fresh: [u8; 32] = crate::e2ee::primitives::random_bytes(32).try_into().expect("32 bytes");
        if self.use_keyring {
            let text = b64(&fresh);
            let stored = keyring_call(move || keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.set_password(&text));
            if stored.is_ok() {
                // Read it back: some backends accept a write they cannot keep.
                let back = keyring_call(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.get_password());
                if back.ok().and_then(|t| b64_decode(&t)).as_deref() == Some(&fresh[..]) {
                    return Ok(fresh);
                }
            } else if let Err(e) = stored {
                log::info!("no keyring ({e:?}); keeping the sign-in key in a private file");
            }
        }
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
        let key = self.key()?;
        let mut joined = blob[28..].to_vec();
        joined.extend_from_slice(&blob[12..28]);
        let plain = Aes256Gcm::new(&key.into())
            .decrypt(Nonce::from_slice(&blob[..12]), Payload { msg: &joined, aad: ASSOCIATED })
            .map_err(|_| damaged())?;
        String::from_utf8(plain).map_err(|_| damaged())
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

    fn secret(&self) -> Result<Option<String>> {
        let Some(sealed) = self.entry.lock().secret.clone() else { return Ok(None) };
        match self.protector.unprotect(&sealed) {
            Ok(s) => Ok(Some(s)),
            Err(e @ Error::KeyStore(_)) => Err(e),
            Err(e) => {
                // sealed with a key that is gone for good
                log::error!("the saved encryption key can not be opened any more: {e}");
                Ok(None)
            }
        }
    }

    fn set_secret(&self, secret: Option<&str>) -> Result<()> {
        let sealed = match secret.filter(|s| !s.is_empty()) {
            Some(s) => Some(self.protector.protect(s)?),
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
        Self::write_all(&self.path, &all)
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
        assert!(a.secret().unwrap().is_none());
        a.set_secret(Some("c2VjcmV0")).unwrap();
        let again = FileKeyStore::open(d.path(), "https://hearth.example", p.clone()).unwrap();
        assert_eq!(again.device_id(), a.device_id());
        assert_eq!(again.secret().unwrap().as_deref(), Some("c2VjcmV0"));
        assert!(!std::fs::read_to_string(d.path().join("e2ee.json")).unwrap().contains("c2VjcmV0"));
        let other = FileKeyStore::open(d.path(), "https://other.example", p).unwrap();
        assert_ne!(other.device_id(), a.device_id());
    }

    #[test]
    fn a_keyring_that_does_not_answer_never_replaces_the_key() {
        // only where there is no keyring at all, such as a build machine
        if !matches!(keyring_call(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)?.get_password()), Err(KeyringError::Unavailable(_))) {
            return;
        }
        let d = dir();
        // the first run without a keyring keeps the key in a file
        let sealed = Protector::new(d.path()).protect("token").unwrap();
        assert_eq!(Protector::new(d.path()).unprotect(&sealed).unwrap(), "token");
        // something sealed and no file: the key is in the keyring
        std::fs::remove_file(d.path().join("device.key")).unwrap();
        let state = SavedSignIn { device_id: Some("d".into()), protected_token: Some(sealed.clone()), ..Default::default() };
        SignInStore::save(&d.path().join("signin.json"), &state).unwrap();
        let p = Protector::new(d.path());
        assert!(matches!(p.unprotect(&sealed), Err(Error::KeyStore(_))));
        assert!(matches!(p.protect("new"), Err(Error::KeyStore(_))));
        assert!(!d.path().join("device.key").exists());
        // the private key is not replaced either
        let mut all = HashMap::new();
        all.insert("https://h".to_string(), KeyEntry { device_id: Some("pc-1".into()), secret: Some(sealed) });
        FileKeyStore::write_all(&d.path().join("e2ee.json"), &all).unwrap();
        let store = FileKeyStore::open(d.path(), "https://h", p).unwrap();
        assert!(store.secret().is_err());
    }
}
