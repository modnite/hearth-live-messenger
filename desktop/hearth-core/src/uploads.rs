//! Big files, sent in pieces. A proxy in front of the server limits one request (Cloudflare: 100 MB), not a file, and a connection
//! that drops halfway then costs one piece instead of everything. The server's side is `chunkedUploads.ts`.

use std::io::SeekFrom;
use std::time::Duration;

use reqwest::header::CONTENT_TYPE;
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::api::{escape, ApiClient, UploadSource, JSON_TIMEOUT};
use crate::error::{Error, Result};
use crate::models::{Message, MessageEnvelope};

/// Smaller files go in one request, as they always did.
pub const PIECES_FROM: u64 = 8 << 20;
/// The biggest file for an encrypted chat: the phones have to hold all of it in memory to open it.
pub const SEALED_MAX: u64 = 200 << 20;
/// How often in a row a step may fail before the file is given up: a little over a minute.
const TRIES: u32 = 8;
const PIECE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Hears how many bytes of how many the server has.
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

/// A file on its way, with what goes in the message beside it.
pub(crate) struct Parcel<'a> {
    pub room_id: &'a str,
    pub content: &'a UploadSource,
    pub file_name: &'a str,
    pub mime: &'a str,
    pub caption: Option<&'a str>,
    pub envelope: Option<&'a str>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Opened {
    id: String,
    chunk: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct At {
    received: u64,
}

impl UploadSource {
    pub(crate) async fn size(&self) -> Result<u64> {
        Ok(match self {
            UploadSource::Bytes(b) => b.len() as u64,
            UploadSource::File(p) => tokio::fs::metadata(p).await?.len(),
        })
    }

    async fn piece(&self, from: u64, len: u64) -> Result<Vec<u8>> {
        match self {
            UploadSource::Bytes(b) => Ok(b[from as usize..(from + len) as usize].to_vec()),
            UploadSource::File(p) => {
                let mut f = tokio::fs::File::open(p).await?;
                f.seek(SeekFrom::Start(from)).await?;
                let mut out = vec![0; len as usize];
                f.read_exact(&mut out).await?;
                Ok(out)
            }
        }
    }
}

/// Worth another try: the connection broke, the server is restarting, or it is somewhere else in the file than we thought.
fn passing(e: &Error) -> bool {
    match e {
        Error::Http(_) => true,
        Error::Api(a) => a.status >= 500 && a.status != 507 || matches!(a.status, 408 | 409 | 429),
        _ => false,
    }
}

async fn pause(tries: u32) {
    let secs = if cfg!(test) { 0 } else { (1u64 << tries.min(4)).min(15) };
    tokio::time::sleep(Duration::from_millis(secs * 1000 + 50)).await;
}

impl ApiClient {
    /// Sends a file in pieces. `None`: this server is too old to take them.
    pub(crate) async fn upload_in_pieces(&self, p: Parcel<'_>, size: u64, progress: Progress<'_>) -> Result<Option<Message>> {
        let mut open = json!({ "filename": p.file_name, "mime": p.mime, "size": size, "body": p.caption.unwrap_or("") });
        if let Some(e) = p.envelope {
            open["encrypted"] = json!(true);
            open["envelope"] = json!(e);
        }
        let opened: Opened = match self.post(&format!("api/rooms/{}/uploads", escape(p.room_id)), &open).await {
            Ok(o) => o,
            Err(e) if e.is_not_found() => return Ok(None),
            Err(e) => return Err(e),
        };
        let sent = self.send_pieces(&opened, p.content, size, progress).await;
        if sent.is_err() {
            let _ = self.delete_unit(&format!("api/uploads/{}", opened.id)).await;
        }
        sent.map(Some)
    }

