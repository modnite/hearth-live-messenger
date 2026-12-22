//! The signed-in account and its remembered-device state (port of HearthAccount.cs). UI code only calls this;
//! it never touches tokens, the keyring or the HTTP client directly.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::api::ApiClient;
use crate::error::{Error, Result};
use crate::models::HearthUser;
use crate::session::{Session, SessionE2ee};
use crate::store::{data_dir, sign_in_file, FileKeyStore, Protector, SavedSignIn, SignInStore};

/// How an automatic sign-in went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoSignInStatus {
    /// No stored device, or automatic sign-in is off.
    Skipped,
    SignedIn,
    /// The remembered device was unusable; the sign-in panel should ask again.
    Expired,
    /// Network or server problem; the stored token is still valid.
    Failed,
}

#[derive(Debug)]
pub struct AutoSignInResult {
    pub status: AutoSignInStatus,
    pub user: Option<HearthUser>,
    pub error: Option<Error>,
}

impl AutoSignInResult {
    pub fn succeeded(&self) -> bool {
        self.status == AutoSignInStatus::SignedIn
    }
    fn of(status: AutoSignInStatus, user: Option<HearthUser>, error: Option<Error>) -> Self {
        AutoSignInResult { status, user, error }
    }
}

/// The sign-in panel's remember choices. Each implies the ones before it
/// (automatic sign-in remembers the password, which remembers the username).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RememberChoice {
    pub username: bool,
    pub password: bool,
    pub sign_in_automatically: bool,
}

impl RememberChoice {
    /// The single "remember me" box: remember everything and sign in automatically next time.
    pub fn remember_me(on: bool) -> Self {
        RememberChoice { username: on, password: on, sign_in_automatically: on }
    }
}

/// `scheme://host[:port][/path]` without a trailing slash.
pub fn normalize_server_url(server_url: &str) -> Result<String> {
    let parsed = url::Url::parse(&with_scheme(server_url)).map_err(|e| Error::InvalidArgument(format!("not a server address: {e}")))?;
    if parsed.host_str().is_none() {
        return Err(Error::InvalidArgument("the server address has no host".into()));
    }
    let origin = parsed.origin().ascii_serialization();
    let path = parsed.path().trim_end_matches('/');
    Ok(if path.is_empty() { origin } else { format!("{origin}{path}") })
}

/// "call.cdsrv.com" means https://call.cdsrv.com; a local address without a scheme means http.
pub fn with_scheme(server_url: &str) -> String {
    let t = server_url.trim();
    if t.is_empty() || t.contains("://") {
        return t.to_string();
    }
    let host = t.split(['/', ':']).next().unwrap_or("");
    let local = host == "localhost" || host.starts_with("127.") || host.starts_with("192.168.") || host.starts_with("10.");
    format!("{}://{t}", if local { "http" } else { "https" })
}

fn machine_name() -> String {
    let n = gethostname::gethostname().to_string_lossy().trim().to_string();
    if n.is_empty() {
        "pc".to_string()
    } else {
        n
    }
}

/// One account on one server: sign in (password, two-step code, remember me), resume from a saved sign-in, sign
/// out. Owns the [`Session`].
pub struct Account {
    server_url: String,
    state_path: PathBuf,
    data_dir: PathBuf,
    device_label: String,
    protector: Protector,
    api: ApiClient,
    session: Session,
    settings: Mutex<SavedSignIn>,
}

impl Account {
    /// An account for `server_url` with the default data folder, sign-in file and keyring.
    pub fn new(server_url: &str) -> Result<Account> {
        Self::with_paths(server_url, &sign_in_file(), &data_dir(), Protector::default_for_user(), None)
    }

    /// The account the sign-in file remembers, if it names a server.
    pub fn from_saved() -> Option<Account> {
        let saved = SignInStore::load(&sign_in_file());
        Account::new(saved.server_url.as_deref()?).ok()
    }

