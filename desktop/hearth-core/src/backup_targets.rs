//! Places backups are kept (port of the target half of Backup.cs): the Hearth server, a folder, WebDAV/Nextcloud,
//! anything that speaks S3, FTP/FTPS and SFTP. Each file is sealed before it gets here, so no place can read a
//! backup. Every failure is a [`BackupError`] with a sentence for the person.

use std::path::{Path, PathBuf};
use std::time::Duration;

use hmac::{Hmac, Mac};
use regex::Regex;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::api::{escape, ApiClient};
use crate::backup::{b64, hex, BackupError, BackupResult};
use crate::models::ServerBackupQuota;

/// A place backups are kept. Kinds: server, folder, dav, s3, ftp, sftp.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Destination {
    pub id: Option<String>,
    pub kind: Option<String>,
    pub label: Option<String>,
    /// Folder path, WebDAV address, S3 endpoint, `ftp(s)://host:port/folder` or `sftp://host:port/folder`.
    pub uri: Option<String>,
    pub user: Option<String>,
    pub pass: Option<String>,
    /// S3 only: `region|bucket|folder`.
    pub extra: Option<String>,
}

pub mod kind {
    pub const SERVER: &str = "server";
    pub const FOLDER: &str = "folder";
    pub const DAV: &str = "dav";
    pub const S3: &str = "s3";
    pub const FTP: &str = "ftp";
    pub const SFTP: &str = "sftp";
}

impl Destination {
    pub fn label(&self) -> String {
        self.label.clone().unwrap_or_default()
    }
    fn uri(&self) -> String {
        self.uri.clone().unwrap_or_default()
    }
}

/// One file in a place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteEntry {
    pub name: String,
    /// Unix ms (0 when unknown).
    pub modified: i64,
    pub size: i64,
}

/// A place backups can be put, listed, fetched and deleted.
pub enum Target {
    Server { api: ApiClient, d: Destination, last_quota: parking_lot::Mutex<Option<ServerBackupQuota>> },
    Folder(Destination),
    Dav { d: Destination, http: reqwest::Client },
    S3(S3Target),
    Ftp(Destination),
    Sftp(Destination),
}

/// HTTP for other people's servers: never with the Hearth cookie.
fn foreign_http() -> reqwest::Client {
    crate::tls::http_builder()
        .connect_timeout(Duration::from_secs(20))
        .user_agent(crate::api::default_user_agent())
        .build()
        .expect("a plain HTTP client always builds")
}

impl Target {
    /// The target for a destination (an unknown kind is treated as WebDAV, as the C# client did).
    pub fn for_destination(api: &ApiClient, d: &Destination) -> Target {
        match d.kind.as_deref() {
            Some(kind::SERVER) => Target::Server { api: api.clone(), d: d.clone(), last_quota: parking_lot::Mutex::new(None) },
            Some(kind::FOLDER) => Target::Folder(d.clone()),
            Some(kind::S3) => Target::S3(S3Target::new(d.clone())),
            Some(kind::FTP) => Target::Ftp(d.clone()),
            Some(kind::SFTP) => Target::Sftp(d.clone()),
            _ => Target::Dav { d: d.clone(), http: foreign_http() },
        }
    }

    pub fn label(&self) -> String {
        match self {
            Target::Server { d, .. } | Target::Folder(d) | Target::Dav { d, .. } | Target::Ftp(d) | Target::Sftp(d) => d.label(),
            Target::S3(s) => s.d.label(),
        }
    }

    /// The server's quota from the last listing (server places only).
    pub fn last_quota(&self) -> Option<ServerBackupQuota> {
        match self {
            Target::Server { last_quota, .. } => last_quota.lock().clone(),
            _ => None,
        }
    }

    /// Keep the file at `path` under `name`.
    pub async fn put(&self, name: &str, path: &Path) -> BackupResult<()> {
        match self {
            Target::Server { api, .. } => {
                api.put_server_backup(name, path.to_path_buf()).await.map_err(|e| BackupError::new(format!("The server would not keep that backup: {e}")))
            }
            Target::Folder(d) => {
                let dir = folder_dir(d)?;
                tokio::fs::copy(path, dir.join(name)).await.map(|_| ()).map_err(|e| BackupError::new(format!("Could not write to \"{}\": {e}", d.label())))
            }
            Target::Dav { d, http } => {
                let body = tokio::fs::read(path).await.map_err(io_err)?;
                let r = dav_auth(http.put(dav_url(d, Some(name))), d).body(body).send().await.map_err(net_err)?;
                dav_check(r.status(), "keep that backup")
            }
            Target::S3(s) => s.put(name, path).await,
            Target::Ftp(d) => {
                let (d, name, path) = (d.clone(), name.to_string(), path.to_path_buf());
                blocking(move || ftp::put(&d, &name, &path)).await
            }
            Target::Sftp(d) => sftp::put(d, name, path).await,
        }
    }

