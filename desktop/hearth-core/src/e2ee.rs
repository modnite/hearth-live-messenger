//! Hearth's end-to-end encryption, version 2 (port of E2ee.cs), byte for byte the scheme Hearth Live Messenger for Android, the web app and
//! the Android client use:
//!
//! * every device has its own X25519 key (the private key is 32 random bytes, kept base64 by an [`E2eeKeyStore`]);
//! * one random 32-byte *group key* per account is handed to each device wrapped to that device's public key:
//!   an ephemeral X25519 key agrees a secret with the device key, `HKDF(shared, "hearth:wrap")` seals the group
//!   key with XChaCha20-Poly1305 (`{ eph, n, ct }`, all standard base64 with padding);
//! * the group key's id is the hex of the first 6 bytes of its SHA-256;
//! * per-room keys are `HKDF(group, "hearth:<purpose>:<roomId>")` with purpose `chat`, `file` or `media`;
//! * HKDF is RFC 5869 with SHA-256, salt `"hearth-e2ee-v1"`, one 32-byte block;
//! * a message body is `enc:v2:<keyId>:<b64 nonce24>:<b64 ciphertext||tag>`;
//! * a file is sealed whole; its envelope is base64 of the JSON `{"v":2,"kid":..,"n":..,"mime":..}` (mime left
//!   out when unknown), sent beside the upload;
//! * XChaCha20-Poly1305 is the libsodium/Tink construction (HChaCha20 subkey, 12-byte nonce = 4 zero bytes +
//!   the last 8 nonce bytes), ciphertext followed by the 16-byte tag, no associated data.
//!
//! The server only ever sees ciphertext and public keys.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use hkdf::Hkdf;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;

use crate::error::{Error, Result};
use crate::models::{DeviceRegistration, E2eeDevice, WrapDto};

/// The few primitives the scheme needs: X25519, HChaCha20 and XChaCha20-Poly1305.
pub mod primitives {
    use super::*;

    pub fn random_bytes(count: usize) -> Vec<u8> {
        let mut b = vec![0u8; count];
        getrandom::getrandom(&mut b).expect("the operating system's random source failed");
        b
    }

    fn arr32(b: &[u8], what: &str) -> Result<[u8; 32]> {
        b.try_into().map_err(|_| Error::Crypto(format!("{what} must be 32 bytes")))
    }

    /// The X25519 public key of a private key (the scalar is clamped, as BouncyCastle and libsodium do).
    pub fn public_from_private(secret: &[u8]) -> Result<[u8; 32]> {
        let s = x25519_dalek::StaticSecret::from(arr32(secret, "an X25519 private key")?);
        Ok(*x25519_dalek::PublicKey::from(&s).as_bytes())
    }

    /// X25519 agreement. An all-zero result (a low-order public key) is refused, as BouncyCastle does.
    pub fn shared_secret(secret: &[u8], other_public: &[u8]) -> Result<[u8; 32]> {
        let s = x25519_dalek::StaticSecret::from(arr32(secret, "an X25519 private key")?);
        let p = x25519_dalek::PublicKey::from(arr32(other_public, "an X25519 public key")?);
        let shared = s.diffie_hellman(&p);
        if !shared.was_contributory() {
            return Err(Error::Crypto("The public key is not a valid X25519 key.".into()));
        }
        Ok(*shared.as_bytes())
    }

    /// HChaCha20: the 32-byte subkey made from a key and the first 16 bytes of an extended nonce.
    pub fn hchacha20(key: &[u8], nonce16: &[u8]) -> Result<[u8; 32]> {
        let key = arr32(key, "a ChaCha20 key")?;
        let nonce: [u8; 16] = nonce16.try_into().map_err(|_| Error::Crypto("an HChaCha20 input must be 16 bytes".into()))?;
        let out = chacha20::hchacha::<chacha20::cipher::consts::U10>(&key.into(), &nonce.into());
        Ok(out.into())
    }

    fn cipher(key: &[u8], nonce24: &[u8]) -> Result<(XChaCha20Poly1305, chacha20poly1305::XNonce)> {
        let key = arr32(key, "an XChaCha20-Poly1305 key")?;
        if nonce24.len() != 24 {
            return Err(Error::Crypto("an XChaCha20-Poly1305 nonce must be 24 bytes".into()));
        }
        Ok((XChaCha20Poly1305::new(&key.into()), *chacha20poly1305::XNonce::from_slice(nonce24)))
    }