    /// Full control over where things are kept (tests, portable installs).
    pub fn with_paths(server_url: &str, state_path: &Path, data_dir: &Path, protector: Protector, device_label: Option<&str>) -> Result<Account> {
        if server_url.trim().is_empty() {
            return Err(Error::InvalidArgument("the server address is required".into()));
        }
        let server_url = normalize_server_url(server_url)?;
        let machine = machine_name();
        let device_label = device_label.filter(|l| !l.trim().is_empty()).map(str::to_string).unwrap_or_else(|| format!("{machine} (Hearth Live Messenger)"));
        let api = ApiClient::new(&server_url)?;
        // The socket's ?device= and every call token's device: "wlm-<machine>", at most 64 characters.
        let device: String = format!("wlm-{}", machine.chars().take(60).collect::<String>());
        let session = Session::new(api.clone(), &device);
        Ok(Account {
            settings: Mutex::new(SignInStore::load(state_path)),
            server_url,
            state_path: state_path.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
            device_label,
            protector,
            api,
            session,
        })
    }

    /// A token that signs this computer in without the password: its id, and the token sealed.
    async fn mint_device(&self) -> Option<(String, String)> {
        match self.session.remember_device(Some(&self.device_label)).await {
            Ok(d) => match (d.id, d.token.as_deref().map(|t| self.protector.protect(t))) {
                (Some(id), Some(Ok(p))) => Some((id, p)),
                _ => None,
            },
            Err(_) => None,
        }
    }

    /// Changing the password makes the server forget every remembered computer. This one, where it was changed, is remembered again.
    pub async fn password_changed(&self) {
        let was = self.settings.lock().clone();
        if !was.remember_password || !was.has_remembered_device() {
            return;
        }
        if let Some((id, protected)) = self.mint_device().await {
            {
                let mut s = self.settings.lock();
                s.device_id = Some(id);
                s.protected_token = Some(protected);
            }
            self.save();
        }
    }

    pub fn server_url(&self) -> &str {
        &self.server_url
    }

