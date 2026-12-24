//! The backup file format (port of the format half of Backup.cs). The same bytes Hearth Live Messenger for Android writes and reads.
//!
//! * Version 2 (what this client writes): a compact JSON document
//!   `{"ember_backup":2,"encrypted":true,"keyed":true,"keyId":..,"gzip":true,"nonce":..,"data":..}` where `data` is
//!   AES-256-GCM (12-byte nonce, 16-byte tag appended) of the gzip of the UTF-8 content, sealed under the
//!   account's backup key (32 bytes, id = hex of the first 4 bytes of its SHA-256).
//! * Version 3: the same, plus a `pw` envelope `{kdf:"argon2id", m, t, p, salt, nonce, ct}` holding the backup
//!   key sealed (AES-256-GCM) under Argon2id(password) (version 0x13, 32-byte output).
//! * Version 1 (read only): sealed under PBKDF2-HMAC-SHA256(passphrase, salt, rounds (default 200000)), no gzip.
//! * An unencrypted file carries its content in `data` as plain text.
//!
//! Remote places (server, folder, WebDAV, S3, FTP, SFTP) are in [`crate::backup_targets`]; scheduling, settings,
//! running and restoring in [`crate::backup_service`].

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::alphabet;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use base64::engine::DecodePaddingMode;
use base64::Engine;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

/// Something went wrong with a backup in a way worth telling the person. The flags say what would put it right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupError {
    pub message: String,
    pub needs_passphrase: bool,
    pub needs_key: bool,
    pub needs_password: bool,
}

impl BackupError {
    pub fn new(message: impl Into<String>) -> Self {
        BackupError { message: message.into(), needs_passphrase: false, needs_key: false, needs_password: false }
    }
    pub fn needs_passphrase(message: impl Into<String>) -> Self {
        BackupError { needs_passphrase: true, ..Self::new(message) }
    }
    pub fn needs_key(message: impl Into<String>) -> Self {
        BackupError { needs_key: true, ..Self::new(message) }
    }
    pub fn needs_password(message: impl Into<String>) -> Self {
        BackupError { needs_password: true, ..Self::new(message) }
    }
}

impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BackupError {}

pub type BackupResult<T> = std::result::Result<T, BackupError>;

/// Base64 that accepts missing padding and surrounding whitespace (the server's backup key comes unpadded).
pub(crate) fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const LENIENT: GeneralPurpose =
        GeneralPurpose::new(&alphabet::STANDARD, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    LENIENT.decode(cleaned).ok()
}

pub(crate) fn b64(b: &[u8]) -> String {
    STANDARD.encode(b)
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The key that seals an account's backups: 32 bytes and a short fingerprint saying which key it is.
#[derive(Clone, PartialEq, Eq)]
pub struct BackupKey {
    pub bytes: Vec<u8>,
    pub id: String,
}

impl std::fmt::Debug for BackupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackupKey").field("id", &self.id).finish_non_exhaustive()
    }
}

impl BackupKey {
    pub fn new(bytes: Vec<u8>, id: impl Into<String>) -> Self {
        BackupKey { bytes, id: id.into() }
    }

    /// A key with its id computed: the first four bytes of its SHA-256, as the server reports it.
    pub fn of(bytes: &[u8]) -> Self {
        BackupKey { bytes: bytes.to_vec(), id: hex(&Sha256::digest(bytes)[..4]) }
    }

    /// The key as text, to keep somewhere safe (base64 without padding).
    pub fn text(&self) -> String {
        b64(&self.bytes).trim_end_matches('=').to_string()
    }
}

/// AES-256-GCM with a 12-byte nonce and the 16-byte tag after the ciphertext.
pub fn aes_gcm_seal(key: &[u8], nonce: &[u8], plain: &[u8]) -> BackupResult<Vec<u8>> {
    let c = Aes256Gcm::new_from_slice(key).map_err(|_| BackupError::new("A backup key must be 32 bytes."))?;
    if nonce.len() != 12 {
        return Err(BackupError::new("A backup nonce must be 12 bytes."));
    }
    c.encrypt(Nonce::from_slice(nonce), plain).map_err(|_| BackupError::new("Could not seal the backup."))
}