    /// Ciphertext followed by the 16-byte tag, as libsodium and Tink return it.
    pub fn xchacha20poly1305_encrypt(key: &[u8], nonce24: &[u8], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let (c, n) = cipher(key, nonce24)?;
        c.encrypt(&n, Payload { msg: plaintext, aad }).map_err(|_| Error::Crypto("encryption failed".into()))
    }

    /// Opens ciphertext||tag. A changed byte anywhere is refused.
    pub fn xchacha20poly1305_decrypt(key: &[u8], nonce24: &[u8], ciphertext_and_tag: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let (c, n) = cipher(key, nonce24)?;
        c.decrypt(&n, Payload { msg: ciphertext_and_tag, aad })
            .map_err(|_| Error::Crypto("The sealed data does not open: wrong key, or it was changed.".into()))
    }
}

use primitives::*;

/// What this device knows about encryption: no word yet, nobody has set it up, waiting to be let in, or holding
/// the group key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum E2eeStatus {
    #[default]
    Unknown,
    None,
    Waiting,
    Ready,
}

/// The server calls end-to-end encryption needs. [`crate::api::ApiClient`] implements it; tests use a fake.
pub trait E2eeApi: Send + Sync {
    fn e2ee_register_device(&self, device_id: &str, public_key: &str) -> impl Future<Output = Result<DeviceRegistration>> + Send;
    fn get_e2ee_devices(&self) -> impl Future<Output = Result<Vec<E2eeDevice>>> + Send;
    fn e2ee_wrap(&self, sender_device: &str, recipient_device: &str, key_id: &str, wrapped: &WrapDto) -> impl Future<Output = Result<()>> + Send;
    /// The wraps of one of this person's own devices (the server refuses anyone else's).
    fn e2ee_wraps_of(&self, device_id: &str) -> impl Future<Output = Result<Vec<WrapDto>>> + Send;
}

/// Where this device keeps its private key (base64) and its own device id. Platform code decides how it is
/// protected on disk; [`crate::store::FileKeyStore`] is the desktop one.
pub trait E2eeKeyStore: Send + Sync {
    fn device_id(&self) -> String;
    fn secret(&self) -> Option<String>;
    fn set_secret(&self, secret: Option<&str>);
    /// There is a saved key that cannot be read right now, so `secret` being `None` does not mean "make one".
    fn locked(&self) -> bool {
        false
    }
}

/// A key store held in memory only (tests, or a session that must not touch the disk).
#[derive(Debug, Default)]
pub struct MemoryKeyStore {
    device_id: String,
    secret: Mutex<Option<String>>,
}

impl MemoryKeyStore {
    pub fn new(device_id: impl Into<String>) -> Self {
        MemoryKeyStore { device_id: device_id.into(), secret: Mutex::new(None) }
    }
}

impl E2eeKeyStore for MemoryKeyStore {
    fn device_id(&self) -> String {
        self.device_id.clone()
    }
    fn secret(&self) -> Option<String> {
        self.secret.lock().clone()
    }
    fn set_secret(&self, secret: Option<&str>) {
        *self.secret.lock() = secret.map(str::to_string);
    }
}

const SALT: &[u8] = b"hearth-e2ee-v1";
const PREFIX: &str = "enc:v2:";
const WRAP_INFO: &str = "hearth:wrap";

#[derive(Default)]
struct Keys {
    keys: HashMap<String, [u8; 32]>,
    latest: Option<String>,
    status: E2eeStatus,
}

#[derive(Serialize, Deserialize)]
struct FileEnvelope {
    v: i64,
    kid: Option<String>,
    n: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    mime: Option<String>,
}

/// One device's end-to-end encryption state. Cheap to share behind an `Arc`.
pub struct E2ee<A: E2eeApi> {
    api: A,
    store: Arc<dyn E2eeKeyStore>,
    state: Mutex<Keys>,
    init_gate: tokio::sync::Mutex<()>,
    changed: broadcast::Sender<()>,
}

pub(crate) fn b64(b: &[u8]) -> String {
    B64.encode(b)
}

pub(crate) fn unb64(s: &str) -> Result<Vec<u8>> {
    B64.decode(s.trim()).map_err(|_| Error::Crypto("not valid base64".into()))
}