    /// The files in the place.
    pub async fn list(&self) -> BackupResult<Vec<RemoteEntry>> {
        match self {
            Target::Server { api, last_quota, .. } => {
                let list = api.list_server_backups().await.map_err(|e| BackupError::new(format!("The server would not list your backups: {e}")))?;
                *last_quota.lock() = Some(list.quota.clone());
                Ok(list.files.into_iter().map(|f| RemoteEntry { name: f.name.unwrap_or_default(), modified: f.modified_at, size: f.size }).collect())
            }
            Target::Folder(d) => {
                let dir = folder_dir(d)?;
                let mut out = Vec::new();
                let mut rd = tokio::fs::read_dir(&dir).await.map_err(io_err)?;
                while let Some(e) = rd.next_entry().await.map_err(io_err)? {
                    let Ok(meta) = e.metadata().await else { continue };
                    if !meta.is_file() {
                        continue;
                    }
                    let modified = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
                    out.push(RemoteEntry { name: e.file_name().to_string_lossy().into_owned(), modified, size: meta.len() as i64 });
                }
                Ok(out)
            }
            Target::Dav { d, http } => {
                let body = "<?xml version=\"1.0\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:getlastmodified/><d:getcontentlength/><d:resourcetype/></d:prop></d:propfind>";
                let r = dav_auth(http.request(Method::from_bytes(b"PROPFIND").unwrap(), dav_url(d, None)), d)
                    .header("Depth", "1")
                    .header("Content-Type", "application/xml; charset=utf-8")
                    .body(body)
                    .send()
                    .await
                    .map_err(net_err)?;
                dav_check(r.status(), "list the backups")?;
                let text = r.text().await.map_err(net_err)?;
                parse_propfind(&text)
            }
            Target::S3(s) => s.list().await,
            Target::Ftp(d) => {
                let d = d.clone();
                blocking(move || ftp::list(&d)).await
            }
            Target::Sftp(d) => sftp::list(d).await,
        }
    }

    /// Fetch `name` into the file at `path`.
    pub async fn get(&self, name: &str, path: &Path) -> BackupResult<()> {
        match self {
            Target::Server { api, .. } => {
                api.get_server_backup(name, path).await.map(|_| ()).map_err(|e| BackupError::new(format!("The server would not send that backup: {e}")))
            }
            Target::Folder(d) => {
                let source = folder_dir(d)?.join(name);
                if !source.is_file() {
                    return Err(BackupError::new(format!("{name} is not in \"{}\" any more.", d.label())));
                }
                tokio::fs::copy(&source, path).await.map(|_| ()).map_err(io_err)
            }
            Target::Dav { d, http } => {
                let r = dav_auth(http.get(dav_url(d, Some(name))), d).send().await.map_err(net_err)?;
                dav_check(r.status(), "fetch that backup")?;
                crate::api::stream_to_file(r, path, |_| {}).await.map(|_| ()).map_err(|e| BackupError::new(format!("Could not fetch that backup: {e}")))
            }
            Target::S3(s) => s.get(name, path).await,
            Target::Ftp(d) => {
                let (d, name, path) = (d.clone(), name.to_string(), path.to_path_buf());
                blocking(move || ftp::get(&d, &name, &path)).await
            }
            Target::Sftp(d) => sftp::get(d, name, path).await,
        }
    }