pub fn aes_gcm_open(key: &[u8], nonce: &[u8], sealed: &[u8]) -> BackupResult<Vec<u8>> {
    let c = Aes256Gcm::new_from_slice(key).map_err(|_| BackupError::new("A backup key must be 32 bytes."))?;
    if nonce.len() != 12 {
        return Err(BackupError::new("A backup nonce must be 12 bytes."));
    }
    c.decrypt(Nonce::from_slice(nonce), sealed).map_err(|_| BackupError::new("The backup does not open."))
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).expect("writing to memory");
    e.finish().expect("writing to memory")
}

pub fn gunzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).read_to_end(&mut out)?;
    Ok(out)
}

/// The backup key held under the account password (Argon2id), the scheme Hearth Live Messenger for Android uses.
pub mod password_wrap {
    use super::*;

    /// Argon2id, version 0x13, 32-byte output.
    pub fn derive(password: &str, salt: &[u8], memory_kib: u32, passes: u32, lanes: u32) -> BackupResult<Vec<u8>> {
        let params = argon2::Params::new(memory_kib, passes, lanes, Some(32)).map_err(|e| BackupError::new(format!("Bad password parameters: {e}")))?;
        let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut out = vec![0u8; 32];
        a.hash_password_into(password.as_bytes(), salt, &mut out).map_err(|e| BackupError::new(format!("Bad password parameters: {e}")))?;
        Ok(out)
    }

    fn clamp(v: Option<i64>, lo: i64, hi: i64) -> u32 {
        v.unwrap_or(0).clamp(lo, hi) as u32
    }

    /// Seal a backup key under a password (the `pw` envelope), with Hearth Live Messenger for Android's default cost.
    pub fn wrap(key: &[u8], password: &str, memory_kib: u32, passes: u32, lanes: u32) -> BackupResult<Value> {
        let salt = crate::e2ee::primitives::random_bytes(16);
        let nonce = crate::e2ee::primitives::random_bytes(12);
        let derived = derive(password, &salt, memory_kib, passes, lanes)?;
        let ct = aes_gcm_seal(&derived, &nonce, key)?;
        Ok(json!({ "kdf": "argon2id", "m": memory_kib, "t": passes, "p": lanes, "salt": b64(&salt), "nonce": b64(&nonce), "ct": b64(&ct) }))
    }

    /// The backup key from a `pw` envelope.
    pub fn unwrap(envelope: &Map<String, Value>, password: &str) -> BackupResult<Vec<u8>> {
        if envelope.get("kdf").and_then(Value::as_str) != Some("argon2id") {
            return Err(BackupError::new("This backup uses a password scheme this version does not know."));
        }
        let wrong = || BackupError::needs_password("That is not the password this backup was made under.");
        let int = |k: &str| envelope.get(k).and_then(crate::backup::value_i64);
        let s = |k: &str| envelope.get(k).and_then(Value::as_str).and_then(b64_decode);
        let salt = s("salt").ok_or_else(wrong)?;
        let key = derive(password, &salt, clamp(int("m"), 8, 1 << 20), clamp(int("t"), 1, 20), clamp(int("p"), 1, 8)).map_err(|_| wrong())?;
        aes_gcm_open(&key, &s("nonce").ok_or_else(wrong)?, &s("ct").ok_or_else(wrong)?).map_err(|_| wrong())
    }
}

pub(crate) fn value_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn value_bool(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.as_f64().map(|f| f != 0.0),
        _ => None,
    }
}

/// Reading and writing the backup file.
pub mod format {
    use super::*;

    /// PBKDF2 rounds of a version 1 file that does not say.
    pub const ROUNDS: u32 = 200_000;

    /// The version 2 file: the data compressed, then sealed under the account's key.
    pub fn seal_keyed(data: &str, key: &[u8], key_id: &str) -> BackupResult<Vec<u8>> {
        let nonce = crate::e2ee::primitives::random_bytes(12);
        let sealed = aes_gcm_seal(key, &nonce, &gzip(data.as_bytes()))?;
        let doc = json!({
            "ember_backup": 2, "encrypted": true, "keyed": true, "keyId": key_id, "gzip": true,
            "nonce": b64(&nonce), "data": b64(&sealed),
        });
        Ok(serde_json::to_vec(&doc).expect("a JSON value always serializes"))
    }