/// RFC 5869 HKDF with SHA-256, the salt fixed by the scheme, and a 32-byte result (a single block).
pub fn hkdf(ikm: &[u8], info: &str) -> [u8; 32] {
    let h = Hkdf::<Sha256>::new(Some(SALT), ikm);
    let mut out = [0u8; 32];
    h.expand(info.as_bytes(), &mut out).expect("32 bytes is a valid HKDF-SHA256 length");
    out
}

/// The id of a group key: hex of the first 6 bytes of its SHA-256.
pub fn key_id_of(group: &[u8]) -> String {
    let hash = Sha256::digest(group);
    hash[..6].iter().map(|b| format!("{b:02x}")).collect()
}

fn seal(key: &[u8], plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let nonce = random_bytes(24);
    let ct = xchacha20poly1305_encrypt(key, &nonce, plaintext, &[])?;
    Ok((nonce, ct))
}

fn open(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
    xchacha20poly1305_decrypt(key, nonce, ciphertext, &[])
}

/// Wrap a group key to a device's public key (a fresh ephemeral key each time).
pub fn wrap(recipient_public: &[u8], group: &[u8]) -> Result<WrapDto> {
    wrap_for(recipient_public, group, WRAP_INFO)
}

/// As [`wrap`], for another use: `info` keeps the uses apart, so a wrap made for one never opens as another.
pub(crate) fn wrap_for(recipient_public: &[u8], group: &[u8], info: &str) -> Result<WrapDto> {
    let eph = random_bytes(32);
    let shared = shared_secret(&eph, recipient_public)?;
    let (nonce, ct) = seal(&hkdf(&shared, info), group)?;
    Ok(WrapDto {
        sender_device: None,
        key_id: None,
        eph: Some(b64(&public_from_private(&eph)?)),
        n: Some(b64(&nonce)),
        ct: Some(b64(&ct)),
    })
}

/// Open a wrap with this device's private key; `None` when it is not for this key or damaged.
pub fn unwrap(secret: &[u8], w: &WrapDto) -> Option<Vec<u8>> {
    unwrap_for(secret, w, WRAP_INFO)
}

pub(crate) fn unwrap_for(secret: &[u8], w: &WrapDto, info: &str) -> Option<Vec<u8>> {
    let shared = shared_secret(secret, &unb64(w.eph.as_deref()?).ok()?).ok()?;
    open(&hkdf(&shared, info), &unb64(w.n.as_deref()?).ok()?, &unb64(w.ct.as_deref()?).ok()?).ok()
}

impl<A: E2eeApi> E2ee<A> {
    pub fn new(api: A, store: Arc<dyn E2eeKeyStore>) -> Self {
        let (changed, _) = broadcast::channel(16);
        E2ee { api, store, state: Mutex::new(Keys::default()), init_gate: tokio::sync::Mutex::new(()), changed }
    }

    pub fn api(&self) -> &A {
        &self.api
    }

    pub fn device_id(&self) -> String {
        self.store.device_id()
    }

    pub fn status(&self) -> E2eeStatus {
        self.state.lock().status
    }