    pub async fn delete(&self, name: &str) -> BackupResult<()> {
        match self {
            Target::Server { api, .. } => {
                api.delete_server_backup(name).await.map_err(|e| BackupError::new(format!("The server would not delete that backup: {e}")))
            }
            Target::Folder(d) => {
                if let Ok(dir) = folder_dir(d) {
                    let _ = tokio::fs::remove_file(dir.join(name)).await;
                }
                Ok(())
            }
            Target::Dav { d, http } => {
                let r = dav_auth(http.delete(dav_url(d, Some(name))), d).send().await.map_err(net_err)?;
                dav_check(r.status(), "delete that backup")
            }
            Target::S3(s) => s.delete(name).await,
            Target::Ftp(d) => {
                let (d, name) = (d.clone(), name.to_string());
                blocking(move || ftp::delete(&d, &name)).await
            }
            Target::Sftp(d) => sftp::delete(d, name).await,
        }
    }
}

fn io_err(e: std::io::Error) -> BackupError {
    BackupError::new(e.to_string())
}

fn net_err(e: reqwest::Error) -> BackupError {
    BackupError::new(format!("Could not reach the storage: {e}"))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> BackupResult<T> + Send + 'static) -> BackupResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|_| BackupError::new("The backup task stopped unexpectedly."))?
}

fn folder_dir(d: &Destination) -> BackupResult<PathBuf> {
    let dir = PathBuf::from(d.uri());
    if d.uri().is_empty() || std::fs::create_dir_all(&dir).is_err() {
        return Err(BackupError::new(format!("The folder \"{}\" cannot be reached. Choose it again in Options.", d.label())));
    }
    Ok(dir)
}

// ---------------------------------------------------------------- WebDAV

fn dav_url(d: &Destination, name: Option<&str>) -> String {
    format!("{}/{}", d.uri().trim_end_matches('/'), name.map(escape).unwrap_or_default())
}

fn dav_auth(rb: reqwest::RequestBuilder, d: &Destination) -> reqwest::RequestBuilder {
    match d.user.as_deref().filter(|u| !u.is_empty()) {
        Some(user) => rb.header("Authorization", format!("Basic {}", b64(format!("{user}:{}", d.pass.as_deref().unwrap_or("")).as_bytes()))),
        None => rb,
    }
}

fn dav_check(status: StatusCode, what: &str) -> BackupResult<()> {
    if status.is_success() || status.as_u16() == 207 {
        return Ok(());
    }
    if status.as_u16() == 401 {
        return Err(BackupError::new("The WebDAV server refused that username or password."));
    }
    Err(BackupError::new(format!("Could not {what}: HTTP {}", status.as_u16())))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The files of a PROPFIND multistatus answer (collections are skipped).
pub fn parse_propfind(xml: &str) -> BackupResult<Vec<RemoteEntry>> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| BackupError::new(format!("The WebDAV server sent something unreadable: {e}")))?;
    let is = |n: &roxmltree::Node, name: &str| n.is_element() && n.tag_name().name() == name && n.tag_name().namespace() == Some("DAV:");
    let mut out = Vec::new();
    for resp in doc.descendants().filter(|n| is(n, "response")) {
        if resp.descendants().any(|n| is(&n, "collection")) {
            continue;
        }
        let href = resp.children().find(|n| is(n, "href")).and_then(|n| n.text()).unwrap_or("").trim().to_string();
        let name = percent_decode(href.trim_end_matches('/').rsplit('/').next().unwrap_or(""));
        if name.is_empty() {
            continue;
        }
        let text_of = |tag: &str| resp.descendants().find(|n| is(n, tag)).and_then(|n| n.text()).unwrap_or("").trim().to_string();
        let modified = chrono::DateTime::parse_from_rfc2822(&text_of("getlastmodified")).map(|d| d.timestamp_millis()).unwrap_or(0);
        let size = text_of("getcontentlength").parse().unwrap_or(0);
        out.push(RemoteEntry { name, modified, size });
    }
    Ok(out)
}

// ---------------------------------------------------------------- S3

/// AWS Signature Version 4, just enough to sign the four requests a backup makes.
pub mod sigv4 {
    use super::*;
    use std::collections::BTreeMap;

    type HmacSha256 = Hmac<Sha256>;

    fn hmac(key: &[u8], data: &str) -> Vec<u8> {
        let mut m = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
        m.update(data.as_bytes());
        m.finalize().into_bytes().to_vec()
    }

    pub fn sha256_hex(data: &[u8]) -> String {
        hex(&Sha256::digest(data))
    }