    /// The version 3 file: version 2 plus the key sealed under the account password, so the file opens with
    /// the password alone on a new device.
    pub fn seal_keyed_with_password(data: &str, key: &[u8], key_id: &str, password: &str) -> BackupResult<Vec<u8>> {
        let mut doc: Map<String, Value> = serde_json::from_slice(&seal_keyed(data, key, key_id)?).expect("just written");
        doc.insert("ember_backup".into(), json!(3));
        doc.insert("pw".into(), password_wrap::wrap(key, password, 19 * 1024, 2, 1)?);
        Ok(serde_json::to_vec(&Value::Object(doc)).expect("a JSON value always serializes"))
    }

    fn parse(file: &[u8]) -> BackupResult<Map<String, Value>> {
        match serde_json::from_slice::<Value>(file) {
            Ok(Value::Object(o)) if o.get("ember_backup").map(|v| !v.is_null()).unwrap_or(false) => Ok(o),
            _ => Err(BackupError::new("This is not a Hearth backup.")),
        }
    }

    /// The version 3 file with an envelope made earlier, so the password is not needed again.
    pub fn seal_keyed_with_envelope(data: &str, key: &[u8], key_id: &str, envelope: &Value) -> BackupResult<Vec<u8>> {
        let mut doc: Map<String, Value> = serde_json::from_slice(&seal_keyed(data, key, key_id)?).expect("just written");
        doc.insert("ember_backup".into(), json!(3));
        doc.insert("pw".into(), envelope.clone());
        Ok(serde_json::to_vec(&Value::Object(doc)).expect("a JSON value always serializes"))
    }

    /// The password envelope of a version 3 file.
    pub fn envelope_of(file: &[u8]) -> BackupResult<Option<Value>> {
        Ok(parse(file)?.get("pw").filter(|v| v.is_object()).cloned())
    }

    /// The id of the key a file was sealed with.
    pub fn key_id_of(file: &[u8]) -> BackupResult<Option<String>> {
        Ok(parse(file)?.get("keyId").and_then(Value::as_str).map(str::to_string))
    }

    /// The content of a backup, or a [`BackupError`] saying what is needed.
    pub fn open(file: &[u8], passphrase: Option<&str>, key: Option<&[u8]>, key_id: Option<&str>, password: Option<&str>) -> BackupResult<String> {
        let obj = parse(file)?;
        let str_of = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        if value_bool(obj.get("encrypted")) != Some(true) {
            return Ok(str_of("data").unwrap_or_default());
        }
        if value_bool(obj.get("keyed")) == Some(true) {
            let envelope = obj.get("pw").and_then(Value::as_object);
            let own = match (envelope, password.filter(|p| !p.is_empty())) {
                (Some(env), Some(pw)) => Some(password_wrap::unwrap(env, pw)?),
                _ => None,
            };
            let use_key: Vec<u8> = match (&own, key) {
                (Some(k), _) => k.clone(),
                (None, Some(k)) => k.to_vec(),
                (None, None) => {
                    if envelope.is_some() {
                        return Err(BackupError::needs_password("This backup is sealed under your account password."));
                    }
                    return Err(BackupError::needs_key("This backup is sealed with your account's key. Sign in first."));
                }
            };
            let sealed_with = str_of("keyId");
            if own.is_none() {
                if let (Some(mine), Some(theirs)) = (key_id, sealed_with.as_deref()) {
                    if mine != theirs {
                        return Err(BackupError::new("This backup belongs to another account, so this one cannot open it."));
                    }
                }
            }
            let damaged = || BackupError::new("This backup could not be opened: the key is not the one that sealed it, or the file is damaged.");
            let nonce = str_of("nonce").and_then(|s| b64_decode(&s)).ok_or_else(damaged)?;
            let data = str_of("data").and_then(|s| b64_decode(&s)).ok_or_else(damaged)?;
            let plain = aes_gcm_open(&use_key, &nonce, &data).map_err(|_| damaged())?;
            let plain = if value_bool(obj.get("gzip")) == Some(true) { gunzip(&plain).map_err(|_| damaged())? } else { plain };
            return String::from_utf8(plain).map_err(|_| damaged());
        }
        let passphrase = passphrase.filter(|p| !p.is_empty()).ok_or_else(|| BackupError::needs_passphrase("This backup is encrypted."))?;
        let wrong = || BackupError::needs_passphrase("Wrong passphrase, or the file is damaged.");
        let salt = str_of("salt").and_then(|s| b64_decode(&s)).ok_or_else(wrong)?;
        let rounds = obj.get("rounds").and_then(value_i64).map(|r| r as u32).unwrap_or(ROUNDS);
        if rounds == 0 {
            return Err(wrong());
        }
        let mut derived = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, rounds, &mut derived);
        let nonce = str_of("nonce").and_then(|s| b64_decode(&s)).ok_or_else(wrong)?;
        let data = str_of("data").and_then(|s| b64_decode(&s)).ok_or_else(wrong)?;
        let plain = aes_gcm_open(&derived, &nonce, &data).map_err(|_| wrong())?;
        String::from_utf8(plain).map_err(|_| wrong())
    }
}