    /// What the sign-in panel remembers (to prefill username and the boxes).
    pub fn settings(&self) -> SavedSignIn {
        self.settings.lock().clone()
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn api(&self) -> &ApiClient {
        &self.api
    }

    pub fn me(&self) -> Option<HearthUser> {
        self.session.me().or_else(|| self.api.me())
    }

    pub fn is_authenticated(&self) -> bool {
        self.api.is_authenticated()
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn protector(&self) -> &Protector {
        &self.protector
    }

    /// Password sign-in, then apply the remember choices. The token is only minted after authentication
    /// succeeded, so a failed attempt never disturbs a working remembered device. A two-step challenge is
    /// [`Error::needs_two_factor`]: ask for the code and call again with `code`.
    pub async fn sign_in(&self, username: &str, password: &str, code: Option<&str>, remember: RememberChoice) -> Result<HearthUser> {
        let username = username.trim();
        if username.is_empty() {
            return Err(Error::InvalidArgument("username is required".into()));
        }
        let remember_username = remember.username || remember.password || remember.sign_in_automatically;
        let remember_password = remember.password || remember.sign_in_automatically;

        let user = self.session.sign_in(username, password, code).await?;

        let had_device = {
            let s = self.settings.lock();
            let same = s.username.as_deref().map(|u| u.eq_ignore_ascii_case(username)).unwrap_or(false)
                && s.server_url.as_deref().map(|u| u.eq_ignore_ascii_case(&self.server_url)).unwrap_or(false);
            same.then(|| s.protected_token.clone()).flatten().filter(|_| s.has_remembered_device())
        };
        // a token this computer can't open any more (its key was in a keyring that is gone) is replaced
        let had_device = had_device.is_some_and(|t| self.protector.unprotect(&t).is_ok());
        {
            let mut s = self.settings.lock();
            s.server_url = Some(self.server_url.clone());
            s.username = if remember_username { Some(username.to_string()) } else { None };
            s.remember_username = remember_username;
            s.remember_password = remember_password;
            s.sign_in_automatically = remember.sign_in_automatically;
        }

        if remember_password && !had_device {
            let minted = self.mint_device().await;
            let mut s = self.settings.lock();
            match minted {
                Some((id, protected)) => {
                    s.device_id = Some(id);
                    s.protected_token = Some(protected);
                }
                None => {
                    // The session is valid; only the convenience of remembering it failed.
                    s.device_id = None;
                    s.protected_token = None;
                    s.sign_in_automatically = false;
                }
            }
        } else if !remember_password {
            self.forget_device_on_server().await;
            let mut s = self.settings.lock();
            s.device_id = None;
            s.protected_token = None;
        }
        self.save();
        self.start_encryption();
        Ok(user)
    }

    /// Trades the stored single-use token for a session. On success the rotated token is written at once: the
    /// old one stops working on the server. Skipped when automatic sign-in is off.
    pub async fn try_auto_sign_in(&self) -> AutoSignInResult {
        let (auto, has_device) = {
            let s = self.settings.lock();
            (s.sign_in_automatically, s.has_remembered_device())
        };
        if !auto || !has_device {
            return AutoSignInResult::of(AutoSignInStatus::Skipped, None, None);
        }
        self.resume().await
    }

    /// The "Sign me in automatically" box, saved without a password sign-in (signing in with a remembered password).
    pub fn set_sign_in_automatically(&self, on: bool) {
        self.settings.lock().sign_in_automatically = on;
        self.save();
    }

    /// Sign in with the remembered device whether or not automatic sign-in is on (the "resume" button).
    pub async fn resume(&self) -> AutoSignInResult {
        let (id, protected) = {
            let s = self.settings.lock();
            if !s.has_remembered_device() {
                return AutoSignInResult::of(AutoSignInStatus::Skipped, None, None);
            }
            (s.device_id.clone().unwrap_or_default(), s.protected_token.clone().unwrap_or_default())
        };
        let token = match self.protector.unprotect(&protected) {
            Ok(t) => t,
            // the keyring is locked or not up yet: still remembered for the next try
            Err(e) if self.protector.waiting() => return AutoSignInResult::of(AutoSignInStatus::Failed, None, Some(e)),
            Err(e) => {
                self.clear_remembered_device();
                self.save();
                return AutoSignInResult::of(AutoSignInStatus::Expired, None, Some(e));
            }
        };
        match self.session.remember_sign_in(&id, &token).await {
            Ok(rotated) => {
                if let Some(t) = rotated.token.as_deref().filter(|t| !t.is_empty()) {
                    match self.protector.protect(t) {
                        Ok(p) => self.settings.lock().protected_token = Some(p),
                        Err(_) => self.clear_remembered_device(),
                    }
                }
                self.save();
                if let Err(e) = self.session.start_or_keep_trying().await {
                    return AutoSignInResult::of(AutoSignInStatus::Failed, None, Some(e));
                }
                self.start_encryption();
                AutoSignInResult::of(AutoSignInStatus::SignedIn, self.me(), None)
            }
            Err(e) if e.is_unauthorized() => {
                // Used elsewhere, forgotten on the server, or past its 90-day life.
                self.clear_remembered_device();
                self.save();
                AutoSignInResult::of(AutoSignInStatus::Expired, None, Some(e))
            }
            Err(e) => AutoSignInResult::of(AutoSignInStatus::Failed, None, Some(e)),
        }
    }

    /// Ends the session but keeps the remembered device for the next launch.
    pub async fn sign_out(&self) {
        let _ = self.api.logout().await;
        self.session.stop().await;
        self.session.clear();
    }

    /// Removes this device's token here and on the server.
    pub async fn forget_remembered_device(&self) {
        self.forget_device_on_server().await;
        self.clear_remembered_device();
        self.save();
    }

    /// Turn on end-to-end encryption for this device (identity in `e2ee.json`, key sealed by the protector) and
    /// check in with the server in the background. Returns the encryption state; call `init(true)` on it for
    /// "set up encryption on this computer".
    pub fn start_encryption(&self) -> Option<Arc<SessionE2ee>> {
        if let Some(e) = self.session.e2ee() {
            return Some(e);
        }
        let store = match FileKeyStore::open(&self.data_dir, &self.server_url, self.protector.clone()) {
            Ok(s) => s,
            Err(e) => {
                log::error!("encryption is off: {e}");
                return None;
            }
        };
        let e2ee = self.session.enable_e2ee(Arc::new(store));
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let e = e2ee.clone();
            handle.spawn(async move {
                if let Err(err) = e.init(false).await {
                    log::warn!("encryption check-in failed: {err}");
                }
            });
        }
        Some(e2ee)
    }

    async fn forget_device_on_server(&self) {
        let (id, protected) = {
            let s = self.settings.lock();
            (s.device_id.clone(), s.protected_token.clone())
        };
        let Some(id) = id.filter(|i| !i.is_empty()) else { return };
        let token = protected.and_then(|p| self.protector.unprotect(&p).ok());
        let _ = self.api.forget_device(&id, token.as_deref()).await;
    }

    fn clear_remembered_device(&self) {
        let mut s = self.settings.lock();
        s.device_id = None;
        s.protected_token = None;
        s.remember_password = false;
        s.sign_in_automatically = false;
    }

    /// Remembering is best effort; never turn a successful sign-in into a failure.
    fn save(&self) {
        let s = self.settings.lock().clone();
        if let Err(e) = SignInStore::save(&self.state_path, &s) {
            log::warn!("could not save the sign-in: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(url: &str, d: &tempfile::TempDir) -> Account {
        Account::with_paths(url, &d.path().join("signin.json"), d.path(), Protector::file_only(d.path()), None).unwrap()
    }

    #[test]
    fn account_normalizes_the_server_url() {
        let d = tempfile::tempdir().unwrap();
        let a = account("https://hearth.example:8443/base/", &d);
        assert_eq!(a.server_url(), "https://hearth.example:8443/base");
        assert!(!a.is_authenticated());
        assert_eq!(a.settings(), SavedSignIn::default());
        assert!(a.session().device_id().starts_with("wlm-"));
    }

    #[test]
    fn account_drops_a_trailing_slash_on_a_bare_host() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(account("http://192.168.1.20:3000/", &d).server_url(), "http://192.168.1.20:3000");
        assert_eq!(normalize_server_url("https://hearth.example:443/").unwrap(), "https://hearth.example");
        assert!(normalize_server_url("not a url").is_err());
    }

    #[tokio::test]
    async fn account_without_a_saved_device_skips_auto_sign_in() {
        let d = tempfile::tempdir().unwrap();
        let a = account("https://hearth.example", &d);
        let r = a.try_auto_sign_in().await;
        assert_eq!(r.status, AutoSignInStatus::Skipped);
        assert!(!r.succeeded());
    }

    #[tokio::test]
    async fn a_damaged_saved_token_expires_instead_of_failing() {
        let d = tempfile::tempdir().unwrap();
        let state = SavedSignIn {
            server_url: Some("https://hearth.example".into()),
            username: Some("alice".into()),
            remember_password: true,
            sign_in_automatically: true,
            device_id: Some("dev".into()),
            protected_token: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into()),
            ..Default::default()
        };
        SignInStore::save(&d.path().join("signin.json"), &state).unwrap();
        let a = account("https://hearth.example", &d);
        let r = a.try_auto_sign_in().await;
        assert_eq!(r.status, AutoSignInStatus::Expired);
        let saved = SignInStore::load(&d.path().join("signin.json"));
        assert!(!saved.has_remembered_device());
        assert!(!saved.sign_in_automatically);
        assert_eq!(saved.username.as_deref(), Some("alice"), "the username is still remembered");
    }

    #[test]
    fn remember_me_implies_everything() {
        let r = RememberChoice::remember_me(true);
        assert!(r.username && r.password && r.sign_in_automatically);
    }
}

#[cfg(test)]
mod scheme_tests {
    use super::*;
    #[test]
    fn bare_host_gets_https() {
        assert_eq!(normalize_server_url("call.cdsrv.com").unwrap(), "https://call.cdsrv.com");
        assert_eq!(normalize_server_url(" call.cdsrv.com/ ").unwrap(), "https://call.cdsrv.com");
        assert_eq!(normalize_server_url("localhost:8080").unwrap(), "http://localhost:8080");
        assert_eq!(normalize_server_url("http://127.0.0.1:8080").unwrap(), "http://127.0.0.1:8080");
    }
}