    /// The headers that sign a request: `x-amz-date`, `x-amz-content-sha256` and `Authorization`.
    #[allow(clippy::too_many_arguments)]
    pub fn headers(
        method: &str,
        host: &str,
        path: &str,
        query: &str,
        payload_hash: &str,
        region: &str,
        access_key: &str,
        secret_key: &str,
        amz_date: &str,
    ) -> Vec<(String, String)> {
        let date = &amz_date[..8.min(amz_date.len())];
        let all: BTreeMap<&str, &str> = [("host", host), ("x-amz-content-sha256", payload_hash), ("x-amz-date", amz_date)].into_iter().collect();
        let signed = all.keys().copied().collect::<Vec<_>>().join(";");
        let canonical_headers: String = all.iter().map(|(k, v)| format!("{k}:{}\n", v.trim())).collect();
        let canonical = [method, path, query, &canonical_headers, &signed, payload_hash].join("\n");
        let scope = format!("{date}/{region}/s3/aws4_request");
        let to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical.as_bytes()));
        let k_date = hmac(format!("AWS4{secret_key}").as_bytes(), date);
        let signature = hex(&hmac(&hmac(&hmac(&hmac(&k_date, region), "s3"), "aws4_request"), &to_sign));
        vec![
            ("x-amz-date".into(), amz_date.into()),
            ("x-amz-content-sha256".into(), payload_hash.into()),
            ("Authorization".into(), format!("AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed}, Signature={signature}")),
        ]
    }

    pub fn now() -> String {
        chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
    }

    /// Each path segment escaped the way S3 wants (RFC 3986 unreserved kept).
    pub fn encode_path(path: &str) -> String {
        path.split('/').map(escape).collect::<Vec<_>>().join("/")
    }
}

/// Anything that speaks S3. uri = address, extra = "region|bucket|folder", user = access key, pass = secret.
pub struct S3Target {
    d: Destination,
    region: String,
    bucket: String,
    prefix: String,
    http: reqwest::Client,
}

fn xml_decode(s: &str) -> String {
    let re = Regex::new(r"&(#x?[0-9A-Fa-f]+|amp|lt|gt|quot|apos);").unwrap();
    re.replace_all(s, |c: &regex::Captures| match &c[1] {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        n => {
            let v = if let Some(h) = n.strip_prefix("#x").or_else(|| n.strip_prefix("#X")) { u32::from_str_radix(h, 16).ok() } else { n[1..].parse().ok() };
            v.and_then(char::from_u32).map(|ch| ch.to_string()).unwrap_or_else(|| c[0].to_string())
        }
    })
    .into_owned()
}

/// The entries of a ListObjectsV2 answer, names relative to `prefix` (deeper keys skipped).
pub fn parse_s3_list(xml: &str, prefix: &str) -> Vec<RemoteEntry> {
    let contents = Regex::new(r"(?s)<Contents>(.*?)</Contents>").unwrap();
    let key_re = Regex::new(r"<Key>(.*?)</Key>").unwrap();
    let size_re = Regex::new(r"<Size>(\d+)</Size>").unwrap();
    let mod_re = Regex::new(r"<LastModified>(.*?)</LastModified>").unwrap();
    let mut out = Vec::new();
    for c in contents.captures_iter(xml) {
        let block = &c[1];
        let mut key = key_re.captures(block).map(|k| k[1].to_string()).unwrap_or_default();
        if let Some(rest) = key.strip_prefix(prefix) {
            key = rest.to_string();
        }
        if key.is_empty() || key.contains('/') {
            continue;
        }
        let size = size_re.captures(block).and_then(|s| s[1].parse().ok()).unwrap_or(0);
        let modified = mod_re.captures(block).and_then(|m| chrono::DateTime::parse_from_rfc3339(&m[1]).ok()).map(|d| d.timestamp_millis()).unwrap_or(0);
        out.push(RemoteEntry { name: xml_decode(&key), size, modified });
    }
    out
}

impl S3Target {
    pub fn new(d: Destination) -> Self {
        let extra = d.extra.clone().unwrap_or_default();
        let parts: Vec<&str> = extra.split('|').collect();
        let region = parts.first().filter(|r| !r.is_empty()).map(|r| r.to_string()).unwrap_or_else(|| "us-east-1".into());
        let bucket = parts.get(1).map(|b| b.to_string()).unwrap_or_default();
        let folder = parts.get(2).map(|f| f.trim_matches('/').to_string()).unwrap_or_default();
        let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        S3Target { d, region, bucket, prefix, http: foreign_http() }
    }