    /// Fires whenever keys change, so views that show message text can redraw.
    pub fn subscribe_changed(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn ready(&self) -> bool {
        self.state.lock().latest.is_some()
    }

    pub fn latest_key_id(&self) -> Option<String> {
        self.state.lock().latest.clone()
    }

    pub(crate) fn secret(&self) -> Result<Vec<u8>> {
        if let Some(saved) = self.store.secret().filter(|s| !s.is_empty()) {
            return unb64(&saved);
        }
        if self.store.locked() {
            return Err(Error::Crypto("Your keyring is locked, so encrypted messages can't be opened.".into()));
        }
        let fresh = random_bytes(32);
        self.store.set_secret(Some(&b64(&fresh)));
        Ok(fresh)
    }

    pub(crate) fn public_key(&self) -> Result<[u8; 32]> {
        public_from_private(&self.secret()?)
    }

    /// Tell the server about this device and learn which group keys it can open. Safe to call often.
    /// With `create_if_missing` the first device of an account makes the group key.
    pub async fn init(&self, create_if_missing: bool) -> Result<()> {
        let _gate = self.init_gate.lock().await;
        let device = self.store.device_id();
        let reg = self.api.e2ee_register_device(&device, &b64(&self.public_key()?)).await?;
        let secret = self.secret()?;
        let mut added = false;
        {
            let mut st = self.state.lock();
            for w in reg.wraps.iter().flatten() {
                let Some(key) = unwrap(&secret, w) else { continue };
                let Ok(key) = <[u8; 32]>::try_from(key.as_slice()) else { continue };
                let kid = w.key_id.clone().unwrap_or_default();
                st.keys.insert(kid.clone(), key);
                st.latest = Some(kid);
                added = true;
            }
        }
        let has_group_key = reg.has_group_key;
        // A device whose private key came out of an older backup: the server keeps its keys under the id of the device that made the
        // backup, so they are read from there and handed to this one.
        if !added && has_group_key {
            let found = self.keys_behind(&secret).await;
            added = self.keep(found).await > 0;
        }
        if !added && create_if_missing && !has_group_key {
            let group: [u8; 32] = random_bytes(32).try_into().unwrap();
            let kid = key_id_of(&group);
            let w = wrap(&self.public_key()?, &group)?;
            self.api.e2ee_wrap(&device, &device, &kid, &w).await?;
            let mut st = self.state.lock();
            st.keys.insert(kid.clone(), group);
            st.latest = Some(kid);
        }
        let have = {
            let mut st = self.state.lock();
            st.status = if !st.keys.is_empty() {
                E2eeStatus::Ready
            } else if has_group_key {
                E2eeStatus::Waiting
            } else {
                E2eeStatus::None
            };
            !st.keys.is_empty()
        };
        if have {
            self.approve_others().await;
        }
        let _ = self.changed.send(());
        Ok(())
    }

    /// The group keys the server holds for whichever of this person's devices has (or had) the private key `secret`.
    async fn keys_behind(&self, secret: &[u8]) -> Vec<(String, [u8; 32])> {
        let Ok(public) = public_from_private(secret) else { return Vec::new() };
        let Ok(devices) = self.api.get_e2ee_devices().await else { return Vec::new() };
        let mut found = Vec::new();
        for d in devices {
            let same = d.public_key.as_deref().and_then(|p| unb64(p).ok()).map(|p| p == public).unwrap_or(false);
            let Some(id) = d.id.filter(|_| same) else { continue };
            for w in self.api.e2ee_wraps_of(&id).await.unwrap_or_default() {
                let Some(key) = unwrap(secret, &w).and_then(|k| <[u8; 32]>::try_from(k.as_slice()).ok()) else { continue };
                found.push((w.key_id.clone().unwrap_or_default(), key));
            }
        }
        found
    }

    /// Take these group keys and have the server keep them for this device too, so they are still here after a restart.
    /// Returns how many were taken.
    async fn keep(&self, found: Vec<(String, [u8; 32])>) -> usize {
        let device = self.store.device_id();
        let Ok(public) = self.public_key() else { return 0 };
        let mut taken = 0;
        for (kid, group) in found {
            // The id is made from the key, so a damaged or mislabelled one is noticed.
            if key_id_of(&group) != kid || self.state.lock().keys.contains_key(&kid) {
                continue;
            }
            let Ok(w) = wrap(&public, &group) else { continue };
            if self.api.e2ee_wrap(&device, &device, &kid, &w).await.is_err() {
                continue;
            }
            let mut st = self.state.lock();
            st.keys.insert(kid.clone(), group);
            if st.latest.is_none() {
                st.latest = Some(kid);
            }
            taken += 1;
        }
        taken
    }

    /// The group keys this device holds, for a backup: key id to base64.
    pub fn export_keys(&self) -> std::collections::BTreeMap<String, String> {
        self.state.lock().keys.iter().map(|(k, v)| (k.clone(), b64(v))).collect()
    }

    /// Open the encrypted chats with what a backup holds: its group keys, and for older backups the private key of the device that made
    /// it. This device keeps its own private key: taking over the other one's would leave it unable to read what the server holds for it.
    pub async fn restore(&self, secret: Option<&str>, keys: &std::collections::BTreeMap<String, String>) -> Result<()> {
        // Registers this device first, so the server knows who the keys are for.
        self.init(false).await?;
        let _gate = self.init_gate.lock().await;
        let mut found: Vec<(String, [u8; 32])> =
            keys.iter().filter_map(|(k, v)| Some((k.clone(), <[u8; 32]>::try_from(unb64(v).ok()?.as_slice()).ok()?))).collect();
        if let Some(secret) = secret.filter(|s| !s.is_empty()).and_then(|s| unb64(s).ok()) {
            found.extend(self.keys_behind(&secret).await);
        }
        if self.keep(found).await > 0 {
            self.state.lock().status = E2eeStatus::Ready;
            self.approve_others().await;
            let _ = self.changed.send(());
        }
        Ok(())
    }

    /// Lets in the devices that came since the last look, when this one has the key. The same devices as [`E2ee::init`] lets in.
    pub async fn let_others_in(&self) {
        let _gate = self.init_gate.lock().await;
        self.approve_others().await;
    }

    /// Hand the key to any of this person's other devices that does not have it yet (a new device being let in).
    async fn approve_others(&self) {
        let (latest, group) = {
            let st = self.state.lock();
            let Some(latest) = st.latest.clone() else { return };
            let Some(group) = st.keys.get(&latest).copied() else { return };
            (latest, group)
        };
        let me = self.store.device_id();
        let Ok(devices) = self.api.get_e2ee_devices().await else { return };
        for d in devices {
            if d.key_ids.as_ref().map(|k| k.contains(&latest)).unwrap_or(false) {
                continue;
            }
            let Some(id) = d.id.as_deref() else { continue };
            let Some(public) = d.public_key.as_deref().and_then(|p| unb64(p).ok()) else { continue };
            let Ok(w) = wrap(&public, &group) else { continue };
            // Another device can be let in on the next call.
            if self.api.e2ee_wrap(&me, id, &latest, &w).await.is_err() {
                return;
            }
        }
    }

    fn room_key(&self, key_id: Option<&str>, room_id: &str, purpose: &str) -> Option<[u8; 32]> {
        let st = self.state.lock();
        let kid = key_id.map(str::to_string).or_else(|| st.latest.clone()).unwrap_or_default();
        let group = st.keys.get(&kid)?;
        Some(hkdf(group, &format!("hearth:{purpose}:{room_id}")))
    }

    /// Whether a body is in the version 2 encrypted format.
    pub fn is_encrypted(body: Option<&str>) -> bool {
        body.map(|b| b.starts_with(PREFIX)).unwrap_or(false)
    }

    /// The words of a message, or `None` when this device cannot read them (no key yet, or an older format).
    pub fn decrypt_text(&self, room_id: &str, body: &str) -> Option<String> {
        if !Self::is_encrypted(Some(body)) {
            return None;
        }
        let parts: Vec<&str> = body.split(':').collect();
        if parts.len() != 5 {
            return None;
        }
        let key = self.room_key(Some(parts[2]), room_id, "chat")?;
        let plain = open(&key, &unb64(parts[3]).ok()?, &unb64(parts[4]).ok()?).ok()?;
        String::from_utf8(plain).ok()
    }

    /// Seal a message body for a room. Fails when this device has no key yet.
    pub fn encrypt_text(&self, room_id: &str, text: &str) -> Result<String> {
        let latest = self.latest_key_id().ok_or_else(not_ready)?;
        let key = self.room_key(Some(&latest), room_id, "chat").ok_or_else(not_ready)?;
        let (nonce, ct) = seal(&key, text.as_bytes())?;
        Ok(format!("{PREFIX}{latest}:{}:{}", b64(&nonce), b64(&ct)))
    }

    /// Seal a file. Returns `(ciphertext, envelope)`: the envelope (base64 of JSON) is sent beside the upload.
    pub fn seal_file(&self, room_id: &str, data: &[u8], mime: Option<&str>) -> Result<(Vec<u8>, String)> {
        let latest = self.latest_key_id().ok_or_else(not_ready)?;
        let key = self.room_key(Some(&latest), room_id, "file").ok_or_else(not_ready)?;
        let (nonce, ct) = seal(&key, data)?;
        let env = FileEnvelope { v: 2, kid: Some(latest), n: Some(b64(&nonce)), mime: mime.map(str::to_string) };
        let json = serde_json::to_string(&env)?;
        Ok((ct, b64(json.as_bytes())))
    }

    /// Open a sealed file with its envelope; `None` when there is no key for it or it does not open.
    pub fn open_file(&self, room_id: &str, envelope: &str, data: &[u8]) -> Option<Vec<u8>> {
        let env = parse_envelope(envelope)?;
        let key = self.room_key(env.kid.as_deref(), room_id, "file")?;
        open(&key, &unb64(env.n.as_deref()?).ok()?, data).ok()
    }

    /// The real type of a sealed file, from its envelope.
    pub fn mime_of(envelope: &str) -> Option<String> {
        parse_envelope(envelope)?.mime
    }

    /// The key call media is sealed with (LiveKit end-to-end encryption), derived the same way the web app does.
    pub fn media_key(&self, room_id: &str) -> Option<[u8; 32]> {
        self.room_key(None, room_id, "media")
    }

    /// This device's private key as text, for a backup. `None` when this device has not made one yet.
    pub fn export_secret(&self) -> Option<String> {
        self.store.secret()
    }

    /// Take a private key from a backup. Call [`E2ee::init`] afterwards so the server's keys are read with it.
    pub fn import_secret(&self, secret: &str) -> Result<()> {
        if secret.is_empty() {
            return Ok(());
        }
        unb64(secret)?;
        self.store.set_secret(Some(secret));
        let mut st = self.state.lock();
        st.keys.clear();
        st.latest = None;
        Ok(())
    }

    /// Forget the keys held in memory (sign-out).
    pub fn clear(&self) {
        {
            let mut st = self.state.lock();
            st.keys.clear();
            st.latest = None;
            st.status = E2eeStatus::Unknown;
        }
        let _ = self.changed.send(());
    }
}

fn not_ready() -> Error {
    Error::InvalidOperation("Encryption is not set up on this device yet.".into())
}

fn parse_envelope(envelope: &str) -> Option<FileEnvelope> {
    let bytes = unb64(envelope).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The type of a sealed file from its envelope (usable without an `E2ee` value).
pub fn mime_of(envelope: &str) -> Option<String> {
    parse_envelope(envelope)?.mime
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny server: it keeps each device's public key and the wraps it has been given, like the real one.
    #[derive(Default)]
    struct FakeServer {
        keys: Mutex<Vec<(String, String)>>,
        wraps: Mutex<Vec<(String, WrapDto)>>,
    }

    impl E2eeApi for Arc<FakeServer> {
        async fn e2ee_register_device(&self, device_id: &str, public_key: &str) -> Result<DeviceRegistration> {
            {
                let mut keys = self.keys.lock();
                keys.retain(|(d, _)| d != device_id);
                keys.push((device_id.into(), public_key.into()));
            }
            let wraps = self.wraps.lock();
            let mine: Vec<WrapDto> = wraps.iter().filter(|(d, _)| d == device_id).map(|(_, w)| w.clone()).collect();
            Ok(DeviceRegistration { wraps: Some(mine), has_group_key: !wraps.is_empty() })
        }

        async fn get_e2ee_devices(&self) -> Result<Vec<E2eeDevice>> {
            let wraps = self.wraps.lock();
            Ok(self
                .keys
                .lock()
                .iter()
                .map(|(id, pk)| E2eeDevice {
                    id: Some(id.clone()),
                    public_key: Some(pk.clone()),
                    key_ids: Some(wraps.iter().filter(|(d, _)| d == id).filter_map(|(_, w)| w.key_id.clone()).collect()),
                    ..Default::default()
                })
                .collect())
        }

        async fn e2ee_wrap(&self, sender: &str, recipient: &str, key_id: &str, w: &WrapDto) -> Result<()> {
            self.wraps.lock().push((
                recipient.into(),
                WrapDto { sender_device: Some(sender.into()), key_id: Some(key_id.into()), eph: w.eph.clone(), n: w.n.clone(), ct: w.ct.clone() },
            ));
            Ok(())
        }

        async fn e2ee_wraps_of(&self, device: &str) -> Result<Vec<WrapDto>> {
            Ok(self.wraps.lock().iter().filter(|(d, _)| d == device).map(|(_, w)| w.clone()).collect())
        }
    }

    fn hex(h: &str) -> Vec<u8> {
        (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }
    fn to_hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    fn seq(start: u8, n: usize) -> Vec<u8> {
        (0..n).map(|i| start.wrapping_add(i as u8)).collect()
    }
    fn device(server: &Arc<FakeServer>, id: &str) -> E2ee<Arc<FakeServer>> {
        E2ee::new(server.clone(), Arc::new(MemoryKeyStore::new(id)))
    }

    #[test]
    fn hchacha20_matches_the_draft_test_vector() {
        // draft-irtf-cfrg-xchacha, section 2.2.1.
        let key = seq(0, 32);
        let nonce = hex("000000090000004a0000000031415927");
        assert_eq!(to_hex(&hchacha20(&key, &nonce).unwrap()), "82413b4227b27bfed30e42508a877d73a0f9e4d58a74a853c12ec41326d3ecdc");
    }

    #[test]
    fn xchacha20poly1305_matches_libsodium() {
        // Produced with libsodium (PyNaCl): key 00..1f, nonce 00..17, no associated data.
        let key = seq(0, 32);
        let nonce = seq(0, 24);
        let plain = b"hello hearth end to end";
        let sealed = xchacha20poly1305_encrypt(&key, &nonce, plain, &[]).unwrap();
        assert_eq!(to_hex(&sealed), "f6a76313fff2e5cb523652a6eb37c68c6b33478598b879ce0c795209f7693bb6f2902481e35263");
        assert_eq!(xchacha20poly1305_decrypt(&key, &nonce, &sealed, &[]).unwrap(), plain);
    }

    #[test]
    fn x25519_matches_libsodium() {
        let sk = seq(1, 32);
        let pk = public_from_private(&sk).unwrap();
        assert_eq!(to_hex(&pk), "07a37cbc142093c8b755dc1b10e86cb426374ad16aa853ed0bdfc0b2b86d1c7c");
        let sk2 = seq(40, 32);
        assert_eq!(to_hex(&shared_secret(&sk2, &pk).unwrap()), "504c7dc3cb4da16c4b626acf9034118fd680783e54a70a4e8650320d894b8115");
    }

    #[test]
    fn a_low_order_public_key_is_refused() {
        assert!(shared_secret(&seq(1, 32), &[0u8; 32]).is_err());
    }

    #[test]
    fn a_tampered_message_is_refused() {
        let key = seq(0, 32);
        let nonce = random_bytes(24);
        let mut sealed = xchacha20poly1305_encrypt(&key, &nonce, &[1, 2, 3, 4], &[]).unwrap();
        sealed[0] ^= 1;
        assert!(xchacha20poly1305_decrypt(&key, &nonce, &sealed, &[]).is_err(), "A changed message must not open.");
    }

    #[test]
    fn hkdf_matches_the_reference_value() {
        // HKDF-SHA256, salt "hearth-e2ee-v1", ikm 00..1f, info "hearth:chat:room1".
        let okm = hkdf(&seq(0, 32), "hearth:chat:room1");
        assert_eq!(to_hex(&okm), "15c4af02dd26cfcc2d32de20e380c0be2165313a49e4bd1dc758b06d97e57d45");
    }

    #[test]
    fn key_id_is_six_bytes_of_sha256_in_hex() {
        // SHA-256 of 32 zero bytes starts 66687aadf862.
        assert_eq!(key_id_of(&[0u8; 32]), "66687aadf862");
    }

    #[tokio::test]
    async fn a_first_device_makes_the_key_and_seals_a_message_it_can_open() {
        let server = Arc::new(FakeServer::default());
        let a = device(&server, "phone");
        a.init(true).await.unwrap();
        assert_eq!(a.status(), E2eeStatus::Ready);
        let sealed = a.encrypt_text("room1", "hello there").unwrap();
        assert!(E2ee::<Arc<FakeServer>>::is_encrypted(Some(&sealed)));
        assert_eq!(sealed.split(':').count(), 5);
        assert_eq!(a.decrypt_text("room1", &sealed).as_deref(), Some("hello there"));
        assert!(a.decrypt_text("room2", &sealed).is_none(), "A message belongs to its room: another room's key must not open it.");
    }

    #[tokio::test]
    async fn a_new_device_waits_until_an_approved_one_lets_it_in() {
        let server = Arc::new(FakeServer::default());
        let phone = device(&server, "phone");
        phone.init(true).await.unwrap();
        let sealed = phone.encrypt_text("room1", "see you at nine").unwrap();

        let desktop = device(&server, "desktop");
        desktop.init(false).await.unwrap();
        assert_eq!(desktop.status(), E2eeStatus::Waiting);
        assert!(desktop.decrypt_text("room1", &sealed).is_none());

        phone.init(false).await.unwrap(); // the phone sees the new device and wraps the group key to it
        desktop.init(false).await.unwrap();
        assert_eq!(desktop.status(), E2eeStatus::Ready);
        assert_eq!(desktop.decrypt_text("room1", &sealed).as_deref(), Some("see you at nine"));
        assert_eq!(phone.latest_key_id(), desktop.latest_key_id());
        assert_eq!(phone.media_key("room1"), desktop.media_key("room1"));
    }

    #[tokio::test]
    async fn a_device_that_stays_on_lets_a_later_one_in() {
        let server = Arc::new(FakeServer::default());
        let phone = device(&server, "phone");
        phone.init(true).await.unwrap();
        let desktop = device(&server, "desktop");
        desktop.init(false).await.unwrap();
        desktop.let_others_in().await; // has no key itself: nothing to hand out
        desktop.init(false).await.unwrap();
        assert_eq!(desktop.status(), E2eeStatus::Waiting);
        phone.let_others_in().await;
        desktop.init(false).await.unwrap();
        assert_eq!(desktop.status(), E2eeStatus::Ready);
    }

    #[tokio::test]
    async fn files_are_sealed_with_their_own_key_and_open_with_their_envelope() {
        let server = Arc::new(FakeServer::default());
        let a = device(&server, "phone");
        a.init(true).await.unwrap();
        let data: Vec<u8> = (0..1000).map(|i| (i * 7) as u8).collect();
        let (sealed, envelope) = a.seal_file("room1", &data, Some("image/png")).unwrap();
        assert_ne!(sealed, data);
        assert_eq!(mime_of(&envelope).as_deref(), Some("image/png"));
        assert_eq!(a.open_file("room1", &envelope, &sealed).unwrap(), data);
        assert!(a.open_file("room2", &envelope, &sealed).is_none());
        // The envelope JSON keeps the field order and names the other clients read.
        let json = String::from_utf8(B64.decode(&envelope).unwrap()).unwrap();
        assert!(json.starts_with("{\"v\":2,\"kid\":\""), "{json}");
        assert!(json.ends_with(",\"mime\":\"image/png\"}"), "{json}");
        let (_, no_mime) = a.seal_file("room1", &data, None).unwrap();
        assert!(!String::from_utf8(B64.decode(&no_mime).unwrap()).unwrap().contains("mime"));
    }

    #[tokio::test]
    async fn a_backup_opens_the_chats_on_a_new_device_and_still_after_a_restart() {
        for with_keys in [true, false] {
            let server = Arc::new(FakeServer::default());
            let phone = device(&server, "phone");
            phone.init(true).await.unwrap();
            let sealed = phone.encrypt_text("room1", "hello").unwrap();
            let secret = phone.export_secret();
            let keys = if with_keys { phone.export_keys() } else { Default::default() };

            // The phone is gone: nobody is there to let the new computer in.
            let store = Arc::new(MemoryKeyStore::new("pc"));
            let pc = E2ee::new(server.clone(), store.clone());
            pc.init(false).await.unwrap();
            assert_eq!(pc.status(), E2eeStatus::Waiting);
            let own = store.secret();
            pc.restore(secret.as_deref(), &keys).await.unwrap();
            assert_eq!(pc.status(), E2eeStatus::Ready);
            assert_eq!(pc.decrypt_text("room1", &sealed).as_deref(), Some("hello"));
            assert_eq!(store.secret(), own, "the computer keeps its own private key");

            let again = E2ee::new(server.clone(), store);
            again.init(false).await.unwrap();
            assert_eq!(again.decrypt_text("room1", &sealed).as_deref(), Some("hello"));
        }
    }

    #[tokio::test]
    async fn a_device_that_took_over_an_old_private_key_finds_its_way_back_in() {
        let server = Arc::new(FakeServer::default());
        let phone = device(&server, "phone");
        phone.init(true).await.unwrap();
        let sealed = phone.encrypt_text("room1", "hello").unwrap();
        let store = Arc::new(MemoryKeyStore::new("new-phone"));
        E2ee::new(server.clone(), store.clone()).init(false).await.unwrap();
        phone.init(false).await.unwrap(); // lets the new phone in, under the private key it is about to lose
        store.set_secret(phone.export_secret().as_deref());
        let stuck = E2ee::new(server.clone(), store);
        stuck.init(false).await.unwrap();
        assert_eq!(stuck.decrypt_text("room1", &sealed).as_deref(), Some("hello"));
    }

    #[tokio::test]
    async fn a_secret_moves_with_a_backup() {
        let server = Arc::new(FakeServer::default());
        let a = device(&server, "pc");
        a.init(true).await.unwrap();
        let sealed = a.encrypt_text("r", "kept").unwrap();
        let secret = a.export_secret().unwrap();
        // The same device id with the restored private key opens the wraps the server holds for it.
        let b = device(&server, "pc");
        b.import_secret(&secret).unwrap();
        b.init(false).await.unwrap();
        assert_eq!(b.decrypt_text("r", &sealed).as_deref(), Some("kept"));
        assert!(b.import_secret("not base64 !!").is_err());
    }
}
