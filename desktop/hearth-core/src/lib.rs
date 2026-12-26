//! # hearth-core
//!
//! The Hearth Live Messenger client core, ported from the C# `HearthLiveMessenger.Core` library. It holds everything a desktop
//! UI needs except drawing and media: HTTP API, realtime socket (with call signalling), session state, end-to-end encryption,
//! saved sign-in, stickers, and backups. Everything async runs on tokio; events reach the UI through `tokio::sync::broadcast`.
//!
//! ## Modules
//!
//! | module | what it is (C# source) |
//! |---|---|
//! | [`account`] | [`Account`]: sign in / resume / sign out, saved sign-in, starting encryption (HearthAccount.cs) |
//! | [`session`] | [`Session`]: rooms, transcripts, presence, typing, sending, calls; [`SessionEvent`] (HearthSession.cs) |
//! | [`api`] | [`ApiClient`]: every REST endpoint, the session cookie, uploads and downloads (HearthApiClient.cs) |
//! | [`realtime`] | [`Realtime`]: the `/ws?device=` socket with ping, idle timeout, backoff reconnect; [`RealtimeEvent`] (HearthRealtime.cs, RealtimeEvent.cs) |
//! | [`models`] | serde models with the server's field names (Models.cs) |
//! | [`error`] | [`Error`], [`ApiError`] and [`Result`] |
//! | [`e2ee`] | E2EE v2: X25519 device keys, wrapped group key, XChaCha20-Poly1305 text and files (E2ee.cs) |
//! | [`backup`] | the backup file format (v1/v2/v3), [`backup::BackupKey`], file names (Backup.cs) |
//! | [`backup_targets`] | where backups go: server, folder, WebDAV, S3, FTP(S), SFTP (Backup.cs) |
//! | [`backup_service`] | [`backup_service::BackupSettings`], [`backup_service::BackupService`], [`backup_service::HistoryArchive`] (BackupService.cs) |
//! | [`stickers`] | sticker and GIF endpoints, [`stickers::StickerService`] (Stickers.cs) |
//! | [`store`] | data folder, [`store::Protector`] (keyring or 0600 key file), [`store::SavedSignIn`], E2EE key file (SavedSignIn*.cs) |
//! | [`message_store`] | ordered per-room transcript (MessageStore.cs) |
//! | [`history`] | paging back through history (HistoryLoader.cs) |
//! | [`backoff`] | reconnect delays (Backoff.cs) |
//! | [`tls`] | the shared rustls configuration (ring, webpki + native roots) |
//!
//! ## Signing in
//!
//! ```no_run
//! use hearth_core::{Account, RememberChoice, AutoSignInStatus};
//! # async fn demo() -> hearth_core::Result<()> {
//! // Start of the app: resume the saved account if there is one.
//! if let Some(account) = Account::from_saved() {
//!     let r = account.try_auto_sign_in().await;
//!     if r.status == AutoSignInStatus::SignedIn { /* show the contact list */ }
//! }
//! // Or sign in from the panel. A server answer that needs a 2FA code comes back as an error with
//! // `err.api().map(|a| a.needs_two_factor())`; ask for the code and call sign_in again with Some(code).
//! let account = Account::new("https://hearth.example.org")?;
//! let me = account.sign_in("alice", "password", None, RememberChoice::remember_me(true)).await?;
//! // sign_in starts the realtime socket and encryption; the session is ready to use.
//! let session = account.session();
//! # let _ = (me, session); account.sign_out().await; Ok(()) }
//! ```
//!
//! [`Account::sign_out`] stops the socket, signs out on the server and forgets the saved device.
//!
//! ## Listening to events
//!
//! ```no_run
//! # async fn demo(session: hearth_core::Session) {
//! use hearth_core::SessionEvent;
//! let mut events = session.subscribe();
//! while let Ok(ev) = events.recv().await {
//!     match ev {
//!         SessionEvent::MessageAdded(m) => { /* append to its room's transcript; body already decrypted */ let _ = m; }
//!         SessionEvent::IncomingCall { room_id, from_name, .. } => { /* ring */ let _ = (room_id, from_name); }
//!         SessionEvent::ConnectionChanged(state) => { /* show "reconnecting" */ let _ = state; }
//!         SessionEvent::Resynced(n) => { /* after a reconnect, n missed messages were fetched */ let _ = n; }
//!         _ => {}
//!     }
//! }
//! # }
//! ```
//!
//! A lagged receiver (`RecvError::Lagged`) just missed events: call [`Session::resync`] or re-read [`Session::rooms`].
//! Lower-level socket events ([`RealtimeEvent`], including `Reopened { attempts }`) are on `session.realtime().subscribe()`.
//!
//! ## Sending a message
//!
//! ```no_run
//! # async fn demo(session: hearth_core::Session) -> hearth_core::Result<()> {
//! let history = session.open_room("room-id").await?;            // first page, decrypted, and subscribes to the room
//! let sent = session.send_message("room-id", "hello", None).await?; // encrypted automatically in encrypted rooms
//! session.send_file("room-id", std::path::PathBuf::from("/tmp/a.png"), "a.png", "image/png", Some("look")).await?;
//! let older = session.load_older("room-id", 50).await?;
//! # let _ = (history, sent, older); Ok(()) }
//! ```
//!
//! ## Starting a call
//!
//! Signalling goes over the realtime socket; media uses the call token. **Device rule:** the call token is minted for the same
//! device id the realtime socket connected with (`/ws?device=<id>`), so the server can tie the media connection to this
//! socket. [`Session::call_token`] uses the session's device id for this; do not call [`ApiClient::call_token`] with another one.
//!
//! ```no_run
//! # async fn demo(session: hearth_core::Session) -> hearth_core::Result<()> {
//! session.call_start("room-id").await?;                    // others get SessionEvent::IncomingCall
//! let token = session.call_token("room-id").await?;        // { url, token, room } for the media server
//! let key = session.call_key("room-id")?;                  // Some(secret) in encrypted chats: frame encryption
//! session.call_state("room-id", true, false).await?;       // mic on, camera off
//! session.call_leave("room-id").await?;
//! // Answering: session.call_accept(room) then call_join(room); refusing: call_decline(room).
//! # let _ = (token, key); Ok(()) }
//! ```

pub mod format;
pub mod account;
pub mod api;
pub mod backoff;
pub mod backup;
pub mod backup_service;
pub mod backup_sync;
pub mod backup_targets;
pub mod e2ee;
pub mod error;
pub mod history;
pub mod message_store;
pub mod models;
pub mod realtime;
pub mod sending;
pub mod session;
pub mod stickers;
pub mod store;
pub mod tls;
pub mod uploads;

pub use account::{Account, AutoSignInResult, AutoSignInStatus, RememberChoice};
pub use api::{ApiClient, UploadSource};
pub use error::{ApiError, Error, Result};
pub use realtime::{ConnectionState, Realtime, RealtimeEvent};
pub use session::{Session, SessionEvent};