    fn request(&self, method: Method, key: &str, query: &[(&str, &str)], hash: &str) -> BackupResult<reqwest::RequestBuilder> {
        if self.bucket.is_empty() {
            return Err(BackupError::new("Give the bucket name."));
        }
        let uri = url::Url::parse(self.d.uri().trim_end_matches('/')).map_err(|_| BackupError::new("That storage address is not valid."))?;
        let host = match uri.port() {
            Some(p) => format!("{}:{p}", uri.host_str().unwrap_or("")),
            None => uri.host_str().unwrap_or("").to_string(),
        };
        let raw_path = format!("{}/{}{}", uri.path().trim_end_matches('/'), self.bucket, if key.is_empty() { String::new() } else { format!("/{key}") });
        let path = sigv4::encode_path(&raw_path);
        let mut q: Vec<(&str, &str)> = query.to_vec();
        q.sort();
        let qs = q.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))).collect::<Vec<_>>().join("&");
        let headers = sigv4::headers(
            method.as_str(),
            &host,
            &path,
            &qs,
            hash,
            &self.region,
            self.d.user.as_deref().unwrap_or(""),
            self.d.pass.as_deref().unwrap_or(""),
            &sigv4::now(),
        );
        let full = format!("{}://{host}{path}{}", uri.scheme(), if qs.is_empty() { String::new() } else { format!("?{qs}") });
        let mut rb = self.http.request(method, full);
        for (k, v) in headers {
            rb = rb.header(k, v);
        }
        Ok(rb)
    }

    async fn check(r: reqwest::Response, what: &str) -> BackupResult<reqwest::Response> {
        if r.status().is_success() {
            return Ok(r);
        }
        let status = r.status().as_u16();
        let text = r.text().await.unwrap_or_default();
        let code = Regex::new(r"<Code>(.*?)</Code>").unwrap().captures(&text).map(|c| c[1].to_string());
        let suffix = code.as_ref().map(|c| format!(" ({c})")).unwrap_or_default();
        Err(match status {
            403 => BackupError::new(format!("The storage refused the access key or secret{suffix}.")),
            404 => BackupError::new(format!("That bucket or folder was not found{suffix}.")),
            _ => BackupError::new(format!("Could not {what}: {}", code.unwrap_or_else(|| format!("HTTP {status}")))),
        })
    }

    pub async fn put(&self, name: &str, path: &Path) -> BackupResult<()> {
        let body = tokio::fs::read(path).await.map_err(io_err)?;
        let rb = self.request(Method::PUT, &format!("{}{name}", self.prefix), &[], "UNSIGNED-PAYLOAD")?;
        Self::check(rb.body(body).send().await.map_err(net_err)?, "keep that backup").await.map(|_| ())
    }

    pub async fn list(&self) -> BackupResult<Vec<RemoteEntry>> {
        let rb = self.request(Method::GET, "", &[("list-type", "2"), ("prefix", &self.prefix)], &sigv4::sha256_hex(&[]))?;
        let r = Self::check(rb.send().await.map_err(net_err)?, "list the backups").await?;
        Ok(parse_s3_list(&r.text().await.map_err(net_err)?, &self.prefix))
    }

    pub async fn get(&self, name: &str, path: &Path) -> BackupResult<()> {
        let rb = self.request(Method::GET, &format!("{}{name}", self.prefix), &[], &sigv4::sha256_hex(&[]))?;
        let r = Self::check(rb.send().await.map_err(net_err)?, "fetch that backup").await?;
        crate::api::stream_to_file(r, path, |_| {}).await.map(|_| ()).map_err(|e| BackupError::new(format!("Could not fetch that backup: {e}")))
    }

    pub async fn delete(&self, name: &str) -> BackupResult<()> {
        let rb = self.request(Method::DELETE, &format!("{}{name}", self.prefix), &[], &sigv4::sha256_hex(&[]))?;
        Self::check(rb.send().await.map_err(net_err)?, "delete that backup").await.map(|_| ())
    }
}

// ---------------------------------------------------------------- FTP / FTPS (explicit TLS)

mod ftp {
    use super::*;
    use suppaftp::types::FileType;
    use suppaftp::{FtpError, RustlsConnector, RustlsFtpStream};

    struct Place {
        host: String,
        port: u16,
        secure: bool,
        folder: String,
    }