    async fn send_pieces(&self, o: &Opened, content: &UploadSource, size: u64, progress: Progress<'_>) -> Result<Message> {
        let path = format!("api/uploads/{}", o.id);
        let chunk = o.chunk.clamp(64 << 10, 32 << 20);
        let (mut at, mut tries) = (0u64, 0u32);
        progress(0, size);
        loop {
            let step = if at < size {
                let bytes = content.piece(at, chunk.min(size - at)).await?;
                let rb = self.request(Method::PUT, &format!("{path}?offset={at}"))?.header(CONTENT_TYPE, "application/octet-stream").body(bytes);
                self.send::<At>(rb, PIECE_TIMEOUT).await.map(|r| r.received)
            } else {
                match self.post::<MessageEnvelope>(&format!("{path}/finish"), &json!({})).await {
                    Ok(env) => return Self::message(env),
                    Err(e) => Err(e),
                }
            };
            match step {
                Ok(n) if n > at && n <= size => {
                    (at, tries) = (n, 0);
                    progress(at, size);
                }
                Ok(_) => return Err(Error::InvalidOperation("the server lost track of the file".into())),
                Err(e) if passing(&e) && tries < TRIES => {
                    log::info!("a piece at {at} of {size} did not arrive: {e}");
                    pause(tries).await;
                    tries += 1;
                    // What did get there, when the server can say so.
                    match self.send::<At>(self.request(Method::GET, &path)?, JSON_TIMEOUT).await {
                        Ok(r) if r.received <= size => at = r.received,
                        Err(e) if e.is_not_found() => return Err(e),
                        _ => {}
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// Enough of the server to send a file to. `trouble` may answer a request instead of it: an empty answer drops the connection.
    async fn server(trouble: impl FnMut(&str, usize) -> Option<&'static str> + Send + 'static) -> (ApiClient, Arc<Mutex<(Vec<u8>, Vec<String>)>>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = ApiClient::new(&format!("http://{}", l.local_addr().unwrap())).unwrap();
        let kept = Arc::new(Mutex::new((vec![], vec![])));
        let (out, trouble) = (kept.clone(), Arc::new(Mutex::new(trouble)));
        tokio::spawn(async move {
            loop {
                let (s, _) = l.accept().await.unwrap();
                let (kept, trouble) = (kept.clone(), trouble.clone());
                tokio::spawn(async move {
                    let mut s = BufReader::new(s);
                    loop {
                        let mut line = String::new();
                        if s.read_line(&mut line).await.unwrap_or(0) == 0 {
                            return;
                        }
                        let what = line.trim_end().trim_end_matches(" HTTP/1.1").to_string();
                        let mut len = 0;
                        loop {
                            let mut h = String::new();
                            s.read_line(&mut h).await.unwrap();
                            if h.trim().is_empty() {
                                break;
                            }
                            if let Some(n) = h.to_lowercase().strip_prefix("content-length:") {
                                len = n.trim().parse().unwrap();
                            }
                        }
                        let mut body = vec![0; len];
                        s.read_exact(&mut body).await.unwrap();
                        let (code, answer) = {
                            let mut k = kept.lock().unwrap();
                            k.1.push(what.clone());
                            let n = k.1.len();
                            match (trouble.lock().unwrap())(&what, n) {
                                Some("") => {
                                    // it arrived, the answer did not
                                    if what.starts_with("PUT") {
                                        k.0.extend(body);
                                    }
                                    return;
                                }
                                Some(e) => (e, r#"{"error":"no"}"#.to_string()),
                                None if what.starts_with("POST /api/rooms/r/uploads") => ("200 OK", format!(r#"{{"id":"u1","chunk":{}}}"#, 64 << 10)),
                                None if what.starts_with("PUT") => {
                                    if what.ends_with(&format!("offset={}", k.0.len())) {
                                        k.0.extend(body);
                                        ("200 OK", format!(r#"{{"received":{}}}"#, k.0.len()))
                                    } else {
                                        ("409 Conflict", r#"{"error":"wrong place"}"#.into())
                                    }
                                }
                                None if what.starts_with("GET") => ("200 OK", format!(r#"{{"received":{}}}"#, k.0.len())),
                                None if what.ends_with("/finish") => ("200 OK", r#"{"message":{"id":"m1","roomId":"r"}}"#.into()),
                                None => ("404 Not Found", r#"{"error":"not found"}"#.into()),
                            }
                        };
                        let r = format!("HTTP/1.1 {code}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{answer}", answer.len());
                        s.write_all(r.as_bytes()).await.unwrap();
                    }
                });
            }
        });
        (api, out)
    }

    fn film() -> Vec<u8> {
        (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect()
    }

    async fn send(api: &ApiClient, content: UploadSource) -> Result<Option<Message>> {
        let size = content.size().await.unwrap();
        api.upload_in_pieces(Parcel { room_id: "r", content: &content, file_name: "film.mkv", mime: "video/x-matroska", caption: None, envelope: None }, size, &|_, _| {}).await
    }

    #[tokio::test]
    async fn a_file_arrives_whole_from_disk_and_from_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("film.mkv");
        std::fs::write(&path, film()).unwrap();
        for from in [UploadSource::File(path), UploadSource::Bytes(film())] {
            let (api, kept) = server(|_, _| None).await;
            assert_eq!(send(&api, from).await.unwrap().unwrap().id.as_deref(), Some("m1"));
            assert!(kept.lock().unwrap().0 == film());
        }
    }

    #[tokio::test]
    async fn it_goes_on_after_lost_answers_and_a_server_that_was_away() {
        let (api, kept) = server(|_, n| match n {
            3 => Some(""),
            5 => Some("503 Service Unavailable"),
            6 => Some("502 Bad Gateway"),
            _ => None,
        })
        .await;
        assert!(send(&api, UploadSource::Bytes(film())).await.unwrap().is_some());
        assert!(kept.lock().unwrap().0 == film());
    }

    #[tokio::test]
    async fn an_old_server_and_a_refusal_are_told_apart() {
        let (api, _) = server(|w, _| w.ends_with("/uploads").then_some("404 Not Found")).await;
        assert!(send(&api, UploadSource::Bytes(film())).await.unwrap().is_none());
        let (api, kept) = server(|w, _| w.starts_with("PUT").then_some("403 Forbidden")).await;
        assert_eq!(send(&api, UploadSource::Bytes(film())).await.unwrap_err().api().unwrap().status, 403);
        assert!(kept.lock().unwrap().1.last().unwrap().starts_with("DELETE"), "the server need not keep the rest");
    }
}