/// The names backups are given, and which of them to keep. Names carry the time, so the newest sort last.
pub mod names {
    pub const CORE_PREFIX: &str = "hearth-backup-";
    pub const CORE_SUFFIX: &str = ".hbkup";
    pub const ARCHIVE_PREFIX: &str = "hearth-archive-";
    pub const ARCHIVE_SUFFIX: &str = ".zip";
    // Hearth Live Messenger for Android's own names are recognised too, so a folder shared by both apps is read by both.
    const SYNCED_PREFIX: &str = "ember-backup-";
    const SYNCED_SUFFIX: &str = ".embkup";

    /// `yyyyMMdd-HHmmss` (local time, as the C# client used `DateTime.Now`).
    pub fn stamp<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        when.format("%Y%m%d-%H%M%S").to_string()
    }
    pub fn core<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        format!("{CORE_PREFIX}{}{CORE_SUFFIX}", stamp(when))
    }
    pub fn archive<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        format!("{ARCHIVE_PREFIX}{}{ARCHIVE_SUFFIX}", stamp(when))
    }
    pub fn is_core(name: &str) -> bool {
        name.starts_with(CORE_PREFIX) && name.ends_with(CORE_SUFFIX)
    }
    /// Hearth Live Messenger for Android's name, which every released client recognises: what a synced backup is called whichever client makes it.
    pub fn shared_core<Tz: chrono::TimeZone>(when: &chrono::DateTime<Tz>) -> String
    where
        Tz::Offset: std::fmt::Display,
    {
        format!("{SYNCED_PREFIX}{}{SYNCED_SUFFIX}", stamp(when))
    }
    pub fn is_synced(name: &str) -> bool {
        name.starts_with(SYNCED_PREFIX) && name.ends_with(SYNCED_SUFFIX)
    }
    pub fn is_archive(name: &str) -> bool {
        name.starts_with(ARCHIVE_PREFIX) && name.ends_with(ARCHIVE_SUFFIX)
    }

    /// Of these names (all of one kind) the ones to delete so that only the newest `keep` (at least 1) stay.
    pub fn stale<S: AsRef<str>>(names: &[S], keep: usize) -> Vec<String> {
        let mut sorted: Vec<String> = names.iter().map(|s| s.as_ref().to_string()).collect();
        sorted.sort_by(|a, b| b.cmp(a));
        sorted.into_iter().skip(keep.max(1)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key32() -> Vec<u8> {
        (0..32u8).collect()
    }

    #[test]
    fn a_round_trip_opens_with_the_same_key() {
        let key = BackupKey::of(&key32());
        let file = format::seal_keyed("{\"hello\":\"there\"}", &key.bytes, &key.id).unwrap();
        assert_eq!(format::open(&file, None, Some(&key.bytes), Some(&key.id), None).unwrap(), "{\"hello\":\"there\"}");
        assert_eq!(format::key_id_of(&file).unwrap().as_deref(), Some(key.id.as_str()));
        assert_eq!(key.id, "630dcd29");
        let text = String::from_utf8(file).unwrap();
        assert!(text.starts_with("{\"ember_backup\":2,\"encrypted\":true,\"keyed\":true,\"keyId\":\"630dcd29\",\"gzip\":true,\"nonce\":\""), "{text}");
    }

    #[test]
    fn a_file_made_on_a_phone_opens() {
        // Written with Python's AES-GCM and gzip, the way Hearth Live Messenger for Android's BackupFormat.sealKeyed does it.
        let made = r#"{"ember_backup":2,"encrypted":true,"keyed":true,"keyId":"630dcd29","gzip":true,"nonce":"AAECAwQFBgcICQoL","data":"WIneG8XlwhuPSzzd+8cyIK+fyj0/V5YsijW199AkSp9Twv+s5fRY1XnqeiceB6yrY5vSHykVr05Vlui6fkHH7vA8aAYfQhD8Sph0g5E7yRmVxA=="}"#;
        let text = format::open(made.as_bytes(), None, Some(&key32()), Some("630dcd29"), None).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["e2eeSecret"], "c2VjcmV0");
    }

    #[test]
    fn an_older_passphrase_file_still_opens() {
        let v1 = r#"{"ember_backup":1,"encrypted":true,"rounds":1000,"salt":"AAECAwQFBgcICQoLDA0ODw==","nonce":"DA0ODxAREhMUFRYX","data":"7Qqt81cMWPKpCeETB/KCLtbMgctASFETbRQ48Qsn"}"#;
        assert_eq!(format::open(v1.as_bytes(), Some("hunter2"), None, None, None).unwrap(), "{\"hello\":\"v1\"}");
        let e = format::open(v1.as_bytes(), Some("wrong"), None, None, None).unwrap_err();
        assert!(e.needs_passphrase);
        assert!(format::open(v1.as_bytes(), None, None, None, None).unwrap_err().needs_passphrase);
    }

    #[test]
    fn another_accounts_key_is_refused_plainly() {
        let key = BackupKey::of(&key32());
        let file = format::seal_keyed("{}", &key.bytes, &key.id).unwrap();
        let e = format::open(&file, None, Some(&[0u8; 32]), Some("ffffffff"), None).unwrap_err();
        assert!(e.message.contains("another account"));
        let e = format::open(&file, None, None, None, None).unwrap_err();
        assert!(e.needs_key);
    }

    #[test]
    fn not_a_backup_is_said_plainly() {
        assert_eq!(format::open(b"hello", None, None, None, None).unwrap_err().message, "This is not a Hearth backup.");
        assert!(format::open(b"{\"a\":1}", None, None, None, None).is_err());
        assert_eq!(format::open(br#"{"ember_backup":2,"data":"plain"}"#, None, None, None, None).unwrap(), "plain");
    }

    #[test]
    fn only_the_newest_few_are_kept() {
        let names = [
            "hearth-backup-20261201-030000.hbkup",
            "hearth-backup-20261203-030000.hbkup",
            "hearth-backup-20261202-030000.hbkup",
            "hearth-backup-20261204-030000.hbkup",
        ];
        let mut stale = names::stale(&names, 2);
        stale.sort();
        assert_eq!(stale, vec![names[0].to_string(), names[2].to_string()]);
        assert!(names::is_core(names[0]));
        assert!(names::is_synced("ember-backup-20261201-030000.embkup"));
        assert!(names::is_archive("hearth-archive-20261201-030000.zip"));
        assert_eq!(names::stale(&names, 0).len(), 3, "at least one is always kept");
    }

    #[test]
    fn the_password_envelope_from_a_phone_opens() {
        let salt: Vec<u8> = (0..16u8).collect();
        let derived = password_wrap::derive("correct horse", &salt, 8, 1, 1).unwrap();
        assert_eq!(derived.len(), 32);
        let nonce: Vec<u8> = (1..=12u8).collect();
        let sealed_key = aes_gcm_seal(&derived, &nonce, &key32()).unwrap();
        let env = json!({ "kdf": "argon2id", "m": 8, "t": 1, "p": 1, "salt": b64(&salt), "nonce": b64(&nonce), "ct": b64(&sealed_key) });
        let env = env.as_object().unwrap();
        assert_eq!(password_wrap::unwrap(env, "correct horse").unwrap(), key32());
        assert!(password_wrap::unwrap(env, "wrong").unwrap_err().needs_password);
    }

    #[test]
    fn a_password_sealed_file_opens_with_the_password_alone() {
        let key = BackupKey::of(&key32());
        let file = format::seal_keyed_with_password("{\"x\":1}", &key.bytes, &key.id, "pw").unwrap();
        assert_eq!(format::open(&file, None, None, None, Some("pw")).unwrap(), "{\"x\":1}");
        assert!(format::open(&file, None, None, None, None).unwrap_err().needs_password);
        assert!(format::open(&file, None, None, None, Some("nope")).unwrap_err().needs_password);
    }

    #[test]
    fn the_key_text_has_no_padding_and_reads_back() {
        let key = BackupKey::of(&key32());
        assert!(!key.text().ends_with('='));
        assert_eq!(b64_decode(&key.text()).unwrap(), key.bytes);
    }
}