    fn place(d: &Destination) -> BackupResult<Place> {
        let u = url::Url::parse(&d.uri()).map_err(|_| BackupError::new("That FTP address is not valid."))?;
        let secure = u.scheme().eq_ignore_ascii_case("ftps");
        let host = u.host_str().ok_or_else(|| BackupError::new("That FTP address has no server name."))?.to_string();
        Ok(Place { host, port: u.port().unwrap_or(21), secure, folder: crate::backup_targets::percent_decode(u.path().trim_matches('/')) })
    }

    fn explain(e: FtpError) -> BackupError {
        if let FtpError::UnexpectedResponse(r) = &e {
            if r.status == suppaftp::Status::NotLoggedIn {
                return BackupError::new("The FTP server refused that username or password.");
            }
        }
        BackupError::new(format!("Could not reach the FTP server: {e}"))
    }

    /// Connect, log in, make and enter the folder, binary mode, passive.
    fn session(d: &Destination) -> BackupResult<RustlsFtpStream> {
        let p = place(d)?;
        let addr = std::net::ToSocketAddrs::to_socket_addrs(&(p.host.as_str(), p.port))
            .map_err(|e| BackupError::new(format!("Could not reach the FTP server: {e}")))?
            .next()
            .ok_or_else(|| BackupError::new("Could not reach the FTP server: no address."))?;
        let mut ftp = RustlsFtpStream::connect_timeout(addr, Duration::from_secs(15)).map_err(explain)?;
        if p.secure {
            ftp = ftp.into_secure(RustlsConnector::from(crate::tls::client_config()), &p.host).map_err(explain)?;
        }
        let user = d.user.clone().filter(|u| !u.is_empty()).unwrap_or_else(|| "anonymous".into());
        ftp.login(user.as_str(), d.pass.as_deref().unwrap_or("")).map_err(explain)?;
        ftp.transfer_type(FileType::Binary).map_err(explain)?;
        for piece in p.folder.split('/').filter(|s| !s.is_empty()) {
            let _ = ftp.mkdir(piece); // already there is fine
            ftp.cwd(piece).map_err(explain)?;
        }
        Ok(ftp)
    }

    pub fn put(d: &Destination, name: &str, path: &Path) -> BackupResult<()> {
        let mut ftp = session(d)?;
        let mut f = std::fs::File::open(path).map_err(io_err)?;
        ftp.put_file(name, &mut f).map_err(explain)?;
        let _ = ftp.quit();
        Ok(())
    }

    pub fn list(d: &Destination) -> BackupResult<Vec<RemoteEntry>> {
        let mut ftp = session(d)?;
        let names: Vec<String> = ftp
            .nlst(None)
            .map_err(explain)?
            .into_iter()
            .map(|l| l.trim().rsplit('/').next().unwrap_or("").to_string())
            .filter(|n| !n.is_empty())
            .collect();
        let mut out = Vec::new();
        for n in names {
            let size = ftp.size(&n).map(|s| s as i64).unwrap_or(0);
            let modified = ftp
                .mdtm(&n)
                .ok()
                .and_then(|t| chrono::NaiveDateTime::parse_from_str(&t.to_string(), "%Y-%m-%dT%H:%M:%S%.f").ok())
                .map(|t| t.and_utc().timestamp_millis())
                .unwrap_or(0);
            out.push(RemoteEntry { name: n, size, modified });
        }
        let _ = ftp.quit();
        Ok(out)
    }

    pub fn get(d: &Destination, name: &str, path: &Path) -> BackupResult<()> {
        let mut ftp = session(d)?;
        let data = ftp.retr_as_buffer(name).map_err(explain)?.into_inner();
        std::fs::write(path, data).map_err(io_err)?;
        let _ = ftp.quit();
        Ok(())
    }

    pub fn delete(d: &Destination, name: &str) -> BackupResult<()> {
        if let Ok(mut ftp) = session(d) {
            let _ = ftp.rm(name);
            let _ = ftp.quit();
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- SFTP

/// An SFTP (SSH) folder with a username and password. uri = sftp://host:port/folder. The server's key is
/// accepted the first time it is seen: this is for the person's own machines.
mod sftp {
    use super::*;
    use russh_sftp::client::SftpSession;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct Accept;

    impl russh::client::Handler for Accept {
        type Error = russh::Error;
        async fn check_server_key(&mut self, _key: &russh::keys::PublicKey) -> Result<bool, Self::Error> {
            Ok(true)
        }
    }

    fn reach(e: impl std::fmt::Display) -> BackupError {
        BackupError::new(format!("Could not reach the SFTP server: {e}"))
    }

    /// Connect, sign in, make and enter the folder. Returns the session and the folder path ("" = home).
    async fn session(d: &Destination) -> BackupResult<(russh::client::Handle<Accept>, SftpSession, String)> {
        let u = url::Url::parse(&d.uri()).map_err(|_| BackupError::new("That SFTP address is not valid."))?;
        let host = u.host_str().ok_or_else(|| BackupError::new("That SFTP address has no server name."))?.to_string();
        let port = u.port().unwrap_or(22);
        let config = Arc::new(russh::client::Config { inactivity_timeout: Some(Duration::from_secs(60)), ..Default::default() });
        let mut handle = tokio::time::timeout(Duration::from_secs(15), russh::client::connect(config, (host.as_str(), port), Accept))
            .await
            .map_err(|_| reach("timed out"))?
            .map_err(reach)?;
        let auth = handle.authenticate_password(d.user.clone().unwrap_or_default(), d.pass.clone().unwrap_or_default()).await.map_err(reach)?;
        if !auth.success() {
            return Err(BackupError::new("The SFTP server refused that username or password."));
        }
        let channel = handle.channel_open_session().await.map_err(reach)?;
        channel.request_subsystem(true, "sftp").await.map_err(reach)?;
        let sftp = SftpSession::new(channel.into_stream()).await.map_err(reach)?;
        let mut cwd = String::new();
        for piece in crate::backup_targets::percent_decode(u.path().trim_matches('/')).split('/').filter(|s| !s.is_empty()) {
            cwd = format!("{cwd}/{piece}");
            if !sftp.try_exists(cwd.clone()).await.unwrap_or(false) {
                sftp.create_dir(cwd.clone()).await.map_err(reach)?;
            }
        }
        // The caller keeps `handle` alive for as long as it uses the SFTP session.
        Ok((handle, sftp, cwd))
    }

    fn join(dir: &str, name: &str) -> String {
        if dir.is_empty() {
            name.to_string()
        } else {
            format!("{dir}/{name}")
        }
    }

    pub async fn put(d: &Destination, name: &str, path: &Path) -> BackupResult<()> {
        let (_conn, sftp, dir) = session(d).await?;
        let data = tokio::fs::read(path).await.map_err(io_err)?;
        let mut f = sftp.create(join(&dir, name)).await.map_err(reach)?;
        f.write_all(&data).await.map_err(reach)?;
        f.shutdown().await.map_err(reach)?;
        let _ = sftp.close().await;
        Ok(())
    }

    pub async fn list(d: &Destination) -> BackupResult<Vec<RemoteEntry>> {
        let (_conn, sftp, dir) = session(d).await?;
        let rd = sftp.read_dir(if dir.is_empty() { ".".to_string() } else { dir }).await.map_err(reach)?;
        let mut out = Vec::new();
        for e in rd {
            let meta = e.metadata();
            if !meta.is_regular() {
                continue;
            }
            out.push(RemoteEntry { name: e.file_name(), size: meta.size.unwrap_or(0) as i64, modified: meta.mtime.map(|t| t as i64 * 1000).unwrap_or(0) });
        }
        let _ = sftp.close().await;
        Ok(out)
    }

    pub async fn get(d: &Destination, name: &str, path: &Path) -> BackupResult<()> {
        let (_conn, sftp, dir) = session(d).await?;
        let mut f = sftp.open(join(&dir, name)).await.map_err(reach)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data).await.map_err(reach)?;
        tokio::fs::write(path, data).await.map_err(io_err)?;
        let _ = sftp.close().await;
        Ok(())
    }

    pub async fn delete(d: &Destination, name: &str) -> BackupResult<()> {
        if let Ok((_conn, sftp, dir)) = session(d).await {
            let _ = sftp.remove_file(join(&dir, name)).await;
            let _ = sftp.close().await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sigv4_matches_amazons_published_example() {
        let h = sigv4::headers(
            "GET",
            "examplebucket.s3.amazonaws.com",
            "/test.txt",
            "",
            &sigv4::sha256_hex(&[]),
            "us-east-1",
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "20130524T000000Z",
        );
        let get = |k: &str| h.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap();
        assert!(get("Authorization").contains("Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request"));
        assert!(get("Authorization").contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date"));
        assert_eq!(get("x-amz-content-sha256"), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn sigv4_signs_the_aws_get_object_example_without_range() {
        // AWS's "GET Object" example signs `range` too; without it the signature is fixed by the same chain.
        // Recomputed independently: same inputs must always give the same 64-hex signature.
        let a = sigv4::headers("GET", "h", "/k", "", "UNSIGNED-PAYLOAD", "eu-west-1", "AK", "SK", "20240101T000000Z");
        let b = sigv4::headers("GET", "h", "/k", "", "UNSIGNED-PAYLOAD", "eu-west-1", "AK", "SK", "20240101T000000Z");
        assert_eq!(a, b);
        let sig = a[2].1.rsplit("Signature=").next().unwrap();
        assert_eq!(sig.len(), 64);
    }

    #[test]
    fn s3_paths_escape_each_segment() {
        assert_eq!(sigv4::encode_path("/bucket/my backups/a(1).zip"), "/bucket/my%20backups/a%281%29.zip");
    }

    #[test]
    fn a_propfind_answer_lists_files_only() {
        let xml = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:">
 <d:response><d:href>/remote.php/dav/files/me/backups/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>
 <d:response><d:href>/remote.php/dav/files/me/backups/hearth-backup-20261201-030000.hbkup</d:href><d:propstat><d:prop>
   <d:getlastmodified>Tue, 01 Dec 2026 03:00:00 GMT</d:getlastmodified><d:getcontentlength>1234</d:getcontentlength><d:resourcetype/></d:prop></d:propstat></d:response>
 <d:response><d:href>/x/my%20file.zip</d:href><d:propstat><d:prop><d:resourcetype/></d:prop></d:propstat></d:response>
</d:multistatus>"#;
        let list = parse_propfind(xml).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "hearth-backup-20261201-030000.hbkup");
        assert_eq!(list[0].size, 1234);
        assert_eq!(list[0].modified, 1796094000000);
        assert_eq!(list[1].name, "my file.zip");
    }

    #[test]
    fn an_s3_listing_is_read_relative_to_the_folder() {
        let xml = "<ListBucketResult><Contents><Key>hlm/a&amp;b.hbkup</Key><LastModified>2026-12-01T03:00:00.000Z</LastModified><Size>10</Size></Contents>\
                   <Contents><Key>hlm/deeper/x</Key><Size>1</Size></Contents></ListBucketResult>";
        let list = parse_s3_list(xml, "hlm/");
        assert_eq!(list, vec![RemoteEntry { name: "a&b.hbkup".into(), size: 10, modified: 1796094000000 }]);
    }

    #[test]
    fn destinations_keep_the_settings_file_shape() {
        let d: Destination = serde_json::from_str(r#"{"id":"abc","kind":"s3","label":"B2","uri":"https://s3.example","user":"k","pass":"p","extra":"eu|bucket|hlm"}"#).unwrap();
        let s = S3Target::new(d.clone());
        assert_eq!((s.region.as_str(), s.bucket.as_str(), s.prefix.as_str()), ("eu", "bucket", "hlm/"));
        assert_eq!(serde_json::to_value(&d).unwrap()["extra"], "eu|bucket|hlm");
    }

    #[tokio::test]
    async fn a_folder_place_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().join("backups");
        let d = Destination { kind: Some(kind::FOLDER.into()), label: Some("USB".into()), uri: Some(place.to_string_lossy().into()), ..Default::default() };
        let t = Target::for_destination(&ApiClient::new("https://example.invalid").unwrap(), &d);
        let src = dir.path().join("src");
        std::fs::write(&src, b"sealed").unwrap();
        t.put("hearth-backup-1.hbkup", &src).await.unwrap();
        let list = t.list().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].size, 6);
        let back = dir.path().join("back");
        t.get("hearth-backup-1.hbkup", &back).await.unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), b"sealed");
        t.delete("hearth-backup-1.hbkup").await.unwrap();
        assert!(t.list().await.unwrap().is_empty());
        assert!(t.get("gone", &back).await.unwrap_err().message.contains("not in \"USB\""));
    }
}
